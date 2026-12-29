# Configuration

All_Crawler works with **zero configuration** using built-in defaults. You only need a config file when you want
to choose regions, limits, or credentials.

## Precedence and file discovery

Values are resolved in this order (lowest to highest):

1. **Built-in defaults** in `all_crawler::config` (`AppConfig::default()` and its nested structs).
2. **`.env`** in the current working directory, if present. It is loaded into the process environment before
   YAML expansion; variables already set in the real environment are **never overridden**.
3. **Config file**, chosen as:
   - `--config PATH` (accepted before or after the subcommand), else
   - `ALL_CRAWLER_CONFIG`, else
   - `./config.yaml` if it exists.
   - `config.example.yaml` is a **template only** and is never loaded automatically. If no config file is found,
     built-in defaults apply (`source_path` is `null`). If an explicitly requested path or `ALL_CRAWLER_CONFIG`
     does not exist, loading fails with a config error (CLI exit `2`).
4. **`${VAR}` / `${VAR:-default}` expansion** inside YAML string values (including strings inside lists). Missing
   variables expand to the default (`""` if no default is given).

`load_config(explicit_path, load_dotenv)` is the library entry point; pass `load_dotenv: false` to skip `.env`
loading for tests or embedded use. The CLI and MCP server always load `.env` first.

> Environment variables only influence config through `${...}` placeholders in YAML. For example, with no
> config file at all, setting `ALL_CRAWLER_X_BEARER_TOKEN` does nothing; copy `config.example.yaml` to
> `config.yaml` (or pass `--config config.example.yaml`, or run `all-crawler init`) so the placeholder
> `bearer_token: "${ALL_CRAWLER_X_BEARER_TOKEN}"` is present.

## Quick start

```sh
cp config.example.yaml config.yaml   # gitignored, or: all-crawler init
cp .env.example .env                 # gitignored
all-crawler config                   # verify, secrets masked
```

Use a file elsewhere or pass it explicitly:

```sh
all-crawler --config path/to/config.yaml search bing "apache license" --dry-run
all-crawler search yahoo "apache license" --config path/to/config.yaml --dry-run
```

## Environment file (`.env`) format

The built-in parser is intentionally small and predictable:

- `KEY=VALUE` lines; blank lines and lines starting with `#` are ignored.
- A leading UTF-8 BOM is accepted.
- `export KEY=VALUE` is accepted (`export ` prefix stripped).
- Values wrapped in single `'...'` or double `"..."` quotes are taken literally; inside double quotes `\n`
  becomes a newline and `\"` becomes a quote.
- Unquoted values may have inline comments introduced by ` #` or a tab followed by `#`; trailing whitespace is
  trimmed.
- Existing environment variables win; `.env` never overwrites them.
- Lines without `=`, empty keys, or other malformed lines are skipped.

## Configuration reference

### Root

| Key | Type | Default | Validation / notes |
| --- | --- | --- | --- |
| `output_dir` | string | `./output` | Stored for callers; empty/`null` falls back to default. CLI `--out` takes an explicit path. |
| `request_delay_seconds` | float | `1.0` | Finite number `0..300`; bools rejected. Applied after each WebDriver page load. |
| `user_agent` | string | Chrome 120 Linux UA | Empty/`null` falls back to default. Passed to Chrome and HTTP clients. |
| `browser` | mapping | see below | Non-mapping raises a config error. |
| `bing` | mapping | see below | Non-mapping raises a config error. |
| `yahoo` | mapping | see below | Non-mapping raises a config error. |
| `x` | mapping | see below | Non-mapping raises a config error. |
| `xhs` | mapping | see below | Non-mapping raises a config error. |

Unknown keys anywhere raise a config error naming the full key path (e.g. `unknown config key bing.pages`);
the legacy `xhs.plugin_module` key gets a dedicated error pointing at its replacement, `xhs.plugin_command`.
Booleans accept YAML booleans and the strings
`true/false`, `yes/no`, `on/off`, `1/0` (case-insensitive); `null`/empty (including the string sentinels `null`,
`None`, `none`) uses the default. Integers reject booleans, floats, and fractional numeric strings; floats reject
booleans and non-finite values; out-of-range or non-numeric values raise a config error naming the key. String
fields reject lists/mappings.

### `browser`

| Key | Type | Default | Validation / notes |
| --- | --- | --- | --- |
| `headless` | bool | `true` | Set `false` to watch Chrome (also useful to complete a human check yourself). |
| `timeout_seconds` | int | `20` | `1..600`; used for body and ready-CSS waits. |
| `window_width` | int | `1280` | `200..10000`. |
| `window_height` | int | `720` | `200..10000`. |
| `chrome_binary` | string/null | `null` | Explicit Chrome/Chromium executable path; `null` lets chromedriver find the default installation. |
| `chromedriver` | string/null | `null` | Explicit chromedriver path; `null` searches `PATH`. There is no webdriver-manager and no automatic download — install a driver matching your Chrome. |
| `no_sandbox` | bool | `false` | Opt-in only: adds `--no-sandbox` and `--disable-dev-shm-usage`. Use only in disposable containers. Default keeps Chrome's sandbox enabled. |

### `bing`

| Key | Type | Default | Validation / notes |
| --- | --- | --- | --- |
| `base_url` | string | `https://www.bing.com/search` | Search endpoint. |
| `regions` | list or comma string | `["US"]` | One or more non-empty region codes; `[]`/empty uses `["US"]`; all-blank entries raise a config error. Comma string `"US, DE"` becomes `["US", "DE"]`. |
| `max_pages` | int | `3` | `1..50`. Effective pages per region = `min(max_pages, ceil(limit/10))`. |
| `follow_links` | bool | `false` | Fetch each result page for `<title>` + text snippet (also enabled per query with `--follow-links`). |

### `yahoo`

| Key | Type | Default | Validation / notes |
| --- | --- | --- | --- |
| `base_url` | string | `https://search.yahoo.com/search` | Search endpoint. |
| `language` | string | `en` | Passed as `vl=lang_<language>`. |
| `region` | string | `US` | When non-empty and not overridden, adds `ei=UTF-8&fr2=sa` to the URL. |
| `max_pages` | int | `3` | `1..50`. Effective pages = `min(max_pages, ceil(limit/10))`. |
| `follow_links` | bool | `false` | Same behavior as Bing. |

### `x`

| Key | Type | Default | Validation / notes |
| --- | --- | --- | --- |
| `mode` | `api` or `cookie` | `api` | Case-insensitive; anything else raises a config error. |
| `api_base` | string | `https://api.twitter.com/2` | Endpoint base; adapter appends `/tweets/search/recent`. |
| `bearer_token` | string | `""` | App-level bearer from your X developer portal. Required in `api` mode. |
| `cookie` | string | `""` | Cookie header from **your own** logged-in session; must contain `auth_token` and `ct0`. Used in `cookie` mode. |
| `web_bearer` | string | `""` | `Authorization` bearer copied from that same session's DevTools. Required in `cookie` mode. A `Bearer ` prefix is added if missing. |
| `graphql_endpoint` | string | `https://twitter.com/i/api/graphql` | Base for cookie-mode `SearchTimeline` calls. |
| `search_query_id` | string | built-in sample id | Rotates on X's side; override from your own DevTools if cookie mode fails. Not a credential. |

### `xhs`

| Key | Type | Default | Validation / notes |
| --- | --- | --- | --- |
| `enabled` | bool | `false` | Must be true (or `plugin_command`/`plugin_path` set) to load a plugin; no crawler ships in this repo. |
| `plugin_command` | list or string | `[]` | External executable + arguments speaking the JSON-lines plugin protocol. A YAML list is preferred when an argument contains spaces; a plain string is whitespace-split. Empty string/`[]` means unset. Replaces the old Python `plugin_module`. |
| `plugin_path` | string | `""` | Optional working directory passed to the plugin via `ALL_CRAWLER_XHS_PLUGIN_PATH`. Refused if it looks like a Spider_XHS checkout. |
| `cookie` | string | `""` | Your own Xiaohongshu cookies; passed to the plugin via `ALL_CRAWLER_XHS_COOKIE`. |

Changing `x.mode` between `api` and `cookie` is the only mode switch. Missing/blank credentials are detected at
search time (`AuthError`), except `--dry-run`, which only reports presence booleans.

## Examples

### X API mode

`config.yaml`:

```yaml
x:
  mode: api
  bearer_token: "${ALL_CRAWLER_X_BEARER_TOKEN}"
```

`.env` (gitignored):

```dotenv
ALL_CRAWLER_X_BEARER_TOKEN=your_developer_portal_bearer
```

### X cookie mode (your own session only)

```yaml
x:
  mode: cookie
  cookie: "${ALL_CRAWLER_X_COOKIE}"
  web_bearer: "${ALL_CRAWLER_X_WEB_BEARER}"
  # search_query_id: "copy_a_fresh_id_from_your_own_devtools_if_needed"
```

```dotenv
ALL_CRAWLER_X_COOKIE=auth_token=...; ct0=...
ALL_CRAWLER_X_WEB_BEARER=Bearer ...
```

### Optional Xiaohongshu plugin

```yaml
xhs:
  enabled: true
  plugin_command: ["/home/you/bin/my-xhs-wrapper", "--verbose"]
  # or the string form: plugin_command: "/home/you/bin/my-xhs-wrapper --verbose"
  cookie: "${ALL_CRAWLER_XHS_COOKIE}"
```

See [xhs-plugin.md](xhs-plugin.md). Never commit real tokens or cookies; `.env` and `config.yaml` are ignored by
`.gitignore`.

## Secrets and masking

`all-crawler config` and MCP `show_config` print the resolved config via `public_view`:

- `x.bearer_token`, `x.cookie`, `x.web_bearer`, and `xhs.cookie` are masked as `ab***yz` when longer than 8
  characters, `***` when 1–8 characters, and `""` when unset.
- `all-crawler doctor` prints only presence/absence words, paths, and plugin readiness; it never prints credential
  values (XHS plugin readiness checks that the configured command resolves and its executable exists).
- Config errors mention the key and offending value for non-secret typed fields; avoid putting secrets in fields
  that are not secret-typed.

`config.example.yaml` shows the expected placeholders. If a key is missing or `null`, its default applies, which
means an unset environment variable expands to `""` and triggers the usual missing-credential error at search
time — never a silent fallback to someone else's token.
