# Development and release

## Requirements

- Rust **1.88 or newer** (CI tests stable and MSRV 1.88). [rustup](https://rustup.rs/) is the easy path.
- Chrome/Chromium + a matching `chromedriver` on `PATH` only if you want live Bing/Yahoo searches. The test
  suite, `demo`, and `--dry-run` need no browser, no driver, and no network.
- Optional: the `resvg` dev-dependency (already declared) to regenerate PNG assets from SVG via
  `cargo run --example render_assets`.

## Setup

```sh
git clone https://github.com/kabishou11/All_Crawler.git
cd All_Crawler
cargo build
cargo run -- demo
```

`Cargo.lock` is committed; `make install` runs `cargo build`.

## Commands

| Command | What it does |
| --- | --- |
| `make help` | List make targets |
| `make install` | `cargo build` |
| `make lint` | `cargo fmt --check` + `cargo clippy --all-targets -- -D warnings` + `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` |
| `make fmt` | `cargo fmt` (write mode) |
| `make test` | `cargo test` (offline suite; live tests ignored unless `ALL_CRAWLER_LIVE=1` and `--ignored`) |
| `make build` | `cargo build --release` |
| `make assets` | `cargo run --example render_assets` (re-render logo/social PNGs) |
| `make demo` | `cargo run -- demo` (offline fixtures) |
| `make doctor` | `cargo run -- doctor` |
| `make clean` | `cargo clean` |

Useful direct commands:

```sh
cargo test -q                                     # fast suite
cargo test --test x_adapter                       # one integration suite
cargo test --doc                                  # doc tests
cargo clippy --all-targets -- -D warnings
cargo fmt --check
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps
cargo build --release
cargo run --example xhs_local_plugin              # try the plugin protocol by hand
ALL_CRAWLER_LIVE=1 cargo test --test live -- --ignored   # opt-in live checks
```

Current suite: 137 offline tests across unit, integration, and doc tests, plus 2 opt-in live tests.

## Test layout

| Area | Files |
| --- | --- |
| Models & validation | `src/models.rs` (unit tests) |
| Crate-level example | `src/lib.rs` (dry-run doctest) |
| Config/YAML/dotenv/masking | `src/config.rs` (unit tests) |
| Text parsing, titles, challenge detection | `src/text.rs` (unit tests) |
| URL helpers | `src/url_util.rs` (unit tests) |
| Browser flags / driver errors | `src/browser.rs` (unit tests) |
| Output rendering / writers | `src/output.rs` (unit tests) |
| CLI commands, formats, exit codes | `src/cli.rs` (unit tests with injected stdout/stderr) |
| MCP framing, dispatch, tools | `src/mcp.rs` (unit tests) |
| Bing/Yahoo parsers and fixtures | `tests/bing_parser.rs`, `tests/yahoo_parser.rs`, `tests/fixtures/` |
| X API/cookie adapter | `tests/x_adapter.rs` (mock `HttpClient`) |
| Shared adapters, toolkit, batch | `tests/adapters.rs` |
| XHS plugin slot & protocol | `tests/xhs_plugin.rs` (real `/bin/sh` child processes) |
| Doctor/demo | `tests/demo_doctor.rs` |
| Policy guards | `tests/policy.rs` |
| Live (opt-in) | `tests/live.rs` — `#[ignore]`d unless `ALL_CRAWLER_LIVE=1` + `--ignored` |

Testing conventions:

- **No network in CI/tests.** Use `StaticFetcher` / `MappingFetcher` (`tests/common/mod.rs`) for HTML fetchers and
  the `MockClient` in `tests/x_adapter.rs` for X HTTP calls. Never require real credentials.
- **Parsers are pure.** Add a minimal HTML/JSON fixture (strip personal data) and assert the exact URLs/titles.
  Test fixtures live in `tests/fixtures/`; the demo embeds copies from `fixtures/demo/` via `include_str!` — keep
  them in sync when refreshing fixtures.
- **CLI tests** call `cli::run_with([...], &mut out, &mut err)` and assert exit codes and captured output.
- **MCP tests** call `McpServer::handle(...)` and `mcp::run_stdio_with(&server, input, output)`.
- **Plugin tests** write tiny `/bin/sh` scripts to a tempdir and run them through the real child-process
  protocol (Unix only).
- **Policy tests** (`tests/policy.rs`) fail if stealth flags or Xiaohongshu signature assets appear, or if
  `tests/live.rs` is missing.

## Continuous integration

`.github/workflows/tests.yml` runs on pushes to `main` and on pull requests:

1. **lint** — `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and a
   `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` doc build.
2. **test** matrix (stable and MSRV 1.88) — `cargo test --verbose`.
3. **build** — `cargo build --release`, then the release binary is smoke-tested:
   `--version` (must print exactly `0.2.0`), `adapters --json`, `doctor --json`, `demo --format json`,
   `search bing "apache license" --dry-run --limit 1`, `batch` dry-run, `fetch` with a bad URL (clean failure),
   `init` + overwrite refusal, and an MCP `ping` + `tools/list` over stdin/stdout.

There is no deploy job, no GitHub Pages, and no site to publish. Live site tests never run in CI.

## Packaging

- One crate: `all-crawler` binary + `all_crawler` library, versioned in `Cargo.toml` (single source: the crate
  version, exposed as `all_crawler::VERSION` and printed by `--version`).
- `Cargo.lock` is committed for reproducible builds; `include` in `Cargo.toml` packages `src`, `fixtures`,
  `examples`, `docs`, `assets`, `tests`, licenses, and project docs in the sdist-like publish set.
- Local smoke of a release build:

  ```sh
  cargo build --release
  target/release/all-crawler --version
  target/release/all-crawler adapters --json
  target/release/all-crawler demo --platform bing --limit 1
  target/release/all-crawler doctor --json
  ```

## Regenerating assets

`assets/logo.svg` and `assets/social-preview.svg` are the sources; PNGs are committed. To re-render
(deterministic, offline):

```sh
make assets          # cargo run --example render_assets
```

## Release checklist

1. Ensure `make lint`, `cargo test`, and `cargo build --release` pass, and CI is green on `main`.
2. Update `CHANGELOG.md`: move `[Unreleased]` entries into the new version section with the date and links.
3. Bump `version` in `Cargo.toml` (the only place; `--version` and the MCP serverInfo read it from the crate).
4. Commit, tag `vX.Y.Z`, and push the tag. A GitHub Release may attach the release binary, but no website,
   GitHub Pages, or deploy workflow is ever part of a release.

## Style and scope

See [CONTRIBUTING.md](../CONTRIBUTING.md) for code style, invariants, and the scope boundary. In short: no stealth
flags, no CAPTCHA/anti-bot bypass, no bundled Xiaohongshu signature assets, no new out-of-scope platforms, no
networking in tests, and secrets never appear in output.
