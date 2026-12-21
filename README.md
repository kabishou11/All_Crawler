<p align="center">
  <img src="assets/social-preview.svg" alt="All_Crawler — Bing · Yahoo · X" width="820">
</p>

<h1 align="center">All_Crawler</h1>

<p align="center"><strong>Three search adapters. One honest plugin slot. Zero dark arts.</strong></p>

<p align="center">
  <a href="https://github.com/kabishou11/All_Crawler/actions/workflows/tests.yml"><img src="https://github.com/kabishou11/All_Crawler/actions/workflows/tests.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache--2.0-blue.svg" alt="License: Apache-2.0"></a>
  <a href="pyproject.toml"><img src="https://img.shields.io/badge/python-3.10%2B-2b5a86.svg" alt="Python 3.10+"></a>
  <a href="docs/development.md"><img src="https://img.shields.io/badge/coverage-%E2%89%A590%25-brightgreen.svg" alt="Coverage gate >= 90%"></a>
  <a href="docs/mcp.md"><img src="https://img.shields.io/badge/MCP-stdio-d5472a.svg" alt="MCP stdio"></a>
</p>

**English** · [简体中文](README.zh-CN.md)

All_Crawler is a small, installable Python toolkit for **Bing** and **Yahoo** HTML search (via Selenium) and
**authenticated X (Twitter)** search, with a CLI, a typed Python API, a stdio **MCP server** for agents, and one
optional **Xiaohongshu plugin slot**.

> **Scope, up front.** This repository does **not** search Google, Yandex, YouTube, or TikTok. It does **not**
> solve CAPTCHAs, bypass anti-bot systems, hide WebDriver, or spoof fingerprints. It does **not** bundle a
> Xiaohongshu crawler, Spider_XHS source, or signature JS. It has no website, web UI, or deploy workflow.
> Read [Scope and non-goals](docs/scope-and-non-goals.md) before contributing.

---

## 60-second tour (offline)

Requires Python 3.10+. No API key, no Chrome, and no network needed for these:

```sh
git clone https://github.com/kabishou11/All_Crawler.git
cd All_Crawler
uv sync --extra dev --extra browser        # or: pip install -e ".[dev,browser]"

uv run all-crawler demo                    # parse bundled fixtures (Bing + Yahoo + X)
uv run all-crawler demo --platform x --format json
uv run all-crawler doctor                  # Chrome / chromedriver / credential readiness
uv run all-crawler search bing "apache license" --dry-run --limit 2
uv run all-crawler adapters --json
```

`demo` parses `all_crawler/data/` and never touches the network:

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
| `bing` | Chrome via Selenium, parses Bing organic results | None | Up to `max_pages` (default 3) pages per region, 10 results/page; stops on a no-results marker; unwraps `bing.com/ck/a`; stops on human-check pages |
| `yahoo` | Chrome via Selenium, parses Yahoo main results | None | Up to `max_pages` (default 3) pages; filters sitelinks; cleans split titles and breadcrumbs |
| `x` / `twitter` | Official X API v2 **or** cookie-session GraphQL | Your bearer token **or** cookies exported from **your own** browser session | API mode maps `since`/`until` to `start_time`/`end_time` and follows `next_token`; 429 reports reset time; cookie mode is one page |
| `xhs` | **Optional plugin slot** — loads a wrapper module you supply | Your own cookies (plugin-defined) | No crawler, no signature assets bundled; refuses Spider_XHS-looking trees |

Shared HTML behavior lives in `PaginatedSearchAdapter`: deterministic planned URLs, ready-CSS wait, no-results
early stop, URL dedupe, limit trimming, and optional **follow-links** that fetch each result page and attach its
real `<title>` as `metadata.page_title` plus a text snippet.

## Install

```sh
# with uv (recommended)
uv sync --extra dev --extra browser

# or with pip in a virtualenv
python -m venv .venv && source .venv/bin/activate
pip install -e ".[dev,browser]"
```

| Extra | Adds | Needed for |
| --- | --- | --- |
| `browser` | `webdriver-manager` | Letting ChromeDriver be fetched automatically when it is not on `PATH` |
| `dev` | `pytest`, `pytest-cov`, `ruff` | Tests, coverage gate, lint |
| `assets` | `pillow` | Re-rendering PNG assets from SVG (`scripts/render_assets.py`) |

The core install already includes `selenium`, `httpx`, `beautifulsoup4`, `lxml`, and `PyYAML`. Live Bing/Yahoo
search needs Chrome/Chromium installed separately; `all-crawler doctor` checks what it can find.

```sh
cp config.example.yaml config.yaml   # gitignored
cp .env.example .env                 # gitignored
all-crawler search bing "apache license" --dry-run --limit 5
```

Legacy `bing_crawler.py` and `yahoo_crawler.py` remain as deprecated wrappers around `all-crawler search`.

## CLI at a glance

```sh
all-crawler adapters [--json]
all-crawler search bing "open source" --limit 10 --region US
all-crawler search yahoo "open source" --limit 10 --language en --out output/yahoo.csv
all-crawler search x "from:python" --limit 20 --since 2026-01-01 --until 20260131
all-crawler search bing "apache license" --follow-links --format json --out output/bing.json
all-crawler config [--json]          # flat key/value table by default; secrets masked
all-crawler doctor [--json]          # environment readiness; no secrets
all-crawler demo [--platform bing|yahoo|x|all] [--limit N] [--format table|json|csv]
all-crawler mcp                      # stdio MCP server
```

- `--config PATH` works **before or after** the subcommand.
- Exit codes: `0` success/help, `1` runtime failure (network, auth, Chrome, plugin), `2` usage/config error.
- `search --format` supports `table`, `json`, `csv`; `--out PATH` writes JSON or CSV (`.csv` or `--format csv`;
  CSV is UTF-8 with BOM) and prints the path.
- `search` options: `--limit` (1–1000), `--region`, `--language`, `--since`, `--until`, `--dry-run`,
  `--follow-links`, `--format`, `--out`.

Full reference: [docs/cli.md](docs/cli.md).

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

Every key is validated with a `ConfigError` naming the offending field; `all-crawler config` shows the resolved
values with all tokens/cookies masked (`ab***yz`). The `.env` parser supports `export KEY=VALUE`, quotes, inline
comments, and a UTF-8 BOM. Environment variables populate credentials only where the YAML has `${...}`
placeholders — copy `config.example.yaml` to `config.yaml` or pass it explicitly.

Reference for all keys, ranges, and masking rules: [docs/configuration.md](docs/configuration.md).

## X (Twitter): two documented modes

**API mode (recommended)** — create an app in the X developer portal, copy **your** bearer token into
`ALL_CRAWLER_X_BEARER_TOKEN`, keep `x.mode: api`. `since` / `until` accept `YYYYMMDD`, `YYYY-MM-DD`, or ISO-8601 and
map to `start_time` / `end_time`. API pagination follows `next_token` up to `limit`. HTTP 401/403 raise `AuthError`;
HTTP 429 raises `FetchError` including the UTC time from `x-rate-limit-reset`.

**Cookie mode (your own account only)** — copy `auth_token` and `ct0` cookies from your logged-in browser session
into `ALL_CRAWLER_X_COOKIE`, copy the `Authorization` bearer from that same session's DevTools into
`ALL_CRAWLER_X_WEB_BEARER`, set `x.mode: cookie`. If GraphQL fails, copy a fresh `x.search_query_id` from your
DevTools. Never use anyone else's cookies. Cookie-response parsing was adapted from
[caolvchong-top/twitter_download](https://github.com/caolvchong-top/twitter_download) (MIT) — see [NOTICE](NOTICE).

- **`fetch()`**: Bing/Yahoo implement it via `fetch_page()`. `Toolkit.fetch(platform, url)` returns `PageContent`
  for those adapters and raises `AdapterError` when an adapter (such as `x`) does not implement it; for `xhs` it
  delegates to the plugin's optional `fetch(url)` and raises `AdapterError` if that returns `None`.

Details: [docs/adapters.md](docs/adapters.md#x-x--twitter).

## Xiaohongshu: plugin slot only

No Xiaohongshu crawler is bundled. Point `xhs.plugin_module` (and optionally `xhs.plugin_path`) at a wrapper you
own that exposes `create_adapter(config)` returning an object with `search(query)` (and optionally `fetch(url)`).
The example stub is [examples/xhs_local_plugin.py](examples/xhs_local_plugin.py). The loader refuses paths that
look like Spider_XHS. See [docs/xhs-plugin.md](docs/xhs-plugin.md).

```sh
all-crawler search xhs "topic" --dry-run   # explains what's missing when unconfigured
```

## Python API

```python
from all_crawler import Toolkit

toolkit = Toolkit.from_path(None)          # or "config.yaml"
preview = toolkit.search("bing", "apache license", limit=5, dry_run=True)
print(preview[0].url, preview[0].metadata["dry_run"])
```

`Toolkit.search(platform, text, *, limit=10, region=None, language=None, since=None, until=None, dry_run=False,
follow_links=False)` returns `list[SearchResult]`; `Toolkit.fetch(platform, url)` returns a `PageContent(url, title,
text)` for adapters that implement `fetch()` (Bing/Yahoo) and raises `AdapterError` otherwise (for example `x`).
Unknown platforms raise `AdapterError`; bad query input raises `QueryError`; every error derives from
`AllCrawlerError`.

## Agent interface (MCP)

`all-crawler mcp` starts a stdio JSON-RPC 2.0 server speaking MCP protocol `2024-11-05`. It exposes four tools:

| Tool | Purpose |
| --- | --- |
| `list_adapters` | Built-in and optional adapter metadata |
| `search` | Search one platform with `limit`, `region`, `language`, `since`, `until`, `dry_run`, `follow_links` |
| `show_config` | Resolved config with secrets masked |
| `doctor` | Read-only environment readiness report (no secrets) |

Notifications (messages without an `id`) never receive a reply. Protocol errors use `-32700`/`-32600`/`-32601`/`-32602`;
tool failures return `isError: true` content. Host snippets for Claude Desktop, Cursor, and Codex are in
[docs/mcp.md](docs/mcp.md); a skeleton is in [examples/mcp-stdio.json](examples/mcp-stdio.json).

## Quality and development

```sh
make lint        # ruff check .
make test        # offline pytest (200+ tests)
make cov         # coverage gate: --cov-fail-under=90 (currently ~96%)
make build       # uv build -> wheel + sdist
make demo        # offline demo
make doctor      # environment doctor
```

- Tests are **offline only**: fixtures, `StaticFetcher`/`MappingFetcher`, and `httpx.MockTransport`; live website
  tests are skipped unless `ALL_CRAWLER_LIVE=1`.
- `tests/test_policy.py` guards against stealth flags and Xiaohongshu signature assets.
- CI runs Ruff, `uv lock --check`, the suite with coverage ≥ 90% on Python 3.10–3.13, `uv build`, and a fresh-venv
  wheel install smoke test (CLI, doctor, demo, dry-run, MCP ping). There is no deploy job.
- Packaging uses `hatchling` with the version read from `all_crawler/__init__.py` (currently **0.2.0**).

See [CONTRIBUTING.md](CONTRIBUTING.md), [docs/development.md](docs/development.md), and the Chinese
[学习指南](docs/learning-guide.zh-CN.md).

## Documentation map

| Start here | Then |
| --- | --- |
| [Scope and non-goals](docs/scope-and-non-goals.md) | What this repo will and will not do |
| [CLI](docs/cli.md) | Commands, flags, output formats, exit codes, legacy wrappers |
| [Configuration](docs/configuration.md) | All keys, precedence, `.env` rules, masking |
| [Adapters](docs/adapters.md) | Bing/Yahoo/X behavior, follow-links, plugin contract |
| [Architecture](docs/architecture.md) | Modules, request flow, error model, design decisions |
| [MCP](docs/mcp.md) | Protocol, tools, errors, host setup, examples |
| [Security](docs/security.md) | Trust boundaries, credentials, browser/plugin safety |
| [Troubleshooting](docs/troubleshooting.md) | Common failures and fixes |
| [Development](docs/development.md) | Setup, tests, CI, packaging, release checklist |
| [学习指南（中文）](docs/learning-guide.zh-CN.md) | 代码导览、设计要点与离线练习 |
| [Changelog](CHANGELOG.md) | Unreleased work and backfilled 0.2.0 / 0.1.0 history |
| [Contributing](CONTRIBUTING.md) · [Security policy](SECURITY.md) | How to help and how to report vulnerabilities |

## Use and terms

Use All_Crawler only on systems you are allowed to query, with **your** accounts and tokens, and in line with each
site's terms of service. It is meant for learning and for data you have a right to access — you are responsible for
how you run it. The project will not add Google/Yandex/YouTube/TikTok adapters, CAPTCHA/anti-bot bypass, stealth
mode, bundled Xiaohongshu assets, or anything unrelated to this toolkit. See
[docs/scope-and-non-goals.md](docs/scope-and-non-goals.md).

## License

Apache License 2.0 — [LICENSE](LICENSE). Third-party notices: [NOTICE](NOTICE).
