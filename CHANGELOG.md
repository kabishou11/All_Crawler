# Changelog

All notable changes to All_Crawler are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to
[Semantic Versioning](https://semver.org/spec/v2.0.0.html). Versions below match `all_crawler.__version__` and
`python -m all_crawler --version`.

> **Scope reminder:** All_Crawler ships **Bing**, **Yahoo**, and authenticated **X** adapters, plus an optional
> **Xiaohongshu plugin slot**. It does not bundle Google, Yandex, YouTube, or TikTok adapters, does not bypass
> CAPTCHAs or anti-bot systems, and does not include Xiaohongshu signature assets or Spider_XHS source.
> See [docs/scope-and-non-goals.md](docs/scope-and-non-goals.md).

## [Unreleased]

Documentation, packaging, tests, and feature hardening on top of 0.2.0. No version bump, no new sites, no new
platform claims.

### Added

- **Offline demo** — `all-crawler demo [--platform bing|yahoo|x|all] [--limit N] [--format table|json|csv]` parses
  bundled fixtures in `all_crawler/data/` with no network calls and no Chrome.
- **Environment doctor** — `all-crawler doctor [--json]` reports Python version, config source, Selenium,
  Chrome/chromedriver paths, `webdriver-manager`, and per-adapter readiness. It only prints booleans, paths, and
  masked-free readiness details — never credential values.
- **Machine-readable CLI output** — `all-crawler adapters --json`; `all-crawler config` now prints a flat
  `key value` table by default and supports `--json` (secrets stay masked in both).
- **Search output controls** — `--out PATH` on `search` writes JSON or CSV (`--format csv` or a `.csv` suffix;
  CSV is UTF-8 with BOM for spreadsheet compatibility); `--format json|csv` prints to stdout.
- **Follow-links** — `search --follow-links` (or `bing.follow_links` / `yahoo.follow_links` in config) fetches each
  result page and attaches the real HTML `<title>` as `metadata["page_title"]` plus the first 500 characters of
  page text as the snippet. A dead link is skipped without aborting the search.
- **X API improvements** — `since` / `until` map to `start_time` / `end_time` (accepts `YYYYMMDD`,
  `YYYY-MM-DD`, or ISO-8601; invalid values raise `QueryError`); API mode follows `meta.next_token` up to
  `limit`; HTTP 401/403 raise `AuthError`; HTTP 429 raises `FetchError` with the `x-rate-limit-reset` timestamp
  in UTC; non-JSON or non-object responses raise `FetchError`.
- **Shared HTML pagination engine** — `PaginatedSearchAdapter` centralises planned URLs, ready-CSS waits,
  no-results early stop, deduplication, limit trimming, and optional follow-links so Bing and Yahoo behave
  identically and are tested once. Sharing helpers `is_http_url`, `ensure_http_url`, `dedupe_and_limit`,
  `fetch_page`, `attach_page_text` live in `all_crawler/adapters/base.py`.
- **Config validation** — malformed YAML, wrong section types, out-of-range numbers, non-boolean flags, unknown
  `x.mode`, and empty `bing.regions` raise `ConfigError` with the offending key. `null`/empty values fall back to
  documented defaults; numeric booleans and non-finite values are rejected.
- **Dotenv parser** — supports `export KEY=VALUE`, single/double quotes (including escapes), inline comments on
  unquoted values, a UTF-8 BOM, and ignores malformed lines; existing process environment variables always win.
- **`browser.no_sandbox`** — explicit opt-in (default `false`) for `--no-sandbox` + `--disable-dev-shm-usage` in
  disposable containers. There is still no stealth flag, WebDriver hiding, or fingerprint spoofing.
- **MCP server** — new read-only `doctor` tool; `search` tool now accepts `region`, `language`, `since`,
  `until`, and `follow_links`; notifications (any message without an `id`) never receive a reply; protocol errors
  use `-32700` (parse), `-32600` (invalid request), `-32601` (method not found), and `-32602` (invalid params);
  tool failures return `isError: true` content. `run_stdio()` accepts injected `server`, `stdin`, and `stdout`
  so the full loop is testable without subprocesses.
- **Developer tooling** — `Makefile` targets (`install`, `lint`, `test`, `cov`, `build`, `demo`, `doctor`,
  `clean`), `.editorconfig`, `all_crawler/py.typed`, `assets` extra for `scripts/render_assets.py`, and a `uv.lock`
  lockfile.
- **Documentation** — new `docs/architecture.md`, `docs/cli.md`, `docs/configuration.md`, `docs/adapters.md`,
  `docs/security.md`, `docs/development.md`, `docs/troubleshooting.md`, `docs/scope-and-non-goals.md`,
  `docs/learning-guide.zh-CN.md`; rewritten `docs/mcp.md`, `docs/xhs-plugin.md`, `README.md`,
  `CONTRIBUTING.md`, `SECURITY.md`, `.env.example`, and `config.example.yaml`; new `README.zh-CN.md`.
- **Project health files** — `.github/dependabot.yml`, `.github/pull_request_template.md`,
  `.github/ISSUE_TEMPLATE/bug_report.yml`, `.github/ISSUE_TEMPLATE/feature_request.yml`.

### Changed

- **Packaging** — switched to the `hatchling` backend with a single-source dynamic version read from
  `all_crawler/__init__.py`; PEP 639 license expression (`Apache-2.0`) and explicit license files. The wheel ships
  the `all_crawler` package (including bundled fixtures and `py.typed`); the sdist additionally contains docs,
  examples, tests, scripts, and project files. Version remains **0.2.0**.
- **CLI** — `--config` is accepted before or after any subcommand; `--version` prints `0.2.0`; exit codes are
  unified: `0` success/help, `1` runtime failure (network, auth, adapter, plugin), `2` usage or configuration
  error; `search` runtime errors return `1`, bad arguments/queries/config return `2`. Added `--language` and
  `--out` to `search`.
- **`load_config()`** — no longer silently loads `config.example.yaml` from the working directory. With no
  `--config`, no `ALL_CRAWLER_CONFIG`, and no `./config.yaml`, built-in defaults apply; `config.example.yaml` is a
  template only. Passing it explicitly still works.
- **Models** — `SearchQuery` validates its inputs at construction time: non-empty text, integer `limit` between
  `1` and `1000` (rejects booleans/floats), raising the new `QueryError` (subclass of `AllCrawlerError`).
- **Adapters** — Bing and Yahoo are thin `PaginatedSearchAdapter` subclasses; exported names (`BingAdapter`,
  `YahooAdapter`, `BING_READY_SELECTORS`, `is_bing_no_results`, `parse_bing_html`, `unwrap_bing_href`,
  `parse_yahoo_html`, `yahoo_search_url`, `bing_search_url`) remain available. `fetch()` now validates `http(s)`
  URLs and extracts `<title>` plus cleaned body text.
- **Config view** — `config` and MCP `show_config` expose every field (including `browser.no_sandbox` and
  `follow_links`) with all tokens and cookies masked (`ab***yz` for long values, `***` for short ones).
- **CI** — `.github/workflows/tests.yml` now runs `uv lock --check`, Ruff, the offline test suite with a
  `--cov-fail-under=90` gate on Python 3.10–3.13, `uv build`, and a fresh-venv wheel install smoke test that
  exercises `--version`, `adapters --json`, `doctor --json`, `demo`, `search --dry-run`, and an MCP `ping`.
- **Tests** — offline-only suite expanded to 200+ tests (coverage gate ≥ 90%, measured ~96%); live site tests
  remain skipped unless `ALL_CRAWLER_LIVE=1`; `tests/test_policy.py` keeps guarding against stealth flags and
  Xiaohongshu signature assets.
- **Ruff** — repository configuration in `pyproject.toml`: line length 120, target Python 3.10, rules
  `E/F/I/UP/B`, excluding bundled `all_crawler/data`.

### Fixed

- `base.fetch`/toolkit `fetch` now return populated `PageContent` (title + readable text) instead of failing to
  extract metadata, and reject `file:`, `javascript:`, and other non-HTTP(S) URLs.
- Selenium startup failures are wrapped in `FetchError` with a pointer to `all-crawler doctor`; driver shutdown
  always clears the reference even if `quit()` raises; non-HTTP(S) URLs are rejected before navigation.
- Chrome 130+ container/sandbox failures: `--no-sandbox` is no longer passed unconditionally (previously it was
  always on); enable it only via `browser.no_sandbox: true`.
- `follow_links` now honours both the per-query flag and the per-adapter config flag (previously config was dead).
- MCP notifications no longer generate JSON-RPC error replies; invalid params are separated from unknown methods;
  Content-Length headers are parsed case-insensitively with robust blank-line handling.
- Config defaults no longer leak unintended values: empty/null strings, empty `bing.regions`, empty `user_agent`,
  and empty `output_dir` resolve to documented defaults; environment placeholders expand inside lists too.
- CLI `mcp` now reports config errors on stderr with exit code `2` instead of a traceback.

### Removed

- Silent `config.example.yaml` fallback in `load_config()`.
- Unconditional `--no-sandbox` Chrome flag (now opt-in only).
- Unused `ImageFilter` import in `scripts/render_assets.py`; legacy `assert False` test patterns replaced with
  `pytest.raises`.

### Out of scope (not added, not planned)

- Google, Yandex, YouTube, or TikTok adapters, and any "universal crawler" claims.
- CAPTCHA solving, anti-bot bypass, WAF evasion, stealth/WebDriver hiding, or browser fingerprint spoofing.
- Bundled Xiaohongshu crawling, Spider_XHS source, signature JS, or auto-upload tooling.
- A website, web UI, GitHub Pages, hosted service, or deployment workflow.
- Changes unrelated to this repository's documented purpose (learning-oriented, polite search toolkit).

## [0.2.0] — 2026-12-01

Second release. Replaced the two standalone Selenium scripts with an installable, modular Python package with a
CLI, stdio MCP server, config validation, and an offline test suite.

### Added

- Package layout under `all_crawler/` with typed `SearchQuery` / `SearchResult` / `PageContent` models, shared
  exception hierarchy (`AllCrawlerError`, `ConfigError`, `AuthError`, `FetchError`, `AdapterError`,
  `PluginNotConfigured`), adapter protocol and registry with aliases (`twitter` → `x`, `xiaohongshu` → `xhs`).
- **Bing** and **Yahoo** HTML search adapters driven by Selenium/Chrome with injectable page fetchers, polite
  request delays, configurable pages/regions/language, and no stealth flags.
- **X (Twitter)** adapter with two documented modes: official API v2 recent search using a user-supplied bearer
  token, or cookie-session GraphQL using cookies and a web bearer exported from the user's own browser session
  (GraphQL parsing adapted from `caolvchong-top/twitter_download`, MIT; see `NOTICE`).
- **Xiaohongshu** as an optional plugin slot only: loads a user-supplied wrapper exposing
  `create_adapter(config)`; refuses trees that look like Spider_XHS. No bundled crawler, signature JS, or upload
  tooling.
- YAML configuration with `${VAR}` / `${VAR:-default}` expansion, a `.env` loader, secret masking, and
  `config.example.yaml` / `.env.example` templates.
- `all-crawler` CLI (`adapters`, `search`, `config`, `mcp`) and compatibility wrappers `bing_crawler.py` /
  `yahoo_crawler.py`.
- Stdio MCP server (protocol `2024-11-05`, Content-Length framing) exposing `list_adapters`, `search`, and
  `show_config`.
- Offline pytest suite with HTML/JSON fixtures, `ALL_CRAWLER_LIVE=1` gating for live website tests, a policy test
  guarding against stealth flags and Xiaohongshu signature assets, rewrite of `README.md`, SVG/PNG brand assets
  (`assets/`), `LICENSE`, `NOTICE`, and a GitHub Actions unit-test workflow.

### Fixed

- Bing empty-SERP handling waits for `#b_results` to contain `li.b_algo` or `li.b_no`; a `li.b_no` page is parsed
  as zero organic results instead of a human-check page; Recommended/Sponsored blocks are skipped; `bing.com/ck/a`
  redirect links are unwrapped from the `u=` parameter or fallback `cite` destination.
- Yahoo parser prefers main title links, skips sitelinks (`algo-ql`, sitelink containers), joins split title text
  nodes, and strips site names and URL breadcrumbs from titles.
- Ordinary no-results pages are no longer misclassified as CAPTCHA/human-check pages.

## [0.1.0] — 2025-03-25

Initial repository.

### Added

- Apache-2.0 `LICENSE` and README describing the original "multi-engine and self-media crawler" idea.
- Legacy standalone scripts `bing_crawler.py` and `yahoo_crawler.py` (Selenium-based, later replaced by the 0.2.0
  package entry points and kept as thin compatibility wrappers).

[Unreleased]: https://github.com/kabishou11/All_Crawler/commits/main
[0.2.0]: https://github.com/kabishou11/All_Crawler/compare/0b02565...6fa7df5
[0.1.0]: https://github.com/kabishou11/All_Crawler/tree/0b02565b624720f46a1852c058428723ce56e52d
