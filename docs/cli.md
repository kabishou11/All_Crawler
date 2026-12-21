# CLI reference

```sh
all-crawler [--config PATH] [--version] COMMAND [ARGS...]
python -m all_crawler ...        # same CLI
```

`--config PATH` is accepted both before and after any subcommand. `--version` prints `0.2.0` (the value of
`all_crawler.__version__`). Run `all-crawler COMMAND --help` for the argparse summary.

## Exit codes

| Code | Meaning | Examples |
| --- | --- | --- |
| `0` | Success, including `--help`, `--version`, and empty-result runs. | `adapters`, `demo`, `config`, `doctor`, `search ... --dry-run` |
| `1` | Runtime failure: network/API, auth, missing Chrome, human-check page, unknown adapter, unconfigured plugin. | `search x "q"` without a token, `search xhs "q"` without a plugin |
| `2` | Usage or configuration error: bad flags, invalid `limit`/query, missing/invalid config file, invalid YAML/config values. | `search bing ""`, `--config missing.yaml`, `search x "q" --since garbage` |

## Environment

| Variable | Effect |
| --- | --- |
| `ALL_CRAWLER_CONFIG` | Path to YAML config when `--config` is not passed. Missing file → exit `2`. |
| `ALL_CRAWLER_X_BEARER_TOKEN` | Used by `config.example.yaml`'s `${ALL_CRAWLER_X_BEARER_TOKEN}` placeholder (X API mode). |
| `ALL_CRAWLER_X_COOKIE` | Same pattern for X cookie-session mode (`auth_token` + `ct0`). |
| `ALL_CRAWLER_X_WEB_BEARER` | Same pattern for the X web bearer in cookie mode. |
| `ALL_CRAWLER_XHS_PLUGIN_MODULE`, `ALL_CRAWLER_XHS_PLUGIN_PATH`, `ALL_CRAWLER_XHS_COOKIE` | Same pattern for the optional Xiaohongshu plugin. |
| `ALL_CRAWLER_LIVE` | Set to `1` to run opt-in live tests (`pytest`); ignored by the CLI. |

Environment variables are expanded into YAML values via `${VAR}` / `${VAR:-default}`. A `.env` file in the
working directory is loaded first (existing process environment wins). See [configuration.md](configuration.md).

## Commands

### `all-crawler adapters [--json]`

Lists the built-in and optional adapters as a three-column table (`name`, `status`, `notes`). `--json` prints a
JSON array with the same keys.

```sh
all-crawler adapters
all-crawler adapters --json
```

### `all-crawler search PLATFORM QUERY [options]`

Searches one adapter. `PLATFORM` accepts `bing`, `yahoo`, `x` (alias `twitter`), or `xhs` (alias
`xiaohongshu`). `QUERY` is required and non-empty after trimming.

| Option | Description |
| --- | --- |
| `--limit N` | Maximum results; integer `1..1000` (default `10`). Also caps how many HTML pages are planned (`ceil(limit/10)`, minimum 1, capped by `max_pages`). |
| `--region R` | Region code. Bing: `cc` parameter (overrides `bing.regions`). Yahoo: sets region mode (`ei=UTF-8`, `fr2=sa`). |
| `--language L` | Yahoo only: `vl=lang_<language>` (overrides `yahoo.language`); ignored by Bing and X. |
| `--since D` / `--until D` | Bing: both bounds together add `daterange:YYYYMMDD-YYYYMMDD` to the query. X API: mapped to `start_time` / `end_time`; accepts `YYYYMMDD`, `YYYY-MM-DD`, or ISO-8601; invalid values exit `2`. |
| `--dry-run` | Print planned URLs/endpoints and parameters without any network call, browser launch, or socket. |
| `--follow-links` | After parsing results, fetch each result page (HTTP(S) only) and attach `<title>` as `metadata.page_title` and page text (first 500 chars) as the snippet. Also enabled by `bing.follow_links` / `yahoo.follow_links`. |
| `--format table\|json\|csv` | Output format (default `table`). `table` prints numbered rows; `json` prints a JSON array of result objects; `csv` writes a UTF-8 CSV (with header) to stdout. |
| `--out PATH` | Write results to a file instead of printing them, then print the written path. `.csv` suffix **or** `--format csv` writes CSV (UTF-8 with BOM, `utf-8-sig`); otherwise JSON (pretty, UTF-8). |

The CSV columns are `platform,title,url,snippet,author,published_at`. JSON output contains `to_dict()` of each
`SearchResult` (`platform`, `title`, `url`, `snippet`, `author`, `published_at`, `metadata`).

```sh
all-crawler search bing "open source license" --limit 5 --region US --dry-run
all-crawler search yahoo "open source license" --limit 5 --language en --dry-run
all-crawler search x "from:python" --limit 20 --since 2026-01-01 --until 20260131 --dry-run
all-crawler search bing "apache license" --format json --out output/bing.json
all-crawler search yahoo "apache license" --format csv --out output/yahoo.csv
all-crawler search xhs "topic" --dry-run
```

Notes:

- `--dry-run` titles for Bing/Yahoo are `[dry-run] Bing search page` / `[dry-run] Yahoo search page`; X dry-run
  results include `metadata.params` (API mode) or cookie/web-bearer presence booleans (cookie mode).
- Runtime search errors print `error: ...` to stderr and exit `1`; `QueryError` (bad limit/text/date) exits `2`.
- `all-crawler search xhs "topic"` without a configured plugin exits `1`; with `enabled: false` and no plugin
  module, `--dry-run` returns an explanatory placeholder result instead (see [xhs-plugin.md](xhs-plugin.md)).

### `all-crawler config [--json]`

Shows the fully resolved configuration with **all secrets masked** (`ab***yz`, or `***` when the value is 8
characters or shorter; empty secrets show as empty). Default output is a flat `key value` table using dotted keys
(e.g. `browser.no_sandbox`, `x.mode`); `--json` prints the nested object. `source_path` is `null` / `-` when
built-in defaults are in use.

```sh
all-crawler config
all-crawler config --json
all-crawler --config config.example.yaml config
```

### `all-crawler doctor [--json]`

Checks the local environment and prints a readiness report:

- Python version, executable, and `>= 3.10` check;
- config source (path or `(built-in defaults)`);
- whether `selenium` and optional `webdriver-manager` are importable;
- Chrome path detection (`browser.chrome_binary`, then `google-chrome`, `google-chrome-stable`, `chromium`,
  `chromium-browser`, `chrome` on `PATH`, then standard macOS app paths);
- `chromedriver` path detection (`browser.chromedriver` or `PATH`);
- per-adapter readiness: `bing`/`yahoo` need Chrome found; `x` reports API token presence or cookie/web-bearer
  presence (booleans and the words `present`/`missing` only); `xhs` reports whether a plugin module is configured.

The report never includes secret values. With `--json` it is a JSON object suitable for bug reports. Human output
uses `[OK]`, `[!!]`, and `[--]` markers.

```sh
all-crawler doctor
all-crawler doctor --json
```

### `all-crawler demo [--platform bing|yahoo|x|all] [--limit N] [--format table|json|csv]`

Offline parser demo over bundled fixtures in `all_crawler/data/`. It never touches the network, never launches
Chrome, and needs no config or credentials.

- `--platform` defaults to `all` (`bing` 2 results, `yahoo` 2 results, `x` 2 results = 6 total; `x` includes one
  API-shaped result and one cookie-GraphQL-shaped result).
- `--limit N` trims the combined list (`>= 1`, default `10`; a smaller value prints `error: --limit must be >= 1`
  and exits `2`); fewer results than the limit prints what exists.
- `--format` supports `table`, `json`, and `csv`.

```sh
all-crawler demo
all-crawler demo --platform bing --limit 1 --format json
all-crawler demo --platform x --format csv
```

### `all-crawler mcp [--config PATH]`

Starts the stdio MCP server (JSON-RPC 2.0, protocol `2024-11-05`). Reads requests from stdin and writes
`Content-Length`-framed responses to stdout until EOF. A missing/invalid config prints an error and exits `2`.
See [mcp.md](mcp.md) for the tool schemas and host configuration examples.

## Legacy wrappers

`bing_crawler.py` and `yahoo_crawler.py` remain as deprecated thin wrappers around the same CLI:

```sh
python bing_crawler.py --query "apache license" --limit 3 --dry-run
python yahoo_crawler.py "apache license" --dry-run --config config.yaml
```

They accept `--query/-q` (or one positional query), `--limit`, `--region`, `--language`, `--follow-links`,
`--dry-run`, and `--config`, then call `all-crawler search <platform> ...`. With no query they print help and exit
`2` with a pointer to the modern command.
