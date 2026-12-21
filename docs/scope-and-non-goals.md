# Scope and non-goals

All_Crawler is deliberately small. It is a **learning-oriented, polite search toolkit** for three built-in
adapters and one honest extension point:

| Surface | Status | What it does |
| --- | --- | --- |
| `bing` | Built-in | Searches Bing's HTML results page with Chrome (W3C WebDriver) and parses organic results. |
| `yahoo` | Built-in | Searches Yahoo's HTML results page with Chrome (W3C WebDriver) and parses organic results. |
| `x` (`twitter`) | Built-in | Searches X with the official API v2 (your bearer token) or a cookie-session GraphQL call using **your own** exported cookies. |
| `xhs` (`xiaohongshu`) | Optional plugin **slot** only | Runs a user-written external executable over a JSON-lines protocol. No Xiaohongshu crawler, signature assets, or Spider_XHS source is bundled. |

Everything in this repository — code, tests, CI, docs, and roadmap — stays inside that boundary.

## In scope

- Bing and Yahoo HTML search behavior: pagination, regions/language, date bounds (Bing), result parsing,
  no-results and human-check detection, optional follow-links that fetch each result page for its `<title>` and
  readable text.
- X API v2 recent search: `start_time` / `end_time` (`since` / `until`), `next_token` pagination, rate-limit and
  auth error reporting. Cookie mode for X uses only cookies/tokens you export from your own logged-in session.
- Focused workflow features: `batch` (multi-query, one shared browser session, `--limit-total`), `fetch` (single
  page → title + text), JSONL output, and `init`.
- Configuration: YAML validation, `${VAR}` / `${VAR:-default}` expansion, `.env` loading, secret masking.
- Interfaces: the `all-crawler` CLI, the stdio MCP server, and the Rust library API (`Toolkit`, adapters,
  models).
- Offline testing and demos: bundled HTTP/HTML/JSON fixtures, injected `PageFetcher`/`HttpClient` fakes.
- Documentation that matches shipped code, including failure modes and legal/ethical limits.

## Non-goals

These are **not** missing features waiting for a PR. They are out of scope and will not be accepted:

| Not in this repo | Why | What exists instead |
| --- | --- | --- |
| Google, Yandex, YouTube, or TikTok adapters | Not implemented; licensing, ToS, and maintenance burden are outside this learning project's scope. | Only `bing`, `yahoo`, `x` are registered. Unknown names exit with a clear error. |
| "Universal crawler" or "all-platform" claims | Overpromises and invites scraping abuse. | Honest adapter table in [README](../README.md) and `all-crawler adapters`. |
| CAPTCHA solving, anti-bot/WAF bypass, stealth flags, WebDriver hiding, fingerprint spoofing, proxy rotation to evade limits | The project does not help evade a site's access controls. | Normal Chrome user agent and `request_delay_seconds`; obvious human-check pages stop the run with a clear fetch error. `tests/policy.rs` guards against stealth flags. |
| Bundled Xiaohongshu crawler, Spider_XHS source, `xhs_xray.js` / signature scripts, creator upload tooling | Upstream trees have no license; signature cracking and automated publishing are out of scope. | An optional plugin slot that runs an executable **you** own and refuses trees that look like Spider_XHS. See [xhs-plugin.md](xhs-plugin.md). |
| A website, web UI, GitHub Pages, hosted service, or deploy workflow | This is a local CLI/library, not a web product. | Docs live in Markdown under `docs/`; assets are limited to the README/social preview images. |
| Accounts, databases, billing, queues, proxy pools, dashboards, or other unrelated infrastructure | Unrelated to a learning-oriented search toolkit. | Nothing. Keep PRs focused on this repository's purpose. |
| Python implementation (Selenium, webdriver-manager, plugin imports) | The Rust rewrite replaced it; maintaining two stacks doubles the surface. | One Cargo crate; the XHS plugin protocol is language-agnostic. |
| Legal advice or permission to scrape any target site | Whether a query is allowed depends on you, the site, and the jurisdiction. | [Security](security.md) and the README state that you must follow each site's terms and only collect data you have a right to access. |

## How the boundary is enforced

- **Registry** — `src/registry.rs` registers exactly `bing`, `yahoo`, `x`, `xhs` (plus the aliases `twitter` and
  `xiaohongshu`). Anything else raises an adapter error.
- **Plugin refusal** — `src/adapters/xhs.rs` refuses a `plugin_path` that looks like Spider_XHS
  (`static/xhs_xray.js`, `apis/xhs_pc_apis.py`, `xhs_utils/xhs_util.py`) and does not ship a crawler.
- **Browser flags** — `src/browser.rs` documents `DISALLOWED_STEALTH_FLAGS` and never sets them;
  `--no-sandbox` is opt-in via `browser.no_sandbox` (default `false`).
- **Policy test** — `tests/policy.rs` fails if stealth flags appear in Chrome arguments, if
  `Object.defineProperty(navigator, 'webdriver'` or `execute_cdp_cmd` appears in crate code, or if Xiaohongshu
  signature filenames appear anywhere in the repository.
- **Offline CI** — the workflow has no network tests; live tests are `#[ignore]`d unless `ALL_CRAWLER_LIVE=1`.
- **Docs** — this page, [README](../README.md), [CHANGELOG](../CHANGELOG.md), and [CONTRIBUTING](../CONTRIBUTING.md)
  repeat the boundary where contributors and users will see it.

## Proposing a change

If an idea fits **in scope**, open an issue or PR following [CONTRIBUTING.md](../CONTRIBUTING.md). If it requires
any row in the non-goals table, it will be declined — please don't spend time implementing it. If you need a
different platform or a larger crawling system, build it as a separate project with its own license and ethics
review; this repository will not absorb it.
