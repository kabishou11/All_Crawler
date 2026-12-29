# Troubleshooting

Start with the offline checks — they never touch the network and never print secrets:

```sh
all-crawler doctor            # human-readable readiness report
all-crawler doctor --json     # paste into bug reports (contains paths only)
all-crawler demo              # confirms parsing works without Chrome/network
all-crawler search bing "apache license" --dry-run --limit 2   # confirms config/args
all-crawler batch bing "a" "b" --dry-run                        # confirms batch planning
```

Exit codes: `0` success, `1` runtime failure (network/auth/Chrome/plugin), `2` usage/config error. See
[cli.md](cli.md) for the full table.

## Browser and Chrome

### `error: ... Could not start Chrome...` (exit 1)

Chrome/Chromium or a matching chromedriver is missing or not found.

- Install Chrome or Chromium.
- Install a **chromedriver that matches your Chrome version** and put it on `PATH`. There is no
  webdriver-manager and no automatic download in the Rust toolkit — that is deliberate (nothing downloads
  executables at runtime except the driver you installed).
- If Chrome or the driver lives in a non-standard place, set `browser.chrome_binary` /
  `browser.chromedriver` in config (`--config`), or run `all-crawler init` to create a starter file.
- Re-run `all-crawler doctor` and check the `chrome` / `chromedriver` lines.

### Chrome fails in Docker/CI with sandbox or `/dev/shm` errors

Use the explicit opt-in in **disposable containers only**:

```yaml
browser:
  no_sandbox: true
```

This adds `--no-sandbox` and `--disable-dev-shm-usage`. It is off by default because it removes Chrome's sandbox.
Never enable it on a normal desktop for everyday browsing.

### `Timed out waiting for search results or a no-results marker`

Bing's ready selectors are `#b_results li.b_algo` (results) or `#b_results li.b_no` (no results). Causes: slow
network, changed Bing markup, or a page that never reaches either state.

- Increase `browser.timeout_seconds` (default 20, max 600).
- Try non-headless (`browser.headless: false`) to see what the page shows.
- Verify with `--dry-run` that the URL is what you expect (query, region, daterange).
- If Bing changed its markup, that's a parser update (fixtures in `tests/fixtures/`), not something to bypass.

### `The remote page asked for a human check...`

All_Crawler detected an obvious CAPTCHA/verification/access-denied page and stopped. This is intentional; it does
not solve, outsource, or evade human checks.

- Slow down: lower `limit`, increase `request_delay_seconds`, search fewer pages.
- Run with `browser.headless: false` and complete the check yourself in the browser window you control.
- Or wait and try later. Repeatedly hitting the site or adding proxy/stealth tricks is out of scope.

Note: an ordinary "no results" page is **not** treated as a challenge and simply returns zero results.

### Bing results are empty or missing

- A `li.b_no` page is parsed as zero organic results. Try a broader query, remove `--since`/`--until` (Bing only
  applies `daterange` when both are given), or change region.
- Sponsored/"recommended for you" blocks and unresolved `bing.com/ck/a` redirects are intentionally skipped.
- Verify `--region` against `bing.regions`; the `cc` parameter comes from the query override or the configured
  region list.

### Yahoo results look wrong or empty

- Yahoo sitelinks, split titles, and URL breadcrumbs are filtered by `src/adapters/yahoo.rs` and `src/text.rs`.
  If markup changed, add a minimal fixture and parser test.
- `--language` maps to `vl=lang_<language>`; `--region` enables `ei=UTF-8&fr2=sa`.
- Yahoo has no ready-CSS wait beyond `<body>`; slow pages may need a larger `browser.timeout_seconds`.

### Follow-links doesn't add page titles

- Follow-links requires `--follow-links` **or** `bing.follow_links: true` / `yahoo.follow_links: true`.
- Only HTTP(S) URLs are fetched; pages that fail/timing out are skipped without failing the search.
- `metadata.page_title` is only set when the page has a non-empty `<title>`. Snippets become the first 500 chars of
  cleaned page text.
- It also fetches each result page through the same Chrome session, so it is slower and may trigger rate limits;
  keep `limit` small and delays polite.

## Batch and fetch

### `batch` exits 2 with "at least one query is required"

- Pass at least one positional `QUERY`, or a `--queries-file` with non-comment lines. Blank lines and `#`
  comments are skipped.
- `--limit-total` must be `>= 1`; every query is validated before any browser launches.

### `batch` launched only one Chrome for many queries

That is the feature: one shared session per batch (when not `--dry-run` and no injected fetcher). Each row still
carries `metadata.query` so you can tell results apart.

### `fetch` exits 1 with "Refusing to fetch non-http(s) URL"

Only absolute `http(s)://` URLs with a host are fetched — `file:`, `javascript:`, `ftp:`, and relative paths are
refused before any browser or plugin starts. This is a safety guard, not a bug.

### `fetch x <url>` exits 1 with "does not implement fetch"

Reporting on X is search-only. Use `fetch` with `bing`, `yahoo`, or a configured `xhs` plugin.

## Configuration and `.env`

### `error: config file not found` (exit 2)

- A path passed with `--config` or set in `ALL_CRAWLER_CONFIG` must exist. Check the path and `~` expansion.
- With no explicit path, only `./config.yaml` in the current working directory is loaded. **`config.example.yaml`
  is not loaded automatically** (it is a template). Run `all-crawler init`, copy it to `config.yaml`, or pass
  `--config config.example.yaml`.

### `error: could not parse YAML...` / `... must be ...` (exit 2)

- The message names the offending key (e.g. `bing.max_pages must be <= 50`). Fix indentation/types.
- Sections (`browser`, `bing`, `yahoo`, `x`, `xhs`) must be mappings. Booleans need `true`/`false` (or
  yes/no/on/off/1/0) — not arbitrary strings.
- Numeric fields reject booleans, non-finite values, and out-of-range values. `x.mode` must be `api` or `cookie`.
- `bing.regions` must be a non-empty list (or comma-separated string); `[]`/empty falls back to `["US"]`, while
  `[""]`/blank-only raises an error.
- Unknown keys are rejected by name. The old `xhs.plugin_module` key is rejected with a pointer at its
  replacement, `xhs.plugin_command`.

### Environment variables / `.env` seem ignored

Environment variables only populate config through `${VAR}` or `${VAR:-default}` placeholders inside YAML values
(including inside lists). A bare `ALL_CRAWLER_X_BEARER_TOKEN` with no config file does nothing because built-in
defaults have empty tokens. Use `config.example.yaml` (which contains `${...}` placeholders) as `config.yaml` or
pass `--config config.example.yaml`.

Other checks:

- `.env` is read from the **current working directory**.
- Existing process environment variables always win over `.env`.
- The parser supports `export KEY=value`, quotes, inline ` #` comments on unquoted values, and a UTF-8 BOM;
  malformed lines without `=` are ignored.

### `all-crawler config` shows `***` instead of my token

That's the masking feature: values longer than 8 characters show first/last two characters (`ab***yz`); shorter
non-empty values show `***`. `--json` masks the same way and `doctor` only prints presence. Never paste real
secrets into issues.

## X (Twitter)

### `error: X API mode needs ALL_CRAWLER_X_BEARER_TOKEN...` (exit 1)

- Set `x.mode: api`, ensure the config file containing `bearer_token: "${ALL_CRAWLER_X_BEARER_TOKEN}"` is loaded,
  and set the token in the environment or `.env`.
- `ALL_CRAWLER_X_BEARER_TOKEN` is the documented placeholder; you can also put the token directly in a local
  gitignored `config.yaml`.

### `error: X API rejected the bearer token (HTTP 401/403)` (exit 1)

The token is invalid/revoked or lacks access to recent search. Regenerate it in the X developer portal and check
your app's access level. This project ships no token.

### `error: X API rate limit exceeded (HTTP 429). Rate limit resets at ...` (exit 1)

The message includes the UTC time parsed from `x-rate-limit-reset` when provided. Wait for the window to pass; the
adapter does not auto-retry or rotate proxies/tokens. Reduce `limit` (and API pagination requests).

### Cookie mode errors (`WEB_BEARER`, rejected session, GraphQL failures)

- `x.mode: cookie` needs `x.cookie` containing both `auth_token` and `ct0` from **your own** logged-in browser
  session, and `x.web_bearer` copied from that session's `Authorization` header. Never use someone else's cookies.
- HTTP 401/403 means the cookies/web bearer expired — refresh both from your browser.
- If GraphQL calls fail while credentials look valid, X likely rotated its query id. Copy the new query id from the
  failing request in your own DevTools into `x.search_query_id`.
- Cookie mode fetches a single page; it does not paginate.

### `error: X API returned non-JSON` / `unexpected JSON` (exit 1)

The endpoint returned HTML or non-object JSON (proxy page, error gateway, wrong `x.api_base`). Check network and
`x.api_base` (default `https://api.twitter.com/2`).

### Invalid `--since` / `--until` (exit 2)

Accepted: `YYYYMMDD`, `YYYY-MM-DD`, or an ISO-8601 timestamp. Dates become `<date>T00:00:00Z`; timestamps are
normalized to UTC (`...Z`), and offset-less datetimes are treated as UTC. Both are validated before any HTTP
call; invalid dates raise a query error and exit `2`.

## Xiaohongshu (`xhs`) plugin slot

- `all-crawler search xhs "topic"` with no plugin → exit `1` with setup help. This is expected: no
  crawler is bundled. See [xhs-plugin.md](xhs-plugin.md).
- `all-crawler search xhs "topic" --dry-run` with no plugin → exit `0`, one placeholder result with
  `metadata.configured: false`.
- `enabled: true` without `plugin_command` → error even for dry-run. Set `plugin_command` (an executable + args,
  YAML list or whitespace-split string) or set `enabled: false`.
- `all-crawler doctor` marks `xhs` not ready when the plugin executable is missing (`optional plugin command not
  found`), `enabled: true` has no `plugin_command` (`optional plugin misconfigured`), or `plugin_path` looks like
  Spider_XHS.
- "path looks like a Spider_XHS checkout" → the loader refuses trees with `static/xhs_xray.js`,
  `apis/xhs_pc_apis.py`, or `xhs_utils/xhs_util.py`. Write your own wrapper; this project will not run that tree.
- "Could not start XHS plugin command" → the program in `plugin_command[0]` is not executable or does not exist.
  Check the path (use a YAML list when any argument contains spaces).
- "XHS plugin produced no output" / "returned invalid JSON" → your executable must write exactly one JSON line to
  stdout for each stdin request; stderr is quoted in the error to help debugging.
- "response is missing a 'results' array" / "missing a 'page' field" → check the response shapes in
  [xhs-plugin.md](xhs-plugin.md); try `examples/xhs_local_plugin.rs` as a reference.
- The old `xhs.plugin_module` config key is gone with the Python implementation; the config error tells you to
  use `xhs.plugin_command` instead.

## MCP server

- **No response to a request?** If your message has no `"id"`, it is a JSON-RPC notification and the server
  intentionally never replies. Add an `id` to get a response.
- **Nothing on stdout?** Output is `Content-Length: N\r\n\r\n<json>` framed. If you're driving it manually with a
  pipe, send newline-delimited JSON (supported) or proper frames and read until EOF. Don't write logs to stdout.
- **Parse error `-32700`** — non-JSON input, bad/missing/duplicate `Content-Length`, a payload over 16 MiB, or a
  truncated frame; the loop continues to the next message.
- **Invalid request `-32600`** — message wasn't an object or had a non-string/missing method.
- **Method not found `-32601`** — only `initialize`, `ping`, `tools/list`, `tools/call` exist.
- **Invalid params `-32602`** — `tools/call` `params` or `params.arguments` wasn't an object.
- **Tool failed** — check `result.isError` and the text content (e.g. missing platform/query, limit out of range,
  missing credentials, `queries` not an array of strings).
- **Host can't find `all-crawler`** — install it with `cargo install --path .` so the binary is on `PATH`, or use
  the absolute path in `command`.
- **`all-crawler mcp` exits 2 on startup** — bad `--config` / `ALL_CRAWLER_CONFIG`; the error is printed to stderr.

See [mcp.md](mcp.md) for schemas, host snippets, and a session example.

## Offline demo and tests

- `all-crawler demo` needs no Chrome, config, or credentials. Fixtures are embedded in the binary via
  `include_str!`, so a failing demo means the build itself is broken — rebuild with `cargo build`.
- `demo --limit` trims the combined result list. `--platform all` has 6 bundled results total.
- Live tests are `#[ignore]`d; run them only deliberately with
  `ALL_CRAWLER_LIVE=1 cargo test --test live -- --ignored`. Don't set the variable in CI.
- Build/lint problems: `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, and
  `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` must all be clean before committing.

## Still stuck?

Open an issue with:

1. the command you ran (no real tokens/cookies),
2. `all-crawler --version` and `all-crawler doctor --json` output (masked paths only),
3. expected vs. actual behavior, and whether `--dry-run` works.

Security problems: report privately per [SECURITY.md](../SECURITY.md), not in a public issue.
