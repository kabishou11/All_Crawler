<p align="center">
  <img src="assets/social-preview.svg" alt="All_Crawler — Bing · Yahoo · X, native Rust" width="820">
</p>

<h1 align="center">All_Crawler</h1>

<p align="center"><strong>Three search adapters. One honest plugin slot. Zero dark arts — now native Rust.</strong></p>

<p align="center">
  <a href="https://github.com/kabishou11/All_Crawler/actions/workflows/tests.yml"><img src="https://github.com/kabishou11/All_Crawler/actions/workflows/tests.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache--2.0-blue.svg" alt="License: Apache-2.0"></a>
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/rust-1.88%2B-dea584.svg" alt="Rust 1.88+"></a>
  <a href="docs/mcp.md"><img src="https://img.shields.io/badge/MCP-stdio-d5472a.svg" alt="MCP stdio"></a>
  <a href="docs/development.md"><img src="https://img.shields.io/badge/tests-offline--first-2b5a86.svg" alt="Offline-first tests"></a>
</p>

**English** · [简体中文](README.zh-CN.md)

All_Crawler is a small, fast, single-binary **Rust** toolkit for **Bing** and **Yahoo** HTML search (Chrome driven
through the W3C WebDriver protocol — no Selenium, no webdriver-manager) and **authenticated X (Twitter)** search,
with a CLI (`all-crawler`), an embeddable library API, a stdio **MCP server** for agents, and one optional
**Xiaohongshu plugin slot** that runs any executable speaking a tiny JSON-lines protocol.

> **Scope, up front.** This repository does **not** search Google, Yandex, YouTube, or TikTok. It does **not**
> solve CAPTCHAs, bypass anti-bot systems, hide WebDriver, or spoof fingerprints. It does **not** bundle a
> Xiaohongshu crawler, Spider_XHS source, or signature JS. It has no website, web UI, or deploy workflow.
> Read [Scope and non-goals](docs/scope-and-non-goals.md) before contributing.

---

## 60-second tour (offline)

Requires Rust 1.88+ (`rustup`). No API key, no Chrome, no chromedriver, and no network needed for these:

```sh
git clone https://github.com/kabishou11/All_Crawler.git
cd All_Crawler
cargo build

cargo run -- demo                    # parse bundled fixtures (Bing + Yahoo + X)
cargo run -- demo --platform x --format json
cargo run -- doctor                  # Chrome / chromedriver / credential readiness
cargo run -- search bing "apache license" --dry-run --limit 2
cargo run -- adapters --json
cargo run -- batch bing "apache license" "bsd license" --dry-run --format json
```

`demo` parses fixtures embedded into the binary and never touches the network:

```text
  1. [bing] Apache License 2.0
      https://example.com/apache
  2. [bing] NOTICE file howto
      https://example.org/notice
  3. [yahoo] Yahoo result one
      https://example.com/yahoo-one
  ...
  5. [x] hello from the documented API
      https://x.com/ada/status/123
```

`--dry-run` prints the URLs/API endpoints that would be used and opens no socket and no browser. `doctor` never
prints secret values.

## What ships

| Adapter | How it works | Auth | Limits / behavior |
| --- | --- | --- | --- |
| `bing` | Chrome via chromedriver's **W3C WebDriver** protocol (built-in client, no Selenium), parses Bing organic results | None | Up to `max_pages` (default 3) pages per region, 10 results/page; stops on a no-results marker; unwraps `bing.com/ck/a`; stops on human-check pages |
| `yahoo` | Same WebDriver path, parses Yahoo main results | None | Up to `max_pages` (default 3) pages; filters sitelinks; cleans split titles and breadcrumbs |
| `x` / `twitter` | Official X API v2 **or** cookie-session GraphQL | Your bearer token **or** cookies exported from **your own** browser session | API mode maps `since`/`until` to `start_time`/`end_time` and follows `next_token`; 429 reports reset time; cookie mode is one page |
| `xhs` | **Optional plugin slot** — runs an external executable you supply | Your own cookies (plugin-defined) | No crawler, no signature assets bundled; refuses Spider_XHS-looking trees |

Shared HTML behavior lives in one pagination loop: deterministic planned URLs, ready-CSS wait, no-results early
stop, URL dedupe, limit trimming, and optional **follow-links** that fetch each result page and attach its real
`<title>` as `metadata.page_title` plus a text snippet.

### Focused extras

- **`batch`** — run many queries in one command, sharing a single Chrome session; each row is tagged with
  `metadata.query`, and `--limit-total` caps the combined output.
- **`fetch`** — fetch one HTTP(S) page through an adapter and get its title and visible text.
- **JSONL** — `--format jsonl` (and `--out results.jsonl`) for streaming-friendly output, alongside `table`,
  `json`, and `csv`.
- **`init`** — write a commented starter `config.yaml` (`--force` to overwrite).
- **MCP additions** — `batch_search` and `fetch_page` tools join `search`, `list_adapters`, `show_config`, and
  `doctor`.

## Install

```sh
cargo install --path .        # installs the `all-crawler` binary
```

Or use the repo directly (`cargo run -- …`). Live Bing/Yahoo search additionally needs Chrome/Chromium and a
matching `chromedriver` on `PATH` (or `browser.chrome_binary` / `browser.chromedriver` in config);
`all-crawler doctor` checks what it can find.

```sh
cargo run -- init                   # writes config.yaml (gitignored)
cp .env.example .env                # gitignored
all-crawler search bing "apache license" --dry-run --limit 5
```

## CLI at a glance

```sh
all-crawler adapters [--json]
all-crawler search bing "open source" --limit 10 --region US
all-crawler search yahoo "open source" --limit 10 --language en --out output/yahoo.csv
all-crawler search x "from:python" --limit 20 --since 2026-01-01 --until 20260131
all-crawler batch bing --queries-file topics.txt --limit-total 50 --format jsonl
all-crawler fetch bing https://www.apache.org/licenses/LICENSE-2.0
all-crawler config [--json]          # flat key/value table by default; secrets masked
all-crawler doctor [--json]          # environment readiness; no secrets
all-crawler demo [--platform bing|yahoo|x|all] [--limit N] [--format table|json|csv|jsonl]
all-crawler init [--path config.yaml] [--force]
all-crawler mcp                      # stdio MCP server
```

- `--config PATH` and `--version` work **before or after** the subcommand; `--version` prints exactly `0.2.0`
  even when required subcommand arguments are omitted.
- Exit codes: `0` success/help, `1` runtime failure (network, auth, Chrome, plugin), `2` usage/config error.
- `--format` supports `table`, `json`, `csv`, `jsonl` (search/batch/demo); `--out PATH` writes the file
  (explicit `--format json`/`csv`/`jsonl` wins over `.csv`/`.jsonl` suffix detection; CSV is UTF-8 with BOM)
  and prints the path.
- `search` options: `--limit` (1–1000), `--region`, `--language`, `--since`, `--until`, `--dry-run`,
  `--follow-links`, `--format`, `--out`.
- `batch` adds `QUERY...`, `--queries-file` (one query per line, `#` comments), and `--limit-total`.

Full reference: [docs/cli.md](docs/cli.md).

## Library API

Everything the CLI does is a library call on [`Toolkit`](docs/architecture.md):

```rust
use all_crawler::{SearchQuery, Toolkit};

fn main() -> Result<(), all_crawler::CrawlError> {
    let toolkit = Toolkit::from_path(None)?;               // ./config.yaml + .env if present
    let query = SearchQuery::new("apache license", 5)?
        .region("US")
        .dry_run(true);
    for result in toolkit.search("bing", &query)? {
        println!("[{}] {} — {}", result.platform, result.title, result.url);
    }
    Ok(())
}
```

Adapters, the WebDriver client, config loading/masking, output writers, and the MCP server are all public modules
— inject your own [`PageFetcher`](docs/architecture.md) or HTTP transport for fully offline tests.

## Configuration

Precedence: built-in defaults → `.env` in the working directory (never overriding existing env vars) → config file
(`--config` / `ALL_CRAWLER_CONFIG` / `./config.yaml`) → `${VAR}` / `${VAR:-default}` expansion. **`config.example.yaml`
is a template only and is never auto-loaded.**

```yaml
# config.yaml (gitignored)
x:
  mode: api                                   # or: cookie
  bearer_token: "${ALL_CRAWLER_X_BEARER_TOKEN}"
bing:
  max_pages: 3
  regions: ["US"]
  follow_links: false
browser:
  headless: true
  no_sandbox: false                           # opt-in for disposable containers only
```

```dotenv
# .env (gitignored)
ALL_CRAWLER_X_BEARER_TOKEN=your_developer_portal_bearer
```

Every key is validated with a config error naming the offending field; `all-crawler config` shows the resolved
values with all tokens/cookies masked (`ab***yz`). The `.env` parser supports `export KEY=VALUE`, quotes, inline
comments, and a UTF-8 BOM. Environment variables populate credentials only where the YAML has `${...}`
placeholders — copy `config.example.yaml` to `config.yaml` or pass it explicitly.

Reference for all keys, ranges, and masking rules: [docs/configuration.md](docs/configuration.md).

## X (Twitter): two documented modes

**API mode (default).** Create your own app in the X developer portal, copy its bearer token, and put it in
`.env`/config. The adapter calls the documented `/2/tweets/search/recent` endpoint, maps `--since`/`--until` to
`start_time`/`end_time`, pages with `next_token` up to `--limit`, and reports 429 reset windows.

**Cookie mode.** Export cookies from **your own logged-in session** (`auth_token` + `ct0`) plus the web bearer
copied from that same session's DevTools. The adapter calls one documented GraphQL endpoint. GraphQL query ids
rotate; set `x.search_query_id` from your own DevTools when calls start failing. Never use anyone else's cookies.

No token, cookie, or account is bundled or hard-coded. 401/403 → auth error (exit `1`).

## Xiaohongshu: bring your own plugin

`xhs` is a slot, not a crawler. Point `xhs.plugin_command` at any executable (Rust, Python, shell, anything) that
reads one JSON request line on stdin and writes one JSON response line on stdout:

```yaml
xhs:
  plugin_command: ["target/release/examples/xhs_local_plugin"]
  cookie: "${ALL_CRAWLER_XHS_COOKIE}"
```

Requests: `{"action":"search","query":{...}}` and `{"action":"fetch","url":"..."}`; your cookie is passed through
the `ALL_CRAWLER_XHS_COOKIE` environment variable. See the reference plugin at
[`examples/xhs_local_plugin.rs`](examples/xhs_local_plugin.rs) and the contract in
[docs/xhs-plugin.md](docs/xhs-plugin.md). Paths that look like a Spider_XHS checkout are refused with an
explanation.

## MCP server (for agents)

`all-crawler mcp` speaks JSON-RPC 2.0 / MCP `2024-11-05` on stdio: `initialize`, `ping`, `tools/list`,
`tools/call`. Tools: `list_adapters`, `search`, `batch_search`, `fetch_page`, `show_config` (masked), `doctor`.
Tool failures come back as `isError` results, never stack traces. See [docs/mcp.md](docs/mcp.md) and
[`examples/mcp-stdio.json`](examples/mcp-stdio.json) for host config.

## Tests, CI, and quality

- **Offline-first**: 140 tests (unit, integration, and one doctest) run with no network and no browser (fixtures
  are embedded via `include_str!`). Live tests are opt-in via `ALL_CRAWLER_LIVE=1 cargo test --test live -- --ignored`.
- **CI** (GitHub Actions): `cargo fmt --check`, `clippy -D warnings`, `rustdoc -D warnings`, tests on stable and
  MSRV, release build + binary smoke test (`--version`, `adapters --json`, `doctor --json`, `demo --format json`,
  dry-run search, MCP ping). No deploy step.
- **Policy guards** as tests: no XHS signature assets, no stealth/CDP strings, live tests stay opt-in.

```sh
make test       # cargo test
make lint       # cargo fmt --check + clippy -D warnings + rustdoc -D warnings
make demo       # offline parser demo
make doctor     # environment readiness
```

## Documentation

| Doc | What it covers |
| --- | --- |
| [docs/scope-and-non-goals.md](docs/scope-and-non-goals.md) | What this repo does and will never do (read first) |
| [docs/cli.md](docs/cli.md) | Every command, flag, format, and exit code |
| [docs/configuration.md](docs/configuration.md) | Config precedence, every key with defaults/validation, dotenv rules, masking |
| [docs/adapters.md](docs/adapters.md) | Bing/Yahoo/X behavior, pagination, follow-links, X auth modes, plugin slot |
| [docs/architecture.md](docs/architecture.md) | Crate map, request flow, error model, WebDriver client, design decisions |
| [docs/mcp.md](docs/mcp.md) | Stdio MCP server: protocol, tools, errors, host setup |
| [docs/xhs-plugin.md](docs/xhs-plugin.md) | Optional Xiaohongshu plugin contract and refusal rules |
| [docs/security.md](docs/security.md) | Trust boundaries, credential handling, browser/plugin/network safety |
| [docs/troubleshooting.md](docs/troubleshooting.md) | Common failures and fixes (Chrome, config, X, MCP, demo) |
| [docs/development.md](docs/development.md) | Setup, tests, CI, packaging, release checklist |
| [docs/learning-guide.zh-CN.md](docs/learning-guide.zh-CN.md) | 中文学习指南：代码导览、设计要点与离线练习 |

## License

Apache-2.0 (see [LICENSE](LICENSE) and [NOTICE](NOTICE)). Cookie-session GraphQL parsing was adapted from
caolvchong-top/twitter_download (MIT) — see [licenses/](licenses/).
