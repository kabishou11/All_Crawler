# Development and release

## Requirements

- Python **3.10 or newer** (CI tests 3.10, 3.11, 3.12, 3.13).
- [uv](https://docs.astral.sh/uv/) for environment and dependency management.
- Chrome/Chromium only if you want to run live Bing/Yahoo searches. The test suite, `demo`, and `--dry-run` need
  no browser and no network.
- Optional: `pillow` (`assets` extra) to regenerate PNG assets from SVG via `scripts/render_assets.py`.

## Setup

```sh
git clone https://github.com/kabishou11/All_Crawler.git
cd All_Crawler
uv sync --extra dev --extra browser
uv run all-crawler demo
```

`uv.lock` is committed; `make install` runs `uv sync --extra dev --extra browser`.

## Commands

| Command | What it does |
| --- | --- |
| `make help` | List make targets |
| `make install` | `uv sync --extra dev --extra browser` |
| `make lint` / `uv run ruff check .` | Ruff (rules `E`, `F`, `I`, `UP`, `B`; line length 120; target py310) |
| `make test` / `uv run pytest` | Offline suite (live tests skipped unless `ALL_CRAWLER_LIVE=1`) |
| `make cov` | Coverage gate: branch coverage, `--cov-fail-under=90` |
| `make build` / `uv build` | Build wheel + sdist into `dist/` |
| `make demo` | `uv run all-crawler demo` (offline fixtures) |
| `make doctor` | `uv run all-crawler doctor` |
| `make clean` | Remove build/test caches and `.coverage`/`htmlcov` |

Useful direct commands:

```sh
uv run pytest -q                                   # fast suite
uv run pytest --cov=all_crawler --cov-report=term-missing --cov-fail-under=90
uv run ruff check . --output-format concise
uv lock --check
uv build
```

Current suite: 200+ offline tests, branch coverage around 96% (the gate is 90%).

## Test layout

| Area | Files |
| --- | --- |
| Models & validation | `tests/test_models.py` |
| Config/YAML/dotenv/masking | `tests/test_config.py`, `tests/test_config_more.py` |
| Text parsing, titles, challenge detection | `tests/test_text.py`, `tests/test_text_more.py` |
| Bing/Yahoo parsers and fixtures | `tests/test_bing_parser.py`, `tests/test_yahoo_parser.py`, `tests/test_adapters*.py`, `tests/fixtures/` |
| X API/cookie adapter | `tests/test_x_adapter.py`, `tests/test_x_more.py` (uses `httpx.MockTransport`) |
| Browser/Selenium | `tests/test_browser.py`, `tests/test_browser_more.py` (fake driver/wait) |
| XHS plugin slot | `tests/test_xhs_plugin.py`, `tests/test_xhs_more.py` |
| Registry/Toolkit | `tests/test_registry.py` |
| CLI | `tests/test_cli.py`, `tests/test_cli_more.py` |
| Compat wrappers | `tests/test_compat.py`, `tests/test_compat_more.py` |
| Doctor/demo | `tests/test_doctor_demo.py` |
| MCP server | `tests/test_mcp.py`, `tests/test_mcp_more.py` |
| Output | `tests/test_output.py`, `tests/test_text_more.py` |
| Policy guards | `tests/test_policy.py` |
| Live (opt-in) | `tests/test_live.py` — skipped unless `ALL_CRAWLER_LIVE=1` |

Testing conventions:

- **No network in CI/tests.** Use `StaticFetcher` / `MappingFetcher` (`tests/support.py`) for HTML fetchers and
  `httpx.MockTransport` for X HTTP calls. Never require real credentials.
- **Parsers are pure.** Add a minimal HTML/JSON fixture (strip personal data) and assert the exact URLs/titles.
- **Bundled demo data** in `all_crawler/data/` mirrors `tests/fixtures/{bing_results.html,yahoo_results.html,x_api_search.json,x_graphql_search.json}`;
  keep them in sync when refreshing fixtures.
- **CLI tests** call `all_crawler.cli.run([...])` and assert exit codes and `capsys` output.
- **MCP tests** call `McpServer.handle(...)` and `run_stdio(server=..., stdin=BytesIO(...), stdout=BytesIO(...))`.
- **Policy tests** (`tests/test_policy.py`) fail if stealth flags or Xiaohongshu signature assets appear, or if
  `tests/test_live.py` is missing.

## Continuous integration

`.github/workflows/tests.yml` runs on pushes to `main` and on pull requests:

1. **lint** — `uv sync --extra dev`, `uv lock --check`, `uv run ruff check .`.
2. **test** matrix (Python 3.10–3.13) — `uv sync --extra dev --extra browser`,
   `uv run pytest --cov=all_crawler --cov-report=term-missing --cov-fail-under=90`.
3. **build** — `uv build`, then a fresh virtual environment installs the wheel and smokes:
   `all-crawler --version`, `adapters --json`, `doctor --json`, `demo --format json`,
   `search bing "apache license" --dry-run --limit 1`, and an MCP `ping` over stdin/stdout.

There is no deploy job, no GitHub Pages, and no site to publish. Live site tests never run in CI.

## Packaging

- Build backend: `hatchling`. Version is dynamic, read from `all_crawler/__init__.py` (`__version__`). Bump that
  single value for a release; `pyproject.toml` intentionally has no static version.
- License metadata uses PEP 639 (`license = "Apache-2.0"`, `license-files = ["LICENSE", "NOTICE", "licenses/*"]`).
- The wheel contains the `all_crawler` package including `data/` fixtures and `py.typed`. The sdist additionally
  includes docs, examples, tests, assets, scripts, Makefile, and project docs.
- Quick local smoke of a built wheel:

  ```sh
  uv build
  python -m venv /tmp/all-crawler-smoke
  /tmp/all-crawler-smoke/bin/pip install dist/all_crawler-0.2.0-py3-none-any.whl
  /tmp/all-crawler-smoke/bin/all-crawler --version
  /tmp/all-crawler-smoke/bin/all-crawler adapters --json
  /tmp/all-crawler-smoke/bin/all-crawler demo --platform bing --limit 1
  /tmp/all-crawler-smoke/bin/all-crawler doctor --json
  ```

## Regenerating assets

`assets/logo.svg` and `assets/social-preview.svg` are the sources; PNGs are committed. To re-render (needs Pillow):

```sh
uv sync --extra assets
uv run python scripts/render_assets.py
```

## Release checklist

1. Ensure tests, coverage, ruff, `uv lock --check`, and `uv build` pass.
2. Update `CHANGELOG.md`: move `[Unreleased]` entries into the new version section with the date and links.
3. Bump `__version__` in `all_crawler/__init__.py` (the only place; `pyproject.toml` reads it dynamically).
4. Commit, tag `vX.Y.Z`, push the tag, and publish a GitHub Release with the wheel/sdist from `dist/`.
5. Do **not** publish a website, GitHub Pages, or a deploy workflow as part of a release.

## Style and scope

See [CONTRIBUTING.md](../CONTRIBUTING.md) for code style, invariants, and the scope boundary. In short: no stealth
flags, no CAPTCHA/anti-bot bypass, no bundled Xiaohongshu signature assets, no new out-of-scope platforms, no
networking in tests, and secrets never appear in output.
