# Xiaohongshu optional plugin

All_Crawler does **not** include a Xiaohongshu crawler.

It does not copy [Spider_XHS](https://github.com/cv-cat/Spider_XHS) or the owner's fork, and it will not run a
plugin whose path looks like that project (signature JS under `static/`, `apis/xhs_pc_apis.py`,
`xhs_utils/xhs_util.py`, and similar). Those trees have no license file, and this toolkit will not ship login
bypass, signature cracking, or creator-platform upload scripts.

What it *does* provide is a narrow, explicit **plugin slot**: if you already have code you are allowed to run, you
can wire it in as an external executable without modifying All_Crawler. The protocol is language-agnostic —
Rust, Python, Go, or a shell script all work.

## What you can do

1. Export cookies from **your own** logged-in Xiaohongshu session and keep them in `.env`
   (`ALL_CRAWLER_XHS_COOKIE`) or `config.yaml` (`xhs.cookie`). Never commit them.
2. Write an executable that talks to an API or local tool **you** are allowed to run. A reference implementation
   is [`examples/xhs_local_plugin.rs`](../examples/xhs_local_plugin.rs).
3. Make it speak the JSON-lines protocol: read **one JSON request line** on stdin, write **one JSON response
   line** on stdout.
4. Point All_Crawler at that executable via `xhs.plugin_command`.

## Protocol

All_Crawler spawns the command, passes your cookie in the environment variable `ALL_CRAWLER_XHS_COOKIE` (and the
optional `xhs.plugin_path` as `ALL_CRAWLER_XHS_PLUGIN_PATH`), writes one request line to stdin, closes stdin, and
reads the first non-empty line of stdout.

### Search request

```json
{"action": "search", "query": {
  "text": "topic", "limit": 10, "region": null, "language": null,
  "since": null, "until": null, "dry_run": false, "follow_links": false
}}
```

Response (one line, UTF-8):

```json
{"results": [
  {"platform": "xhs", "title": "…", "url": "https://www.xiaohongshu.com/…",
   "snippet": "…", "author": null, "published_at": null, "metadata": {}}
]}
```

`results` is required and each item must deserialize into the `SearchResult` shape above (`platform` defaults to
`xhs`). All_Crawler truncates the list to `query.limit` for you.

### Fetch request

```json
{"action": "fetch", "url": "https://www.xiaohongshu.com/explore/…"}
```

Response:

```json
{"page": {"url": "…", "title": "…", "text": "…", "metadata": {}}}
```

`page` may be `null` to mean "not found / unsupported".

### Errors

Report failures as an `error` field instead of failing silently:

```json
{"error": "login required"}
```

Exit codes are ignored; stderr is included in the error message when no valid JSON line was produced.

## Configuration

```yaml
xhs:
  enabled: true
  plugin_command: ["/home/you/bin/my-xhs-wrapper", "--verbose"]
  # string form (whitespace-split) also accepted:
  # plugin_command: "/home/you/bin/my-xhs-wrapper --verbose"
  cookie: "${ALL_CRAWLER_XHS_COOKIE}"
```

Prefer the YAML **list** form when any argument contains spaces. Via `.env` (values only reach the config if the
YAML uses `${...}` placeholders; `config.example.yaml` already does):

```dotenv
ALL_CRAWLER_XHS_PLUGIN_COMMAND=/home/you/bin/my-xhs-wrapper --verbose
ALL_CRAWLER_XHS_COOKIE=your_own_cookie_string
```

Try the reference plugin from this repository:

```sh
cargo build --example xhs_local_plugin
all-crawler search xhs "topic" --dry-run   # still offline: dry-run needs no plugin
cat <<< '{"action":"search","query":{"text":"topic","limit":1}}' \
  | target/debug/examples/xhs_local_plugin
```

## Loader behavior (`src/adapters/xhs.rs`)

- If `xhs.enabled`, `xhs.plugin_command`, and `xhs.plugin_path` are all unset/false → no plugin.
- If `plugin_path` is set, exists, and contains any Spider_XHS marker (`static/xhs_xray.js`,
  `apis/xhs_pc_apis.py`, `xhs_utils/xhs_util.py`) → plugin error mentioning `Spider_XHS` and refusing to run
  the tree.
- If `enabled` is true but no `plugin_command` is set → plugin error with setup help.
- Otherwise the command runs as a **child process** with your user permissions. Spawn failures, missing output,
  invalid JSON, missing `results`/`page`, or an `error` field all raise plugin errors that quote the plugin's
  response tail. `plugin_command` set with `enabled: false` still loads the plugin (the flag only controls the
  error when nothing is configured).
- The marker check is a best-effort refusal, not a sandbox — only point `plugin_command` at programs you trust.

## Behavior when unconfigured

- `all-crawler search xhs "topic" --dry-run` with no plugin configured (`enabled: false`, no command/path) returns
  one explanatory placeholder with `metadata.configured: false` and exits `0`.
- `all-crawler search xhs "topic"` (live) with no plugin configured exits `1` with setup instructions.
- `all-crawler fetch xhs <url>` with no plugin configured exits `1` the same way.
- `all-crawler doctor` reports `xhs` readiness as `optional plugin not configured (Xiaohongshu is not bundled)`,
  `optional plugin command configured: <program>` (only when the executable is found), `optional plugin command
  not found: <program>`, or `optional plugin misconfigured: ...` for `enabled: true` without a command or a
  refused `plugin_path` — never cookies.
- If `xhs.enabled: true` but no `plugin_command` is set, even `--dry-run` raises the setup-help error.

## Migrating from the old Python plugin

The Python-era `xhs.plugin_module` (in-process import of `create_adapter`) was removed with the Python
implementation. Its config key now fails validation with a message pointing at `xhs.plugin_command`. Porting is
mechanical: wrap your existing module in a tiny executable that reads one JSON line, calls your code, and prints
one JSON line — `examples/xhs_local_plugin.rs` shows the exact shapes.

## What this project will not do

- Scrape competitor notes, rewrite them, and auto-publish.
- Bundle `xhs_xray.js`, creator `sign` scripts, or `.env` files from other repos.
- Pretend Xiaohongshu support is built in when the plugin is missing.
- Act as your plugin's security review or license compliance check — that responsibility is yours.

See [scope-and-non-goals.md](scope-and-non-goals.md) and [security.md](security.md).
