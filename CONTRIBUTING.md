# Contributing to All_Crawler

Thanks for helping make a small, honest, learning-oriented crawler toolkit better. Contributions are welcome —
bug fixes, tests, docs, and adapter improvements — as long as they respect the project's scope and ethics.

## Read this first: scope and non-goals

All_Crawler is intentionally narrow. Before opening an issue or PR, read
[docs/scope-and-non-goals.md](docs/scope-and-non-goals.md). In short, we do **not** accept:

- Google, Yandex, YouTube, or TikTok adapters, or "universal crawler" features.
- CAPTCHA solving, anti-bot or WAF bypass, stealth/WebDriver hiding, fingerprint spoofing, or proxy rotation to
  evade rate limits.
- Bundled Xiaohongshu crawling, Spider_XHS source, signature JS (`xhs_xray.js`, …), or auto-upload scripts.
- A website, web UI, GitHub Pages, hosted service, or deploy workflow.
- Unrelated features (accounts, billing, databases, etc.). Keep proposals tied to this repository's purpose.

If a change would require one of those, please don't send the PR. Open an issue to discuss scope first.

## Setup

Requirements: Python 3.10+ and [uv](https://docs.astral.sh/uv/). Chrome/Chromium is only needed for live Bing and
Yahoo searches; tests and demos never need a browser or network.

```sh
git clone https://github.com/kabishou11/All_Crawler.git
cd All_Crawler
uv sync --extra dev --extra browser
uv run all-crawler demo          # offline, no network, no Chrome
uv run pytest                    # offline test suite
```

`make help` lists the common commands.

## Everyday commands

| Command | Purpose |
| --- | --- |
| `make install` / `uv sync --extra dev --extra browser` | Install the package with dev + browser extras |
| `make lint` / `uv run ruff check .` | Ruff lint/import/bugbear checks |
| `make test` / `uv run pytest` | Offline suite (live tests skipped unless `ALL_CRAWLER_LIVE=1`) |
| `make cov` | Coverage gate: branch coverage with `--cov-fail-under=90` |
| `make build` / `uv build` | Build wheel + sdist into `dist/` |
| `make demo` | Offline parser demo from bundled fixtures |
| `make doctor` | Environment readiness report (no secrets) |
| `make clean` | Remove build/test caches |

Live website tests are marked `live` and skipped unless `ALL_CRAWLER_LIVE=1` is set. CI never runs them. Don't
fake live results or make the offline suite depend on the network.

## Where to change what

| If you want to… | Look at |
| --- | --- |
| Change CLI commands/flags/output | `all_crawler/cli.py`, `all_crawler/output.py`, `tests/test_cli*.py` |
| Add or change a Bing/Yahoo parsing rule | `all_crawler/adapters/{bing,yahoo}.py`, fixtures in `tests/fixtures/`, parser tests |
| Change shared pagination/dedupe/follow-links behaviour | `all_crawler/adapters/base.py`, `all_crawler/browser.py` |
| Change X API/cookie behaviour | `all_crawler/adapters/x_twitter.py`, `tests/test_x_adapter.py`, `tests/test_x_more.py` |
| Change config keys/validation/dotenv | `all_crawler/config.py`, `config.example.yaml`, `.env.example`, `tests/test_config*.py` |
| Change MCP protocol/tools | `all_crawler/mcp_server.py`, `tests/test_mcp*.py`, `docs/mcp.md` |
| Change doctor/demo | `all_crawler/{doctor,demo}.py`, bundled fixtures in `all_crawler/data/` |
| Change docs or README | `README.md`, `README.zh-CN.md`, `docs/`, `CHANGELOG.md` |
| Change CI/packaging | `pyproject.toml`, `.github/workflows/tests.yml`, `Makefile`, `uv.lock` |

When you copy or refresh fixtures into `all_crawler/data/`, keep them in sync with `tests/fixtures/` (demo data
has no secrets, only small synthetic samples).

## Invariants we will not trade away

1. **No stealth.** Never add `--disable-blink-features=AutomationControlled`, `excludeSwitches`,
   `useAutomationExtension`, `execute_cdp_cmd`, or scripts that hide `navigator.webdriver`. `tests/test_policy.py`
   guards this.
2. **No bypass.** On an obvious human-check/CAPTCHA page, raise a clear `FetchError` and stop. Never solve,
   outsource, or evade it.
3. **No bundled Xiaohongshu assets.** The plugin slot may load a user wrapper; it must keep refusing
   Spider_XHS-looking trees.
4. **Dry-run is truly offline.** `--dry-run` (CLI, adapters, MCP) must never open a socket or launch Chrome.
5. **Secrets never print or commit.** `config`, `doctor`, logs, MCP responses, and error messages mask or omit
   tokens/cookies. Tests must use fake values only.
6. **HTTP(S) only for fetches.** Reject `file:`, `javascript:`, and other schemes before opening a URL.
7. **Public names stay stable.** Keep exported helpers/classes (`BingAdapter`, `YahooAdapter`,
   `parse_bing_html`, `parse_yahoo_html`, `BING_READY_SELECTORS`, `unwrap_bing_href`, `is_bing_no_results`, …)
   unless the change is explicitly a breaking one documented in `CHANGELOG.md`.
8. **Offline tests stay offline.** Use `StaticFetcher`, `MappingFetcher`, and `httpx.MockTransport`; never make
   CI depend on a live site or a browser.

## Tests

- Add tests for every behaviour change. Parsers are pure functions — prefer small HTML/JSON fixtures over mocks.
- Network code is tested through `httpx.MockTransport` (X adapter) and injected fetchers (Bing/Yahoo).
- CLI behaviour is tested via `all_crawler.cli.run([...])` with `capsys`; MCP via `McpServer.handle` and
  `run_stdio` with `BytesIO`.
- Keep coverage at or above 90% (`make cov`). Exclude generated/static fixture data with `# pragma: no cover`
  only when genuinely unreachable.
- Run the full gate before opening a PR:

  ```sh
  uv run ruff check .
  uv run pytest --cov=all_crawler --cov-report=term-missing --cov-fail-under=90
  uv build
  ```

## Pull requests

- Keep PRs focused; one behaviour change per PR is ideal.
- Update docs when user-visible behaviour, configuration, CLI flags, or MCP tools change (`README*.md`, `docs/`,
  `CHANGELOG.md` under `[Unreleased]`).
- Follow the PR template checklist and describe how you verified the change.
- Don't bump the version or create tags/releases in a feature PR — maintainers handle releases.
- Never commit real tokens, cookies, or private data. Use `.env.example` / `config.example.yaml` placeholders.
- By contributing you agree your work is licensed under the Apache License 2.0 (see [LICENSE](LICENSE)).

## Code style

- Python 3.10+ syntax (`from __future__ import annotations` where useful), type hints where they clarify.
- Line length 120; Ruff rules `E`, `F`, `I`, `UP`, `B` (configured in `pyproject.toml`).
- Comments explain *why* (a safety boundary, a site quirk, a non-obvious fallback), not *what*.
- Keep dependencies minimal; justify new runtime dependencies in the PR.
- Prefer standard library and existing dependencies (`httpx`, `beautifulsoup4`, `lxml`, `PyYAML`, `selenium`).

## Security

Do not open public issues for vulnerabilities. Follow [SECURITY.md](SECURITY.md).
