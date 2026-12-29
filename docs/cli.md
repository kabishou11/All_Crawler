# CLI reference

```sh
all-crawler [--config PATH] [--version] COMMAND [ARGS...]
```

`--config PATH` and `--version` are accepted both before and after any subcommand. `--version` prints `0.2.0`
(the crate version, and nothing else) and exits `0` without loading configuration, even when required subcommand
arguments are omitted (for example `all-crawler search --version`). Unknown flags still exit `2`, and a literal
`--version` query value can be passed after `--` (`all-crawler search bing --dry-run -- --version`). Run
`all-crawler COMMAND --help` for the clap summary; `all-crawler --help` prints the full command list; running
with no subcommand prints help and exits `0`.

## Exit codes

| Code | Meaning | Examples |
| --- | --- | --- |
| `0` | Success, including `--help`, `--version`, no subcommand, and empty-result runs. | `adapters`, `demo`, `config`, `doctor`, `search ... --dry-run` |
| `1` | Runtime failure: network/API, auth, missing Chrome, human-check page, unknown adapter, unconfigured plugin, output I/O. | `search x "q"` without a token, `search xhs "q"` without a plugin, `fetch x <url>` |
| `2` | Usage or configuration error: bad flags, invalid `limit`/query, missing/invalid config file, invalid YAML values, unreadable `--queries-file`, `init` refusing to overwrite. | `search bing ""`, `--config missing.yaml`, `search x "q" --since garbage`, `demo --limit 0` |

## Environment

| Variable | Effect |
| --- | --- |
| `ALL_CRAWLER_CONFIG` | Path to YAML config when `--config` is not passed. Missing file → exit `2`. |
| `ALL_CRAWLER_X_BEARER_TOKEN` | Used by `config.example.yaml`'s `${ALL_CRAWLER_X_BEARER_TOKEN}` placeholder (X API mode). |
| `ALL_CRAWLER_X_COOKIE` | Same pattern for X cookie-session mode (`auth_token` + `ct0`). |
| `ALL_CRAWLER_X_WEB_BEARER` | Same pattern for the X web bearer in cookie mode. |
| `ALL_CRAWLER_XHS_PLUGIN_COMMAND`, `ALL_CRAWLER_XHS_PLUGIN_PATH`, `ALL_CRAWLER_XHS_COOKIE` | Same pattern for the optional Xiaohongshu plugin. |
| `ALL_CRAWLER_LIVE` | Set to `1` to unlock the opt-in live tests (`cargo test --test live -- --ignored`); ignored by the CLI. |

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
| `--since D` / `--until D` | Bing: both bounds together add `daterange:YYYYMMDD-YYYYMMDD` to the query. X API: mapped to `start_time` / `end_time`; accepts `YYYYMMDD`, `YYYY-MM-DD`, or ISO-8601. Dates become `<date>T00:00:00Z`; timestamps are normalized to UTC RFC 3339 (`...Z`), with offset-less datetimes treated as UTC. Invalid values exit `2`. |
| `--dry-run` | Print planned URLs/endpoints and parameters without any network call, browser launch, or socket. |
| `--follow-links` | After parsing results, fetch each result page (HTTP(S) only) and attach `<title>` as `metadata.page_title` and page text (first 500 chars) as the snippet. Also enabled by `bing.follow_links` / `yahoo.follow_links`. |
| `--format table\|json\|csv\|jsonl` | Output format (default `table`). `table` prints numbered rows; `json` prints a pretty JSON array; `csv` writes a UTF-8 CSV (with header, CRLF rows) to stdout; `jsonl` prints one compact JSON object per line. |
| `--out PATH` | Write results to a file instead of printing them, then print the written path. An explicit `--format json`, `csv`, or `jsonl` always selects that file format and wins over the path suffix. Without one (or with `--format table`), `.csv` writes CSV (UTF-8 with BOM), `.jsonl` writes JSONL, and anything else writes pretty JSON. |

The CSV columns are `platform,title,url,snippet,author,published_at`. JSON output contains each `SearchResult`
(`platform`, `title`, `url`, `snippet`, `author`, `published_at`, `metadata`).

```sh
all-crawler search bing "open source license" --limit 5 --region US --dry-run
all-crawler search yahoo "open source license" --limit 5 --language en --dry-run
all-crawler search x "from:python" --limit 20 --since 2026-01-01 --until 20260131 --dry-run
all-crawler search bing "apache license" --format json --out output/bing.json
all-crawler search yahoo "apache license" --format csv --out output/yahoo.csv
all-crawler search bing "apache license" --format jsonl --out output/bing.jsonl
all-crawler search xhs "topic" --dry-run
```

Notes:

- `--dry-run` titles for Bing/Yahoo are `[dry-run] Bing search page` / `[dry-run] Yahoo search page`; X dry-run
  results include `metadata.params` (API mode) or cookie/web-bearer presence booleans (cookie mode).
- Runtime search errors print `error: ...` to stderr and exit `1`; query errors (bad limit/text/date) exit `2`.
- `all-crawler search xhs "topic"` without a configured plugin exits `1`; with no plugin configured at all,
  `--dry-run` returns an explanatory placeholder result instead (see [xhs-plugin.md](xhs-plugin.md)).

### `all-crawler batch PLATFORM [QUERY...] [options]`

Runs several queries against one platform in a single call. With Bing/Yahoo (and no `--dry-run`) all queries
share **one** Chrome session instead of relaunching the browser per query. Each returned row carries
`metadata.query` with the query text it came from.

| Option | Description |
| --- | --- |
| `QUERY...` | One or more positional search texts (validated like `search`). |
| `--queries-file PATH` | Read one query per line (UTF-8; a leading BOM is stripped); blank lines and `#` comments are skipped. Combined with positional queries (positional first, then file lines). Unreadable file → exit `2`. |
| `--limit N` | Maximum results **per query** (default `10`), like `search`. |
| `--limit-total N` | Cap the combined number of rows across all queries (`>= 1`). When the remaining budget is smaller than a query's `--limit`, that query's limit is reduced. |
| `--region`, `--language`, `--since`, `--until`, `--dry-run`, `--follow-links`, `--format`, `--out` | Same as `search`, applied to every query. |

Validation happens before any browser launches or network calls: no queries at all, an empty query text, a bad
`--limit`, or `--limit-total < 1` exit `2` without side effects.

```sh
all-crawler batch bing "apache license" "bsd license" --dry-run
all-crawler batch yahoo --queries-file topics.txt --limit 20 --format json --out output/yahoo.json
all-crawler batch bing "rust async" "tokio" --limit-total 15 --format jsonl
```

### `all-crawler fetch PLATFORM URL [--format table|json] [--out PATH]`

Fetches one HTTP(S) page through a platform adapter and extracts its title and visible text (the same extraction
used by `--follow-links`). Supported platforms: `bing`, `yahoo`, and a configured `xhs` plugin (reporting is
search-only). Non-HTTP(S) URLs are refused with an adapter error (exit `1`) before any browser or plugin starts.

| Option | Description |
| --- | --- |
| `--format table\|json` | `table` (default) prints `Title: …`, `URL: …`, then the text; `json` prints the `PageContent` object (`url`, `title`, `text`, `metadata`). |
| `--out PATH` | Write to a file instead of printing (JSON for `--format json`, text for `--format table`), then print the written path. |

```sh
all-crawler fetch bing https://www.apache.org/licenses/LICENSE-2.0
all-crawler fetch bing https://www.apache.org/licenses/LICENSE-2.0 --format json --out output/license.json
```

### `all-crawler config [--json]`

Prints the resolved configuration with every secret masked. Default output is a flat, dot-separated key/value
table (`key` padded to 38 columns); `--json` prints the same object as JSON. `source_path` is `null` when only
built-in defaults were used.

### `all-crawler doctor [--json]`

Environment readiness report: runtime version, config source, Chrome and chromedriver discovery (config → PATH →
standard macOS app paths), and per-adapter readiness. For `xhs`, a configured plugin is ready only when it
resolves cleanly and its executable is found (missing command, `enabled: true` without a command, or a
Spider_XHS-looking `plugin_path` are reported as not ready). `--json` prints the report object. Never includes
secret values — only booleans, paths, and short status strings.

### `all-crawler demo [--platform bing|yahoo|x|all] [--limit N] [--format table|json|csv|jsonl]`

Offline parser demo from fixtures embedded in the binary (no network, no Chrome). `--limit` (default 10, must be
`>= 1`) trims the rows. `--platform all` (default) chains bing + yahoo + x results.

### `all-crawler init [--path PATH] [--force]`

Writes a commented starter config to `PATH` (default `config.yaml`) — the same content as
`config.example.yaml` — and prints the path. Parent directories are created as needed. Refuses to overwrite an
existing file without `--force` (exit `2`); write failures exit `1`.

```sh
all-crawler init
all-crawler init --path config.yaml --force
```

### `all-crawler mcp [--config PATH]`

Starts the stdio MCP server. See [mcp.md](mcp.md) for the protocol, tools, and host configuration. A bad config
exits `2` before the stdio loop starts.

## Output formats

| Format | Where | Notes |
| --- | --- | --- |
| `table` | stdout | Numbered rows (`index`, `[platform]`, title truncated to 80 chars, URL indented on the next line). Empty input prints `(no results)`. |
| `json` | stdout / `--out` | Pretty JSON array (2-space indent, UTF-8). Files end with a newline. |
| `csv` | stdout / `--out` | Header `platform,title,url,snippet,author,published_at`; CRLF rows; files get a UTF-8 BOM (`utf-8-sig` equivalent). |
| `jsonl` | stdout / `--out` | One compact JSON object per line; files end with a newline. |

`--out` format selection: an explicit `--format json`, `--format csv`, or `--format jsonl` always wins over the
path suffix (so `--format json --out results.csv` writes JSON). With no `--format` — or `--format table`, which
has no file writer — a `.csv` suffix writes CSV, `.jsonl` writes JSONL (both case-insensitive), and anything else
writes JSON. All writers create parent directories and print the written path.

## Exit-code summary by error kind

| Error kind (`CrawlError`) | Exit code | Typical source |
| --- | --- | --- |
| `config` | `2` | Bad config file, invalid values, unknown keys, `init` overwrite refusal |
| `query` | `2` | Empty query, bad `--limit`, invalid `--since`/`--until`, unreadable `--queries-file` |
| `auth` | `1` | Missing/rejected X bearer or cookie session |
| `fetch` | `1` | Network failure, 5xx/429, challenge page, WebDriver failure |
| `adapter` | `1` | Unknown platform, non-HTTP fetch URL, platform without `fetch` |
| `plugin` | `1` | XHS plugin missing, failed, or refused |
