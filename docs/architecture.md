# Architecture

All_Crawler is a single Rust crate (`all-crawler` binary + `all_crawler` library) with three surfaces over one
core:

- a **CLI** (`all-crawler`);
- a **stdio MCP server** for agent hosts;
- a **library API** (`Toolkit`, adapters, models) for Rust programs and tests.

There is no web server, database, or background daemon. Each invocation loads config, runs one command, and
exits.

```mermaid
flowchart LR
    subgraph Surfaces
        CLI["CLI (cli.rs)"]
        MCP["MCP stdio (mcp.rs)"]
        API["Library API (toolkit.rs)"]
    end

    subgraph Core
        REG["AdapterRegistry (registry.rs)"]
        CFG["Config load / validate / mask (config.rs)"]
        DOCS["doctor.rs · demo.rs · output.rs"]
        subgraph Adapters
            BASE["execute_paginated (adapters/base.rs)"]
            BING["BingAdapter"]
            YAHOO["YahooAdapter"]
            X["XAdapter"]
            XHS["XhsAdapter (plugin slot)"]
        end
        TEXT["text.rs (parsing / title / challenge)"]
        BROWSER["browser.rs (ChromePageFetcher, W3C WebDriver)"]
    end

    subgraph External
        DRIVER["chromedriver + Chrome"]
        WEB["Bing / Yahoo HTML"]
        XAPI["X API v2 / GraphQL"]
        PLUGIN["User plugin executable"]
    end

    CLI --> CFG
    MCP --> CFG
    API --> CFG
    CLI --> API
    MCP --> API
    CLI --> DOCS
    API --> REG
    REG --> BASE
    BASE --> BING & YAHOO
    REG --> X & XHS
    BING & YAHOO --> BROWSER
    BROWSER --> DRIVER
    DRIVER --> WEB
    X --> XAPI
    XHS --> PLUGIN
    BING & YAHOO --> TEXT
```

## Crate map

| Module | Responsibility |
| --- | --- |
| `src/error.rs` | `CrawlError` enum: `Config`, `Query`, `Auth`, `Fetch`, `Adapter`, `Plugin`; `exit_code()` maps to CLI `2`/`2`/`1`/`1`/`1`/`1`. |
| `src/models.rs` | `SearchQuery` (validated `1..=1000` limit + builder methods), `SearchResult`, `PageContent`; serde shapes shared by CLI/MCP/plugin. |
| `src/text.rs` | Pure HTML text helpers: `page_title`, `html_to_text` (strips scripts/styles/nav/…), breadcrumb detection, `title_from_link`, `looks_like_challenge`. |
| `src/config.rs` | Defaults, `.env` loader, YAML load/validate (unknown-key rejection, typed coercion, ranges), `${VAR}`/`${VAR:-default}` expansion, `mask_secret`, `public_view`. |
| `src/browser.rs` | `PageFetcher` trait + `ChromePageFetcher`: spawns chromedriver on a free port, speaks W3C WebDriver over HTTP (session, navigate, find-element waits, page source/title), rejects challenge pages, tears everything down on drop. |
| `src/url_util.rs` | `is_http_url` / `ensure_http_url` — only absolute HTTP(S) with a host. |
| `src/adapters/base.rs` | `Adapter` trait (`name`, `search`, `fetch`) and `execute_paginated` (planned URLs → parse → dedupe → limit → optional follow-links). |
| `src/adapters/bing.rs`, `yahoo.rs` | SERP parsers (pure functions over HTML) + URL planning + adapter impls. |
| `src/adapters/x_twitter.rs` | X API v2 + cookie GraphQL: `HttpClient` trait (injectable transport), pagination, error mapping, GraphQL URL builder and parsers. |
| `src/adapters/xhs.rs` | Plugin slot: `resolve_plugin` (Spider_XHS refusal) + `XhsPlugin` child-process JSON-lines protocol. |
| `src/registry.rs` | Name/alias resolution (`twitter`→`x`, `xiaohongshu`→`xhs`), adapter metadata for `adapters` command. |
| `src/toolkit.rs` | `Toolkit` facade: config + registry, `search`, `batch_search` (one shared browser session, `metadata.query` tagging, `limit_total`), `fetch`, injected fetcher support. |
| `src/output.rs` | Table/JSON/CSV/JSONL rendering and file writers (BOM CSV, parent-dir creation). |
| `src/demo.rs` | Offline parser demo over `include_str!`-embedded fixtures. |
| `src/doctor.rs` | Environment readiness report (never secrets). |
| `src/mcp.rs` | JSON-RPC 2.0 / MCP `2024-11-05` stdio server: framing, method dispatch, six tools. |
| `src/cli.rs` | clap CLI: subcommands, exit codes, global `--version` printing exactly `0.2.0` (even with missing subcommand args), output formats (explicit `--format` wins over `--out` suffix), `init`/`batch`/`fetch`. |

## Request flow (a Bing search)

1. `cli.rs` parses arguments (clap), short-circuits the global `--version` flag before dispatch, and loads config
   through `Toolkit::from_path` (`.env` → `--config`/`ALL_CRAWLER_CONFIG`/`./config.yaml` → `${VAR}` expansion).
2. `SearchQuery::new` validates text and `limit`; builder methods attach region/language/dates/flags.
3. `Toolkit::search` resolves the platform through `AdapterRegistry` (aliases included) and calls
   `BingAdapter::search`.
4. `execute_paginated` computes planned URLs (`min(max_pages, ceil(limit/10))` per region, `daterange` when both
   bounds set). `--dry-run` returns preview rows **here** — no fetcher is ever constructed.
5. Otherwise `open_fetcher` launches one `ChromePageFetcher` (or reuses the injected one). For each URL: navigate,
   wait for `body`, wait for any Bing ready-CSS selector, sleep the polite delay, read the source, and reject
   challenge pages.
6. `parse_bing_html` extracts organic results (skips ads/answers, unwraps `/ck/a` redirects, cite fallback);
   `should_stop` ends pagination on a no-results page.
7. `dedupe_and_limit` trims to unique URLs up to `limit`; optional follow-links attach `metadata.page_title`.
8. `cli.rs` renders table/JSON/CSV/JSONL to stdout or a file (explicit `--format` wins over `--out` suffix
   detection), and maps `CrawlError` to exit codes `1`/`2`.

## The WebDriver client

`src/browser.rs` is a hand-rolled W3C WebDriver client — no Selenium, no webdriver-manager:

- Resolves chromedriver from config or `PATH`, reserves a free TCP port, and spawns
  `chromedriver --port=<port>` with null stdio.
- Polls `/status` until the driver reports ready (10 s deadline), then `POST /session` with `goog:chromeOptions`
  (`--headless=new`, `--disable-gpu`, window size, optional user-agent, optional `--no-sandbox` — **never** any
  stealth flag).
- `get(url, ready_css)` navigates, waits for `body` and then for any ready selector (CSS find-element returning
  404/`no such element` means "not yet"), applies `request_delay_seconds`, and reads `/source` + `/title`.
- `looks_like_challenge(title, html)` turns CAPTCHA/verification pages into a fetch error that tells you to slow
  down — never a bypass attempt.
- `Drop` deletes the session and kills the child process; each `ChromePageFetcher` is one browser, and
  `Toolkit::batch_search` shares one across all queries in a batch.

## Error model

| Kind | Exit | Raised for |
| --- | --- | --- |
| `Config` | `2` | Bad/missing config file, invalid values, unknown keys, legacy `xhs.plugin_module` |
| `Query` | `2` | Empty query text, bad `limit`, invalid date bounds, invalid MCP arguments, unreadable `--queries-file` |
| `Auth` | `1` | Missing/rejected X bearer token or cookie session |
| `Fetch` | `1` | WebDriver/HTTP failures, 5xx/429, timeouts, challenge pages |
| `Adapter` | `1` | Unknown platform, non-HTTP fetch URL, platform without `fetch` |
| `Plugin` | `1` | XHS plugin missing, failed, invalid, or refused |

Every error carries a human message; `kind()` gives the machine name and `exit_code()` the CLI mapping. The MCP
server converts tool failures into `isError` results instead of protocol errors.

## Design decisions

- **Rust-native rewrite, zero Python.** One `cargo build` produces the binary; the library, CLI, and MCP server
  share one crate. Tests are offline-first with injectable fakes (`PageFetcher`, `HttpClient`).
- **Injectable side effects.** Browser and HTTP access live behind small traits so the offline test suite (140
  tests, including a crate-level doctest) exercises real pagination/parsing logic without a browser, driver, or
  network.
- **Deterministic planning.** Planned URLs are computed up front and pure — that is what makes `--dry-run`
  trustworthy and testable.
- **No stealth, ever.** Chrome arguments are generated from config in one function
  (`chrome_arguments`); a policy test scans the crate source for known stealth/CDP strings.
- **serde as the contract.** `SearchResult`/`PageContent` shapes are shared by CLI output, MCP tools, fixtures,
  and the XHS plugin protocol, so there is exactly one definition of a "result".
- **Secrets only flow config → request.** Masking (`public_view`) is applied at every surface that prints
  config; doctor prints presence booleans only.
