<p align="center">
  <img src="assets/logo.svg" width="128" alt="All_Crawler mark">
</p>

<h1 align="center">All_Crawler</h1>

<p align="center">
  <img src="assets/social-preview.svg" alt="All_Crawler — Bing, Yahoo, and authenticated X" width="800">
</p>

**All_Crawler** is a small, installable Python toolkit for **Bing** and **Yahoo** HTML search (Selenium) and **authenticated X (Twitter)** lookup. Xiaohongshu is an **optional plugin slot**, not a bundled crawler.

This rewrite matches the code that actually ships. It does **not** search Google, Yandex, YouTube, or TikTok. It does **not** bypass anti-bot systems, CAPTCHAs, or WAFs.

中文说明见下方 [中文](#中文).

---

## What is implemented

| Adapter | How it works | Auth |
| --- | --- | --- |
| `bing` | Chrome via Selenium, parses Bing result HTML | None |
| `yahoo` | Chrome via Selenium, parses Yahoo result HTML | None |
| `x` / `twitter` | Official X API v2 **or** cookies you export from **your** browser | Bearer and/or your own `auth_token` + `ct0` |
| `xhs` | Not bundled. Loads a user wrapper if you configure one | Your cookies, in your plugin |

**Limits you should expect**

- Bing and Yahoo need a working Chrome/Chromium. Selectors break when those sites change markup.
- Default `max_pages` is **3**, not 1000. There is no global browser driver and no hard-coded query.
- If a page shows a human check, the run **stops**. Complete it yourself in a non-headless browser you control, or wait. This project will not hide WebDriver or spoof fingerprints.
- X API v2 recent search only covers the window the API documents (commonly about seven days) and follows X rate limits.
- Cookie mode for X uses GraphQL endpoints the web client calls. Query ids rotate; copy a fresh id from your DevTools if a call fails. Supply `ALL_CRAWLER_X_WEB_BEARER` from **your** session. Nothing is hard-coded.
- Xiaohongshu is documented in [docs/xhs-plugin.md](docs/xhs-plugin.md). Spider_XHS source and signature JS are **not** included.

A 1280×640 social image is at [assets/social-preview.png](assets/social-preview.png) (GitHub: Settings → General → Social preview).

## Install

Python 3.10 or newer.

```bash
git clone https://github.com/kabishou11/All_Crawler.git
cd All_Crawler
python -m venv .venv
source .venv/bin/activate   # Windows: .venv\Scripts\activate
pip install -e ".[dev,browser]"
```

`.[browser]` pulls `webdriver-manager` so ChromeDriver can be fetched when it is not on `PATH`.

```bash
cp config.example.yaml config.yaml   # gitignored
cp .env.example .env                 # gitignored
all-crawler --help
all-crawler adapters
all-crawler search bing "apache license" --dry-run
```

Legacy scripts `bing_crawler.py` and `yahoo_crawler.py` are thin wrappers around the same CLI (`--query` / `--dry-run`).

## Configuration

Secrets live in the environment or in gitignored files. Expand `${ALL_CRAWLER_X_BEARER_TOKEN}` in YAML.

```yaml
# config.yaml (do not commit)
x:
  mode: api   # or cookie
  bearer_token: ${ALL_CRAWLER_X_BEARER_TOKEN}
```

```bash
# .env (do not commit)
ALL_CRAWLER_X_BEARER_TOKEN=your_developer_portal_bearer
```

Inspect the loaded file with secrets masked:

```bash
all-crawler config
```

## CLI

```bash
all-crawler search bing "open source" --limit 10 --region US
all-crawler search yahoo "open source" --limit 10 --dry-run
all-crawler search x "from:You" --limit 10
all-crawler search xhs "topic" --dry-run
all-crawler search bing "q" --format json --out output/bing.json
all-crawler mcp
```

`--dry-run` prints the URLs or API endpoints that would be used and never opens a socket.

## X (Twitter)

**Preferred: API mode** — create an app in the X developer portal, copy **your** bearer token, set `ALL_CRAWLER_X_BEARER_TOKEN`, keep `x.mode: api`.

**Cookie mode** — only for **your** logged-in account:

1. In the browser where you are logged in, copy the `auth_token` and `ct0` cookies into `ALL_CRAWLER_X_COOKIE`.
2. Copy the `Authorization` bearer from that same session into `ALL_CRAWLER_X_WEB_BEARER`.
3. Set `x.mode: cookie`. If GraphQL fails, set `x.search_query_id` from the failing request in DevTools.

Do not use anyone else's cookies. Cookie-session parsing was adapted from [caolvchong-top/twitter_download](https://github.com/caolvchong-top/twitter_download) (MIT); see [NOTICE](NOTICE) and [licenses/twitter_download.MIT.txt](licenses/twitter_download.MIT.txt).

## Xiaohongshu

There is no built-in XHS crawler. Point `ALL_CRAWLER_XHS_PLUGIN_MODULE` at **your** wrapper. The example stub is [examples/xhs_local_plugin.py](examples/xhs_local_plugin.py). Details: [docs/xhs-plugin.md](docs/xhs-plugin.md).

## Agent host (MCP)

Stdio MCP server, protocol `2024-11-05`, tools `list_adapters`, `search`, `show_config`.

```bash
all-crawler mcp
```

Copy-paste host snippets (empty secrets) are in [docs/mcp.md](docs/mcp.md) and [examples/mcp-stdio.json](examples/mcp-stdio.json). Example tool call:

```json
{
  "name": "search",
  "arguments": {
    "platform": "bing",
    "query": "apache license",
    "limit": 5,
    "dry_run": true
  }
}
```

## Tests

```bash
pip install -e ".[dev]"
python -m pytest
```

Live website calls are skipped unless `ALL_CRAWLER_LIVE=1`. CI does not fake live results.

## Use and terms

Use this toolkit only on systems you are allowed to query, with **your** accounts and tokens, and in line with each site's terms of service. It is meant for learning and for collecting data you already have a right to access. You are responsible for how you run it.

Google, Yandex, YouTube, and TikTok adapters are out of scope for this tree.

## License

Apache License 2.0 — [LICENSE](LICENSE). Third-party notices: [NOTICE](NOTICE).

---

## 中文

All_Crawler 是可安装的 Python 工具包：用 Selenium 检索 **Bing / Yahoo** 结果页，并用**你自己提供的**令牌或 Cookie 访问 **X**。小红书只提供**可选插件接口**，源码里没有爬虫实现，也不会拷贝 Spider_XHS 或签名脚本。

旧版 README 写过 Google / Yandex / YouTube / TikTok 和「绕过反爬」。那些能力**不存在**，本仓库也不再承诺。

```bash
pip install -e ".[dev,browser]"
cp config.example.yaml config.yaml
cp .env.example .env
all-crawler search bing "关键词" --dry-run
```

- Bing / Yahoo：本机 Chrome，默认最多 3 页；遇到验证码会停止，不会伪装浏览器指纹。
- X：优先官方 API v2（`ALL_CRAWLER_X_BEARER_TOKEN`）；Cookie 模式只能用你自己的登录态。
- 小红书：见 [docs/xhs-plugin.md](docs/xhs-plugin.md)。
- MCP：`all-crawler mcp`，配置示例见 [docs/mcp.md](docs/mcp.md)，不要把密钥写进仓库。

请遵守各平台服务条款，仅用于学习或你有权访问的数据。
