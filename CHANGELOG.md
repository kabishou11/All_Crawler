# Changelog

All notable changes to All_Crawler are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to
[Semantic Versioning](https://semver.org/spec/v2.0.0.html). Versions below match the crate version in
`Cargo.toml` and `all-crawler --version`.

> **Scope reminder:** All_Crawler ships **Bing**, **Yahoo**, and authenticated **X** adapters, plus an optional
> **Xiaohongshu plugin slot**. It does not bundle Google, Yandex, YouTube, or TikTok adapters, does not bypass
> CAPTCHAs or anti-bot systems, and does not include Xiaohongshu signature assets or Spider_XHS source.
> See [docs/scope-and-non-goals.md](docs/scope-and-non-goals.md).

## [Unreleased]

**The Python implementation is gone: All_Crawler is now a native Rust crate** (single `all-crawler` binary +
`all_crawler` library), keeping the same scope, CLI surface, config semantics, and safety boundaries. Version
remains **0.2.0** — a rewrite of the unreleased 0.2.0 hardening tranche, not a new feature release. No new
sites, no new platform claims.

### Added

- **Rust crate** — `Cargo.toml`/`Cargo.lock` with `clap`, `serde`/`serde_json`, `serde_yaml`, `reqwest`
  (blocking, rustls), `scraper`, `chrono`, `csv`, and friends. `cargo build` produces the CLI; `cargo install
  --path .` installs it. Demo fixtures are embedded with `include_str!`.
- **`batch` command** — run many queries against one platform in one call (positional `QUERY...` plus
  `--queries-file` with `#` comments), sharing **one** Chrome session for Bing/Yahoo, tagging every row with
  `metadata.query`, and capping combined output with `--limit-total`. Validation happens before any browser or
  network activity.
- **`fetch` command** — fetch a single HTTP(S) page through an adapter (`bing`, `yahoo`, configured `xhs`
  plugin) and get its title and visible text (`--format table|json`, `--out`).
- **JSONL output** — `--format jsonl` and `--out results.jsonl` (suffix-detected) join `table`, `json`, and
  `csv` for streaming-friendly consumption.
- **`init` command** — writes a commented starter `config.yaml` (embedded from `config.example.yaml`) with
  `--path`/`--force`; refuses to overwrite without `--force` (exit `2`).
- **MCP tools** — `batch_search` (shared session, `queries` array, `limit_total`) and `fetch_page` join
  `list_adapters`, `search`, `show_config`, and `doctor` (six tools total).
- **Hand-rolled W3C WebDriver client** (`src/browser.rs`) — spawns `chromedriver` on a free port, creates the
  session, navigates, waits for `body` + ready CSS selectors, reads source/title, rejects challenge pages, and
  tears everything down on drop. No Selenium, no webdriver-manager, no runtime downloads.
- **Injectable transports as traits** — `PageFetcher` (browser HTML) and `HttpClient` (X API/GraphQL) so the
  140-test offline suite (including a crate-level doctest) exercises real pagination, parsing, and error paths
  without a browser, driver, or network.
- **Asset renderer in Rust** — `examples/render_assets.rs` rasterizes the committed SVGs to PNG via `resvg`
  (`make assets`), replacing `scripts/render_assets.py` + Pillow.
- **Reference XHS plugin** — `examples/xhs_local_plugin.rs` implements the JSON-lines plugin protocol; the
  protocol itself is now language-agnostic (any executable reading one JSON line and writing one JSON line).
- **Rewritten docs** — README (en/zh-CN), `docs/{cli,configuration,adapters,architecture,mcp,xhs-plugin,security,
  troubleshooting,development,scope-and-non-goals,learning-guide.zh-CN}.md` for the Rust stack, plus refreshed
  brand assets (`assets/social-preview.svg` now shows the CLI/batch/MCP workflow; PNGs re-rendered).

### Changed

- **Library API** is now Rust: `all_crawler::{Toolkit, SearchQuery, SearchResult, PageContent, CrawlError,
  AppConfig, Adapter, PageFetcher, …}` with builder-style `SearchQuery` and `Toolkit::batch_search`.
- **XHS plugin slot** runs an **external executable** (`xhs.plugin_command`, YAML list or whitespace-split
  string) over a child-process JSON-lines protocol; cookies are passed via the `ALL_CRAWLER_XHS_COOKIE`
  environment variable. The old in-process `xhs.plugin_module` import is gone and its config key fails
  validation with a pointer at the replacement. Spider_XHS-looking `plugin_path`s are still refused.
- **CLI parity kept** — `--config` before/after subcommands, `--version` printing exactly `0.2.0`, exit codes
  `0/1/2` with the same error mapping (config/query → 2; auth/fetch/adapter/plugin → 1), masked `config` table,
  CSV with BOM, `(no results)` table marker, dry-run behavior per adapter.
- **CI** is Rust: `cargo fmt --check` + `clippy -D warnings` (lint job), tests on stable **and** MSRV 1.88
  (matrix), and a release-build job that smoke-tests `--version`, `adapters --json`, `doctor --json`,
  `demo --format json`, dry-run `search`, `batch`, `fetch` failure handling, `init`, and MCP `ping` +
  `tools/list` over stdio. No deploy job, no Pages.
- **Dependabot** now tracks the `cargo` ecosystem (and `github-actions`).
- **Makefile** targets are cargo-based (`install`, `lint`, `fmt`, `test`, `build`, `assets`, `demo`, `doctor`,
  `clean`).
- **Doctor** reports the Rust runtime (name/version/executable) and WebDriver readiness instead of
  Python/Selenium/webdriver-manager rows; it still never prints secret values.
- **Polish pass** — `--version` is a global clap flag accepted before or after any subcommand (still printing
  exactly `0.2.0`), optional query filters (`--region`/`--language`/`--since`/`--until`) are trimmed, and
  `--queries-file` strips a UTF-8 BOM. The crate-level example is a runnable doctest, and CI/`make lint` also
  build rustdoc with `-D warnings`.
- Earlier-unreleased Python hardening (shared pagination engine, follow-links, config validation, dotenv
  parser, masking, MCP notification/error semantics, policy tests, offline demo) carried over into the Rust
  implementation and is covered by the new suite.

### Fixed

- **Polishing pass** — `--version` now short-circuits even when required subcommand arguments are missing (e.g.
  `all-crawler search --version`), while unknown flags still exit `2`. An explicit `--format json|csv|jsonl` now
  wins over a conflicting `--out` suffix; suffix detection still applies without `--format`.
- **X adapter** — offset-less ISO date bounds are normalized to UTC RFC 3339 (`...Z`) instead of being passed
  through raw, and cookie-mode GraphQL results prefer `legacy.id_str` / `rest_id` over `conversation_id_str` so
  reply URLs point at the actual tweet.
- **MCP framing** — `Content-Length` headers are accepted in any order (case-insensitive), duplicate/missing
  headers are rejected, and payloads over 16 MiB are refused before allocation.
- **Doctor** — `xhs` readiness now reflects plugin resolution: missing executables, `enabled: true` without a
  command, and Spider_XHS-looking `plugin_path`s report `ready: false`.
- **Browser startup** — the WebDriver HTTP client is built before spawning `chromedriver`, so a client build
  failure cannot leak a driver process.

### Removed

- The entire Python stack: `all_crawler/` package (Selenium fetcher, httpx client, BeautifulSoup parsers,
  in-process plugin import), `pyproject.toml`, `uv.lock`, pytest suite, ruff config, legacy wrapper scripts
  `bing_crawler.py` / `yahoo_crawler.py`, `scripts/render_assets.py`, and `examples/xhs_local_plugin.py`.
- The `browser`/`dev`/`assets` Python extras and webdriver-manager auto-install path (Rust has no extras; the
  driver is whatever you installed on `PATH` or configured).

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
