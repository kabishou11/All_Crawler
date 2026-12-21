# Architecture

All_Crawler is a single Python package (`all_crawler`) with three surfaces over one core:

- a **CLI** (`all-crawler`, `python -m all_crawler`, and legacy wrapper scripts);
- a **stdio MCP server** for agent hosts;
- a **Python API** (`Toolkit`, adapters, and models) for scripts and tests.

There is no web server, database, or background daemon. Each invocation loads config, runs one command, and exits.

```mermaid
flowchart LR
    subgraph Surfaces
        CLI["CLI (cli.py, compat.py)"]
        MCP["MCP stdio (mcp_server.py)"]
        API["Python API (Toolkit)"]
    end

    subgraph Core
        REG["AdapterRegistry"]
        CFG["Config load / validate / mask (config.py)"]
        DOC["doctor.py · demo.py · output.py"]
        subgraph Adapters
            BASE["PaginatedSearchAdapter (adapters/base.py)"]
            BING["BingAdapter"]
            YAHOO["YahooAdapter"]
            X["XAdapter"]
            XHS["XhsAdapter (plugin slot)"]
        end
        TEXT["text.py (parsing / title / challenge)"]
        BROWSER["browser.py (SeleniumFetcher)"]
    end

    subgraph External
        CHROME["Chrome + chromedriver"]
        WEB["Bing / Yahoo HTML"]
        XAPI["X API v2 / GraphQL"]
        PLUGIN["User plugin module"]
    end

    CLI --> CFG
    MCP --> CFG
    API --> CFG
    CLI --> REG
    MCP --> REG
    API --> REG
    CLI --> DOC
    MCP --> DOC
    REG --> BING & YAHOO & X & XHS
    BING --> BASE
    YAHOO --> BASE
    BASE --> BROWSER --> CHROME
    BASE --> TEXT
    BING --> WEB
    YAHOO --> WEB
    X --> XAPI
    XHS --> PLUGIN
    BROWSER --> TEXT
```

## Module map

| Module | Responsibility |
| --- | --- |
| `all_crawler/__init__.py` | Single source of `__version__` (`0.2.0`) and public re-exports. Hatchling reads the version from here. |
| `all_crawler/__main__.py` | `python -m all_crawler` entry point. |
| `all_crawler/cli.py` | Argument parsing, exit codes, command dispatch, config/table rendering, output writing. |
| `all_crawler/compat.py` | Legacy `bing_crawler.py` / `yahoo_crawler.py` wrappers that translate old flags into `cli.run`. |
| `all_crawler/config.py` | Dataclass config, YAML loading, validation, `${VAR}` expansion, `.env` loading, secret masking, `public_view`. |
| `all_crawler/models.py` | `SearchQuery` (validated at construction), `SearchResult`, `PageContent`, `results_to_dicts`, `MAX_LIMIT`. |
| `all_crawler/exceptions.py` | `AllCrawlerError` → `ConfigError`, `QueryError`, `AuthError`, `FetchError`, `AdapterError` → `PluginNotConfigured`. |
| `all_crawler/registry.py` | Four adapter names + aliases (`twitter` → `x`, `xiaohongshu` → `xhs`), descriptive metadata for `adapters`. |
| `all_crawler/adapters/base.py` | `Adapter` protocol, URL guards, dedupe/limit, `fetch_page`, `attach_page_text`, `BaseAdapter`, `PaginatedSearchAdapter`. |
| `all_crawler/adapters/bing.py` | Bing URL builder, organic-result parser, redirect unwrapping, `BingAdapter` thin subclass. |
| `all_crawler/adapters/yahoo.py` | Yahoo URL builder, sitelink filtering, title cleanup, `YahooAdapter` thin subclass. |
| `all_crawler/adapters/x_twitter.py` | X API v2 and cookie-session GraphQL modes, date normalization, pagination, error mapping. |
| `all_crawler/adapters/xhs.py` | Plugin loader, Spider_XHS marker refusal, optional plugin adapter. |
| `all_crawler/browser.py` | Chrome options (sandbox on by default), driver construction, `SeleniumFetcher` context manager, `open_fetcher`. |
| `all_crawler/text.py` | HTML cleaning, `<title>` extraction, breadcrumb/site-name trimming, challenge detection. |
| `all_crawler/output.py` | Table rendering, JSON/CSV writers, `csv_text`, `ensure_output_dir`. |
| `all_crawler/doctor.py` | Environment readiness report (booleans/paths only) and human formatter. |
| `all_crawler/demo.py` | Offline parser demo over bundled fixtures in `all_crawler/data/`. |
| `all_crawler/mcp_server.py` | JSON-RPC 2.0 / MCP `2024-11-05` stdio server, tool schemas, framing helpers, `run_stdio`. |
| `all_crawler/toolkit.py` | `Toolkit` facade: `adapters()`, `search()`, `fetch()`, `from_path()`. |
| `all_crawler/data/` | Bundled demo fixtures (`bing_results.html`, `yahoo_results.html`, `x_api_search.json`, `x_graphql_search.json`). |

## Request flow: a search

1. **Parse and load config** — `cli.run()` resolves `--config` (before or after the subcommand), builds a
   `Toolkit`, and turns config errors into exit code `2`.
2. **Validate the query** — `Toolkit.search()` builds a `SearchQuery`; empty text, non-integer or out-of-range
   `limit` (allowed `1..1000`) raise `QueryError`.
3. **Pick the adapter** — `AdapterRegistry.get(platform)` resolves aliases and raises `AdapterError` for unknown
   names (CLI exit `1`).
4. **Plan URLs** — for HTML adapters, `planned_urls(query)` computes every page URL deterministically from query,
   config, region/language, and date bounds.
5. **Dry-run short-circuit** — if `query.dry_run`, the adapter returns placeholder `SearchResult`s built from the
   planned URLs and metadata. No fetcher is opened, no socket is touched, no Chrome launches. The X adapter
   similarly returns metadata-only previews.
6. **Fetch and parse** — live HTML search opens one `SeleniumFetcher` for the whole search (`open_fetcher`), and
   for each planned URL:
   - waits for `ready_css` (Bing: `#b_results li.b_algo` or `#b_results li.b_no`);
   - stops early on `should_stop(html)` (Bing's no-results marker);
   - parses results with the pure parser, accumulates them, and stops once `limit` results are collected.
7. **Dedupe and trim** — `dedupe_and_limit()` drops empty/duplicate URLs and slices to `limit`.
8. **Optional follow-links** — when `query.follow_links` or the adapter's config flag is true,
   `attach_page_text()` fetches each result page over the same fetcher, sets `metadata["page_title"]` to the
   HTML `<title>`, and replaces the snippet with the first 500 characters of readable text. A failing page is
   skipped; the search still succeeds.
9. **Render** — `cli` prints a table, JSON, or CSV, or writes to `--out PATH` and prints the path.

`fetch()` on `Toolkit`/adapters uses the same `fetch_page()` helper: it rejects non-HTTP(S) URLs, waits, extracts
`<title>` and text, and returns a `PageContent` for Bing and Yahoo. Adapters that do not implement `fetch()` (X
returns `None`; an XHS plugin's `fetch` is optional) make `Toolkit.fetch()` raise `AdapterError`.

## Configuration flow

```text
built-in defaults (AppConfig)
  → optional ./.env loaded into os.environ (existing env wins)
  → config file: --config PATH | ALL_CRAWLER_CONFIG | ./config.yaml (example is never auto-loaded)
  → ${VAR} / ${VAR:-default} expansion (including inside lists)
  → validation → AppConfig (source_path recorded)
```

`public_view()` produces the masked dict used by `all-crawler config` and MCP `show_config`. `collect_doctor()`
reports readiness without copying any secret into the report. See [configuration.md](configuration.md).

## Error model and exit codes

- Library errors all derive from `AllCrawlerError`:
  - `ConfigError` — missing file, bad YAML, type/range validation, bad `ALL_CRAWLER_CONFIG`.
  - `QueryError` — invalid query text, `limit`, or X date bound; MCP tool argument errors.
  - `AuthError` — missing or rejected credentials (X bearer, cookies, web bearer, plugin config).
  - `FetchError` — Chrome failure, timeout, human-check page, HTTP/network errors, non-JSON, 429.
  - `AdapterError` / `PluginNotConfigured` — unknown adapter or optional plugin issue.
- CLI exit codes are uniform: `0` success (including `--help`/`--version`), `1` runtime failure (auth, fetch,
  adapter, plugin), `2` usage/configuration error (argparse errors, `ConfigError`, `QueryError` on `search`).
- MCP maps protocol failures to JSON-RPC errors (`-32700` parse, `-32600` invalid request, `-32601` method not
  found, `-32602` invalid params) and tool execution failures to a normal result with `isError: true` and a text
  message (no stack traces or secrets).

## Design decisions

- **One pagination loop** (`PaginatedSearchAdapter`) so Bing/Yahoo share waiting, early stop, dedupe, limit, and
  follow-links behavior; site modules stay pure and easy to test.
- **Injected fetchers** (`StaticFetcher`, `MappingFetcher`, `SeleniumFetcher`) so parsers and orchestration are
  tested offline; no process-global WebDriver exists.
- **No silent example fallback** — `config.example.yaml` is documentation; loading it implicitly from the working
  directory surprised users. Defaults apply when no config file is present.
- **Fail loudly on config** — every key is coerced/validated with a message naming the key; invalid config exits
  `2` before any network access.
- **Explicit browser permissions** — Chrome's sandbox stays on unless `browser.no_sandbox: true`; stealth flags
  are forbidden and guarded by tests.
- **Plugin as trust boundary** — Xiaohongshu support is an interface, not vendored code. Plugins run in-process,
  are refused when they look like Spider_XHS, and docs call out that this is not a sandbox.
- **Stdio MCP with no listener** — the MCP server reads stdin and writes framed JSON to stdout; it never opens a
  port and shares the CLI's permissions and config loading.

## Dependencies

Runtime: `beautifulsoup4`, `lxml`, `PyYAML`, `httpx`, `selenium`. Optional extras: `browser` (`webdriver-manager`),
`dev` (`pytest`, `pytest-cov`, `ruff`), `assets` (`pillow`, only for regenerating PNG assets).

## Tests

The offline suite covers parsers, pagination orchestration, config validation/dotenv, browser behavior with fake
drivers, X API/cookie behavior with `httpx.MockTransport`, CLI exit codes/formats, doctor/demo, MCP framing and
server loop, legacy wrappers, and the policy guards. `tests/test_live.py` holds opt-in live tests. See
[development.md](development.md).
