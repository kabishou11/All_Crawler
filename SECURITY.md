# Security Policy

All_Crawler is a learning-oriented search toolkit that runs Chrome locally, calls authenticated APIs with
**your** credentials, and can run a user-owned Xiaohongshu plugin executable. It is not a hosted service and has
no network listener of its own. We still take reports about its trust boundaries seriously.

## Supported versions

| Version | Supported |
| --- | --- |
| 0.2.x (current) | yes |

## Reporting a vulnerability

Please **do not open a public issue** for security problems. Use GitHub's private vulnerability reporting:
<https://github.com/kabishou11/All_Crawler/security/advisories/new> (Security → Report a vulnerability).

Helpful reports include:

- affected version / commit and your OS;
- a minimal reproduction (ideally with `all-crawler demo` or mocked fixtures, no real credentials);
- what boundary was crossed and what you expected to happen;
- any relevant `all-crawler doctor --json` output **with secrets removed** (doctor never prints secret values).

We aim to acknowledge within a few days and will credit reporters in the advisory unless you prefer otherwise.
This is a small project, so please calibrate disclosure timelines accordingly.

## Scope

**In scope (0.2.x):**

- Credential leakage in CLI output (`config`, `doctor`, `adapters`, `demo`, `search`, `batch`, `fetch`), error
  messages, MCP responses, or logs — tokens/cookies should be masked or omitted.
- Configuration/`.env` handling bugs that unexpectedly override an existing process environment variable, read
  unintended files, or execute code from YAML.
- URL scheme bypass: fetching `file:`, `javascript:`, or other non-HTTP(S) URLs through fetch/search/batch/
  follow-links.
- MCP server issues: notifications receiving replies, malformed JSON-RPC crashing the process, or read-only tools
  writing files / leaking secrets. (The MCP server is stdio-only and inherits CLI privileges by design.)
- WebDriver client issues: driver/session mishandling, argument injection through config values, or challenge
  pages being silently bypassed.
- Package/build issues: malicious or unintended files shipped with the crate, or a release workflow that leaks
  secrets.
- The policy invariants being violated: stealth flags, WebDriver hiding, fingerprint spoofing, or bundled
  Xiaohongshu signature assets (`tests/policy.rs` should catch these).

**Out of scope / known limitations (documented in [docs/security.md](docs/security.md)):**

- A remote website blocking, fingerprinting, or rate-limiting your requests. All_Crawler deliberately does not
  bypass anti-bot checks or hide automation; human-check pages cause a stop and a clear error.
- Malicious code in a Xiaohongshu plugin **you** install. Plugins run as child processes with your user
  permissions; the Spider_XHS marker check is a best-effort refusal, not a sandbox.
- A local attacker with access to your shell, environment variables, `.env`, or browser profile. Credentials are
  stored wherever you put them; use appropriate file permissions.
- Page content returned by a remote site being untrusted text. HTML is parsed with scraper/html5ever, scripts are
  never executed, and extracted text is treated as data. Plugin stdout is parsed strictly as JSON, never
  executed.
- `browser.no_sandbox: true` reducing Chrome's sandbox isolation. It is opt-in and intended only for disposable
  containers; the default keeps Chrome's sandbox enabled.
- Third-party site terms of service or legal compliance for your use of collected data — that is your
  responsibility.

## Automated checks

CI runs `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, the offline test suite on stable and
MSRV, a policy test (`tests/policy.rs`) that asserts no stealth flags or Xiaohongshu signature assets exist, and
a release-build smoke test of the binary (including an MCP `ping`/`tools/list` round-trip). Tests never require
real credentials, a browser, or network access.
