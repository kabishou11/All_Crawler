## Summary

<!-- What changed and why? Link the issue if one exists. -->

## Scope check

- [ ] This change stays inside All_Crawler's [scope and non-goals](https://github.com/kabishou11/All_Crawler/blob/main/docs/scope-and-non-goals.md).
- [ ] I did **not** add Google/Yandex/YouTube/TikTok adapters, stealth flags, CAPTCHA/anti-bot bypass, bundled Xiaohongshu/Spider_XHS assets, a website, or a deploy workflow.
- [ ] No real tokens, cookies, or personal data are included (tests use fake values and fixtures).

## What changed

-

## Verification

<!-- Paste the commands you ran and their results. -->

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps
cargo test
cargo build --release
```

- [ ] Tests added/updated for behavior changes (offline only; no network, no Chrome, no chromedriver required)
- [ ] No version bump, tag, or release in this PR
- [ ] Docs updated if user-visible behavior changed (`README.md`, `README.zh-CN.md`, `docs/`, `CHANGELOG.md` under `[Unreleased]`)
