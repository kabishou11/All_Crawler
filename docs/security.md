# Security

All_Crawler runs locally on your machine, uses **your** browser and **your** credentials, and never opens a
network listener. This page describes its trust boundaries, what it protects, and what is explicitly out of scope.

## Trust boundaries

```mermaid
flowchart LR
    YOU["You / your agent"] -->|CLI or stdio MCP| APP["All_Crawler process"]
    APP -->|W3C WebDriver| DRIVER["chromedriver"]
    DRIVER -->|launches| CHROME["Chrome (sandbox on by default)"]
    CHROME -->|HTTP(S)| SITES["Bing / Yahoo"]
    APP -->|Bearer token / cookies| XAPI["X API / GraphQL"]
    APP -->|spawn + JSON lines| PLUGIN["User XHS plugin (child process)"]
    ENV[".env / environment / config.yaml"] --> APP
    APP -->|results + masked config| OUT["stdout / --out files"]
```

| Component | Trust level | Notes |
| --- | --- | --- |
| Config files & environment | **Trusted** | YAML is parsed with serde_yaml into typed structs (no arbitrary object construction); unknown keys are rejected. `.env` is simple text parsing. |
| Remote web pages (Bing/Yahoo) | **Untrusted data** | HTML is parsed with scraper/html5ever and converted to text; scripts are never executed. Snippets/titles are data, not instructions. |
| Remote API JSON (X) | **Untrusted data** | Parsed with serde_json; malformed or non-object JSON raises a fetch error. |
| Plugin stdout/stderr | **Untrusted data** | Parsed as JSON; error tails are truncated and quoted as text, never executed. |
| Chrome | **Sandboxed by default** | `browser.no_sandbox` is `false` by default; `--no-sandbox` is only added when you explicitly opt in for disposable containers. |
| Xiaohongshu plugin | **Trusted code you install** | Runs as a child process with your permissions. The Spider_XHS marker check is a best-effort refusal, not a sandbox. |
| MCP client/agent | **Same privileges as you** | The stdio server can trigger live searches (unless `dry_run`), read config (masked), and inspect paths via `doctor`. |

## Credentials and secrets

- Credentials come only from your environment, `.env`, or config file. **No tokens, cookies, or web bearer values
  are hard-coded** in the crate (the X `search_query_id` is a rotating query hash, not a credential).
- `.gitignore` excludes `.env`, `.env.local`, `config.yaml`, `config.yml`, `config.json`, cookie files,
  `.secrets/`, `cookies/`, and `target/`. `config.example.yaml` and `.env.example` contain empty
  values/placeholders only.
- `all-crawler config` and MCP `show_config` mask secrets (`ab***yz` for values longer than 8 characters, `***`
  for shorter non-empty values, empty for unset).
- `all-crawler doctor` reports only presence booleans/words (`present`/`missing`) and paths; it never includes
  tokens or cookies.
- `.env` loading never overrides variables already present in the process environment.
- Error messages for the X adapter include HTTP status and a truncated response body (up to 300 characters) for
  unexpected errors; credentials are sent only in headers and are not echoed. Still, avoid pasting full error
  output publicly if a remote service might reflect sensitive data.

## Network and filesystem behavior

- **Scheme guard**: all fetch/follow-link/`fetch()` URLs must be `http` or `https` with a host; `file:`,
  `javascript:`, `ftp:`, and relative URLs are rejected before any browser or HTTP call.
- **Dry-run is offline**: `--dry-run` (CLI and MCP) and `all-crawler demo` never open sockets, never launch Chrome,
  and never call remote APIs.
- **WebDriver client**: chromedriver is spawned on a local port with null stdio; the session is deleted and the
  child killed on drop. No stealth flags, no WebDriver hiding, no CDP fingerprint patches, no proxy rotation or
  CAPTCHA solving. `tests/policy.rs` guards against `--disable-blink-features=AutomationControlled`,
  `execute_cdp_cmd`, `Object.defineProperty(navigator, 'webdriver'`, and named stealth flags.
- **Human checks stop the run**: when Chrome loads an obvious CAPTCHA/verification page, `ChromePageFetcher::get`
  raises a fetch error with suggestions (slow down, fewer pages, visible browser to complete it yourself, or stop).
  Ordinary no-results pages are not treated as challenges.
- **File outputs**: `--out PATH` writes only where you point it (parent directories are created). Results are
  data (JSON/CSV/JSONL/text); no executable content is produced. The MCP server writes no files.
- **No listener**: there is no HTTP server, web UI, or GitHub Pages site in this repository.

## MCP server

- Transport is stdio only; it does not bind a port.
- Requests with no `id` are treated as notifications and never answered; invalid JSON/messages produce JSON-RPC
  errors without crashing the loop.
- `doctor` and `show_config` are read-only and masked. `search`, `batch_search`, and `fetch_page` perform the same
  network operations as the CLI.
- Treat any agent you connect as having the ability to run searches and read the masked config; use `dry_run` while
  verifying setup.

## Optional plugin boundary

- The XHS plugin slot exists so users can connect their **own** executable without bundling unlicensed or abusive
  code. This repository ships no Xiaohongshu crawler, signature JS, login bypass, or upload tooling.
- The plugin runs as a **child process** (not in-process), so a crash does not take down All_Crawler, and its
  stdout is parsed strictly as JSON. It still runs with your user permissions: review and trust a plugin before
  pointing `xhs.plugin_command` at it, just as you would any dependency.

## Supply chain

- One language, one manifest: dependencies are declared in `Cargo.toml` and locked in `Cargo.lock`. Dependabot
  tracks the `cargo` ecosystem.
- The WebDriver client has no third-party driver-manager: nothing downloads executables at runtime except
  launching the `chromedriver` you installed.
- CI (GitHub Actions) runs `cargo fmt --check`, `clippy -D warnings`, a `rustdoc -D warnings` doc build, and the
  offline test suite on stable and MSRV before any merge.

## Out of scope

- Defending against a local attacker who can read your shell history, environment, `.env`, config, or Chrome
  profile.
- Website-side blocking, rate limiting, or anti-bot responses. All_Crawler intentionally does not evade them.
- Malicious third-party plugin code or compromised dependencies beyond standard package management practice.
- Legal compliance, terms-of-service review, or data protection for what you choose to search and store.
- `browser.no_sandbox: true`: enabling it weakens Chrome's process isolation; use it only in disposable containers.

## Reporting

Please report vulnerabilities privately via GitHub Security Advisories — see [SECURITY.md](../SECURITY.md). Do not
open a public issue for security problems.
