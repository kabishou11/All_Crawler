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

Requirements: Rust 1.88+ ([rustup](https://rustup.rs/)). Chrome/Chromium + a matching chromedriver are only
needed for live Bing and Yahoo searches; tests and demos never need a browser, driver, or network.

```sh
git clone https://github.com/kabishou11/All_Crawler.git
cd All_Crawler
cargo build
cargo run -- demo              # offline, no network, no Chrome
cargo test                     # offline test suite
```

`make help` lists the common commands.

## Everyday commands

| Command | Purpose |
| --- | --- |
| `make install` / `cargo build` | Build the binary and library |
| `make lint` | `cargo fmt --check` + `cargo clippy --all-targets -- -D warnings` + `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` |
| `make fmt` / `cargo fmt` | Format the code |
| `make test` / `cargo test` | Offline suite (live tests ignored unless `ALL_CRAWLER_LIVE=1` + `--ignored`) |
| `make build` / `cargo build --release` | Optimized build |
| `make assets` | Re-render logo/social PNGs from the SVGs (`cargo run --example render_assets`) |
| `make demo` | Offline parser demo from bundled fixtures |
| `make doctor` | Environment readiness report (no secrets) |
| `make clean` / `cargo clean` | Remove build artifacts |

Live website tests are `#[ignore]`d and only run with
`ALL_CRAWLER_LIVE=1 cargo test --test live -- --ignored`. CI never runs them. Don't fake live results or make
the offline suite depend on the network.

## Where to change what

| If you want to… | Look at |
| --- | --- |
| Change CLI commands/flags/output | `src/cli.rs`, `src/output.rs`, unit tests in `src/cli.rs` |
| Add or change a Bing/Yahoo parsing rule | `src/adapters/{bing,yahoo}.rs`, fixtures in `tests/fixtures/`, `tests/{bing,yahoo}_parser.rs` |
| Change shared pagination/dedupe/follow-links behaviour | `src/adapters/base.rs`, `src/browser.rs`, `tests/adapters.rs` |
| Change batch behaviour | `src/toolkit.rs` (`batch_search`), `src/cli.rs`, `tests/adapters.rs` |
| Change X API/cookie behaviour | `src/adapters/x_twitter.rs`, `tests/x_adapter.rs` |
| Change the XHS plugin protocol | `src/adapters/xhs.rs`, `examples/xhs_local_plugin.rs`, `tests/xhs_plugin.rs`, `docs/xhs-plugin.md` |
| Change config keys/validation/dotenv | `src/config.rs`, `config.example.yaml`, `.env.example`, unit tests in `src/config.rs` |
| Change MCP protocol/tools | `src/mcp.rs`, unit tests in `src/mcp.rs`, `docs/mcp.md` |
| Change doctor/demo | `src/{doctor,demo}.rs`, `fixtures/demo/`, `tests/demo_doctor.rs` |
| Change docs or README | `README.md`, `README.zh-CN.md`, `docs/`, `CHANGELOG.md` |
| Change CI/packaging | `Cargo.toml`, `.github/workflows/tests.yml`, `Makefile`, `Cargo.lock` |

When you copy or refresh fixtures into `fixtures/demo/`, keep them in sync with `tests/fixtures/` (demo data
has no secrets, only small synthetic samples).

## Invariants we will not trade away

1. **No stealth.** Never add `--disable-blink-features=AutomationControlled`, `excludeSwitches`,
   `useAutomationExtension`, `execute_cdp_cmd`, or scripts that hide `navigator.webdriver`. `tests/policy.rs`
   guards this.
2. **No bypass.** On an obvious human-check/CAPTCHA page, raise a clear fetch error and stop. Never solve,
   outsource, or evade it.
3. **No bundled Xiaohongshu assets.** The plugin slot may run a user-supplied executable; it must keep refusing
   Spider_XHS-looking trees.
4. **Dry-run is truly offline.** `--dry-run` (CLI, adapters, MCP) must never open a socket or launch Chrome.
5. **Secrets never print or commit.** `config`, `doctor`, logs, MCP responses, and error messages mask or omit
   tokens/cookies. Tests must use fake values only.
6. **HTTP(S) only for fetches.** Reject `file:`, `javascript:`, and other schemes before opening a URL.
7. **Public names stay stable.** Keep exported items (`Toolkit`, `SearchQuery`, `BingAdapter`, `YahooAdapter`,
   `parse_bing_html`, `parse_yahoo_html`, `BING_READY_SELECTORS`, `unwrap_bing_href`, `is_bing_no_results`, …)
   unless the change is explicitly a breaking one documented in `CHANGELOG.md`.
8. **Offline tests stay offline.** Use `StaticFetcher`, `MappingFetcher`, and the X `MockClient`; never make
   CI depend on a live site or a browser.

## Tests

- Add tests for every behaviour change. Parsers are pure functions — prefer small HTML/JSON fixtures over mocks.
- Network code is tested through the `MockClient` transport (X adapter) and injected fetchers (Bing/Yahoo).
- CLI behaviour is tested via `cli::run_with([...], &mut out, &mut err)`; MCP via `McpServer::handle` and
  `run_stdio_with` over `Cursor<Vec<u8>>`.
- The XHS plugin is tested with real `/bin/sh` child processes speaking the JSON-lines protocol.
- Run the full gate before opening a PR:

  ```sh
  cargo fmt --check
  cargo clippy --all-targets -- -D warnings
  RUSTDOCFLAGS="-D warnings" cargo doc --no-deps
  cargo test
  cargo build --release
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

- Idiomatic Rust, edition 2021; `cargo fmt` is the formatting authority (CI enforces `--check`).
- `clippy` must be clean (`-D warnings`) for all targets, including tests and examples; `cargo doc` must build
  without warnings and the crate-level doctest in `src/lib.rs` must keep passing.
- Comments explain *why* (a safety boundary, a site quirk, a non-obvious fallback), not *what*.
- Keep dependencies minimal; justify new runtime dependencies in the PR (dev-dependencies for examples/tests are
  still dependencies — argue for them too).
- Error handling goes through `CrawlError`; avoid `unwrap`/`expect` outside tests, invariants, and provably
  infallible serialization.

## Security

Do not open public issues for vulnerabilities. Follow [SECURITY.md](SECURITY.md).
