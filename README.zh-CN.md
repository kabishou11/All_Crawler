<p align="center">
  <img src="assets/social-preview.svg" alt="All_Crawler — Bing · Yahoo · X" width="820">
</p>

<h1 align="center">All_Crawler</h1>

<p align="center"><strong>三个搜索适配器，一个诚实的插件槽位，零歪门邪道。</strong></p>

<p align="center">
  <a href="https://github.com/kabishou11/All_Crawler/actions/workflows/tests.yml"><img src="https://github.com/kabishou11/All_Crawler/actions/workflows/tests.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache--2.0-blue.svg" alt="License: Apache-2.0"></a>
  <a href="pyproject.toml"><img src="https://img.shields.io/badge/python-3.10%2B-2b5a86.svg" alt="Python 3.10+"></a>
  <a href="docs/development.md"><img src="https://img.shields.io/badge/coverage-%E2%89%A590%25-brightgreen.svg" alt="覆盖率门槛 ≥ 90%"></a>
  <a href="docs/mcp.md"><img src="https://img.shields.io/badge/MCP-stdio-d5472a.svg" alt="MCP stdio"></a>
</p>

[English](README.md) · **简体中文**

All_Crawler 是一个小巧、可安装的 Python 工具包：用 Selenium 检索 **Bing** 与 **Yahoo** 的 HTML 结果页，用**你自己提供的凭据**
检索 **X（Twitter）**，并提供 CLI、类型清晰的 Python API、面向 AI Agent 的 stdio **MCP 服务**，以及一个可选的
**小红书插件槽位**。

> **先把边界说清楚。** 本仓库**不**支持 Google、Yandex、YouTube、TikTok；**不**破解验证码、**不**绕过反爬系统、**不**隐藏
> WebDriver、**不**伪造浏览器指纹；**不**打包小红书爬虫、Spider_XHS 源码或签名 JS；也**没有**官网、Web UI 或部署流程。
> 提交代码前请先读[范围与非目标](docs/scope-and-non-goals.md)。

---

## 60 秒上手（完全离线）

需要 Python 3.10+。下面这些命令**不需要** API Key、Chrome 或网络：

```sh
git clone https://github.com/kabishou11/All_Crawler.git
cd All_Crawler
uv sync --extra dev --extra browser        # 或者：pip install -e ".[dev,browser]"

uv run all-crawler demo                    # 解析随包自带的 fixture（Bing + Yahoo + X）
uv run all-crawler demo --platform x --format json
uv run all-crawler doctor                  # 检查 Chrome / chromedriver / 凭据就绪情况
uv run all-crawler search bing "apache license" --dry-run --limit 2
uv run all-crawler adapters --json
```

`demo` 只解析 `all_crawler/data/`，不会访问网络：

```text
  1. [bing] Apache License 2.0
      https://example.com/apache
  2. [bing] NOTICE file howto
      https://example.org/notice
  3. [yahoo] Yahoo result one
      https://example.com/yahoo-one
  ...
  5. [x] hello from the documented API
      https://x.com/ada/status/123
```

`--dry-run` 只打印计划访问的 URL / API 端点，不开 socket、不启动浏览器；`doctor` 永远不输出密钥值。

## 实际提供什么

| 适配器 | 实现方式 | 认证 | 限制与行为 |
| --- | --- | --- | --- |
| `bing` | Selenium + Chrome，解析 Bing 自然结果 | 无 | 每个地区最多 `max_pages` 页（默认 3），每页 10 条；遇到无结果标记提前停止；解码 `bing.com/ck/a`；遇到人机校验页停止 |
| `yahoo` | Selenium + Chrome，解析 Yahoo 主结果 | 无 | 最多 `max_pages` 页（默认 3）；过滤 sitelink；清理拆分标题与面包屑 |
| `x` / `twitter` | 官方 X API v2 **或** Cookie 会话 GraphQL | 你自己的 Bearer Token **或** 从**你自己**的浏览器会话导出的 Cookie | API 模式把 `since`/`until` 映射为 `start_time`/`end_time`，按 `next_token` 翻页；429 会报告重置时间；Cookie 模式只取单页 |
| `xhs` | **可选插件槽位**，加载你自己提供的包装模块 | 你自己的 Cookie（由插件定义） | 不打包爬虫、不打包签名资源；拒绝看起来像 Spider_XHS 的目录 |

HTML 适配器共享 `PaginatedSearchAdapter`：确定性的计划 URL、等待 ready CSS、无结果提前停止、URL 去重、按 `limit`
截断，以及可选的 **follow-links**（抓取每条结果页，把真实 `<title>` 写入 `metadata.page_title`，并附正文摘要）。

## 安装

```sh
# 推荐用 uv
uv sync --extra dev --extra browser

# 或在虚拟环境中用 pip
python -m venv .venv && source .venv/bin/activate
pip install -e ".[dev,browser]"
```

| 可选依赖 | 内容 | 用途 |
| --- | --- | --- |
| `browser` | `webdriver-manager` | 当 ChromeDriver 不在 `PATH` 时自动获取 |
| `dev` | `pytest`、`pytest-cov`、`ruff` | 测试、覆盖率门槛、代码检查 |
| `assets` | `pillow` | 从 SVG 重新渲染 PNG 资源（`scripts/render_assets.py`） |

核心依赖已经包含 `selenium`、`httpx`、`beautifulsoup4`、`lxml`、`PyYAML`。真正检索 Bing / Yahoo 还需要本机安装
Chrome/Chromium；`all-crawler doctor` 会告诉你它找到了什么。

```sh
cp config.example.yaml config.yaml   # 已在 .gitignore 中
cp .env.example .env                 # 已在 .gitignore 中
all-crawler search bing "apache license" --dry-run --limit 5
```

旧脚本 `bing_crawler.py` 和 `yahoo_crawler.py` 仍然保留，作为 `all-crawler search` 的已弃用兼容包装。

## CLI 速览

```sh
all-crawler adapters [--json]
all-crawler search bing "open source" --limit 10 --region US
all-crawler search yahoo "open source" --limit 10 --language en --out output/yahoo.csv
all-crawler search x "from:python" --limit 20 --since 2026-01-01 --until 20260131
all-crawler search bing "apache license" --follow-links --format json --out output/bing.json
all-crawler config [--json]          # 默认扁平 key/value 表；密钥已脱敏
all-crawler doctor [--json]          # 环境体检；不输出密钥
all-crawler demo [--platform bing|yahoo|x|all] [--limit N] [--format table|json|csv]
all-crawler mcp                      # 启动 stdio MCP 服务
```

- `--config PATH` 放在子命令**前面或后面**都可以。
- 退出码统一：`0` 成功/帮助，`1` 运行时失败（网络、认证、Chrome、插件），`2` 用法/配置错误。
- `search --format` 支持 `table`、`json`、`csv`；`--out PATH` 写出 JSON 或 CSV（后缀 `.csv` 或显式
  `--format csv`；CSV 为带 BOM 的 UTF-8），并打印文件路径。
- `search` 选项：`--limit`（1–1000）、`--region`、`--language`、`--since`、`--until`、`--dry-run`、
  `--follow-links`、`--format`、`--out`。

完整参考：[docs/cli.md](docs/cli.md)。

## 配置

优先级：内置默认值 → 工作目录 `.env`（不覆盖已有环境变量）→ 配置文件（`--config` / `ALL_CRAWLER_CONFIG` /
`./config.yaml`）→ `${VAR}` / `${VAR:-default}` 展开。**`config.example.yaml` 只是模板，不会被自动加载。**

```yaml
# config.yaml（已在 .gitignore 中）
x:
  mode: api                                   # 或：cookie
  bearer_token: "${ALL_CRAWLER_X_BEARER_TOKEN}"
bing:
  max_pages: 3
  regions: ["US"]
  follow_links: false
browser:
  headless: true
  no_sandbox: false                           # 仅在一次性容器中显式开启
```

```dotenv
# .env（已在 .gitignore 中）
ALL_CRAWLER_X_BEARER_TOKEN=你的开发者平台_Bearer_Token
```

每个配置键都会校验，出错时抛出带字段名的 `ConfigError`；`all-crawler config` 会把所有 Token/Cookie 脱敏为
`ab***yz` 后展示。`.env` 解析器支持 `export KEY=VALUE`、引号、行内注释和 UTF-8 BOM。环境变量只会通过 YAML 中的
`${...}` 占位符注入凭据——记得把 `config.example.yaml` 复制为 `config.yaml` 或显式传给 `--config`。

全部键、取值范围与脱敏规则：[docs/configuration.md](docs/configuration.md)。

## X（Twitter）：两种有文档的模式

**API 模式（推荐）**——在 X 开发者平台创建应用，把**你自己的** Bearer Token 放进
`ALL_CRAWLER_X_BEARER_TOKEN`，保持 `x.mode: api`。`since` / `until` 接受 `YYYYMMDD`、`YYYY-MM-DD` 或 ISO-8601，
映射到 `start_time` / `end_time`；API 翻页跟随 `next_token` 直到达到 `limit`。HTTP 401/403 抛出 `AuthError`；
HTTP 429 抛出 `FetchError`，消息中包含由 `x-rate-limit-reset` 换算出的 UTC 重置时间。

**Cookie 模式（仅限你自己的账号）**——从你已登录浏览器的 Cookie 中复制 `auth_token` 与 `ct0` 到
`ALL_CRAWLER_X_COOKIE`，从同一会话的开发者工具复制 `Authorization` Bearer 到 `ALL_CRAWLER_X_WEB_BEARER`，设置
`x.mode: cookie`。如果 GraphQL 调用失败，从你自己的开发者工具复制新的 `x.search_query_id`。不要使用他人的 Cookie。
Cookie 响应解析参考了 [caolvchong-top/twitter_download](https://github.com/caolvchong-top/twitter_download)（MIT），详见
[NOTICE](NOTICE)。

细节：[docs/adapters.md](docs/adapters.md#x-x--twitter)。

- **`fetch()`**：Bing/Yahoo 通过 `fetch_page()` 实现。`Toolkit.fetch(platform, url)` 对这两个适配器返回 `PageContent`，
  对未实现 `fetch()` 的适配器（如 `x`）抛出 `AdapterError`；对 `xhs` 则委托给插件的可选 `fetch(url)`，返回 `None`
  时同样抛出 `AdapterError`。

## 小红书：只有插件槽位

仓库不包含小红书爬虫。把 `xhs.plugin_module`（以及可选的 `xhs.plugin_path`）指向**你自己拥有**的包装模块，模块需暴露
`create_adapter(config)`，返回带有 `search(query)`（可选 `fetch(url)`）的对象。模板见
[examples/xhs_local_plugin.py](examples/xhs_local_plugin.py)；加载器会拒绝看起来像 Spider_XHS 的目录。详见
[docs/xhs-plugin.md](docs/xhs-plugin.md)。

```sh
all-crawler search xhs "话题" --dry-run   # 未配置时给出说明
```

## Python API

```python
from all_crawler import Toolkit

toolkit = Toolkit.from_path(None)          # 或传入 "config.yaml"
preview = toolkit.search("bing", "apache license", limit=5, dry_run=True)
print(preview[0].url, preview[0].metadata["dry_run"])
```

`Toolkit.search(platform, text, *, limit=10, region=None, language=None, since=None, until=None, dry_run=False,
follow_links=False)` 返回 `list[SearchResult]`；`Toolkit.fetch(platform, url)` 对实现了 `fetch()` 的适配器（Bing/Yahoo）
返回 `PageContent(url, title, text)`，否则抛出 `AdapterError`（例如 `x`）。未知平台抛出 `AdapterError`；非法查询参数
抛出 `QueryError`；所有错误都继承自 `AllCrawlerError`。

## Agent 接口（MCP）

`all-crawler mcp` 启动基于 stdio 和 JSON-RPC 2.0 的 MCP 服务（协议 `2024-11-05`），提供四个工具：

| 工具 | 作用 |
| --- | --- |
| `list_adapters` | 内置与可选适配器的元数据 |
| `search` | 检索单个平台，支持 `limit`、`region`、`language`、`since`、`until`、`dry_run`、`follow_links` |
| `show_config` | 脱敏后的已加载配置 |
| `doctor` | 只读的环境体检报告（不含密钥） |

通知（没有 `id` 的消息）永远不会收到回复。协议错误使用 `-32700`/`-32600`/`-32601`/`-32602`；工具执行失败返回
`isError: true` 的文本内容。Claude Desktop、Cursor、Codex 的配置片段见 [docs/mcp.md](docs/mcp.md)，骨架文件见
[examples/mcp-stdio.json](examples/mcp-stdio.json)。

## 质量与开发

```sh
make lint        # ruff check .
make test        # 离线 pytest（200+ 测试）
make cov         # 覆盖率门槛：--cov-fail-under=90（目前约 96%）
make build       # uv build -> wheel + sdist
make demo        # 离线演示
make doctor      # 环境体检
```

- 测试**完全离线**：fixture、`StaticFetcher`/`MappingFetcher`、`httpx.MockTransport`；真实网站测试默认跳过，只有设置
  `ALL_CRAWLER_LIVE=1` 才运行。
- `tests/test_policy.py` 守住边界：禁止 stealth 参数与小红书签名资源进入仓库。
- CI 运行 Ruff、`uv lock --check`、Python 3.10–3.13 矩阵上的测试与 ≥90% 覆盖率门槛、`uv build`，以及全新虚拟环境
  安装 wheel 的冒烟测试（CLI、doctor、demo、dry-run、MCP ping）。没有部署任务。
- 打包使用 `hatchling`，版本只在 `all_crawler/__init__.py` 维护（当前 **0.2.0**）。

参见 [CONTRIBUTING.md](CONTRIBUTING.md)、[docs/development.md](docs/development.md) 与中文
[学习指南](docs/learning-guide.zh-CN.md)。

## 文档地图

| 从这里开始 | 然后 |
| --- | --- |
| [范围与非目标](docs/scope-and-non-goals.md) | 本仓库做什么、绝不做什么 |
| [CLI](docs/cli.md) | 命令、参数、输出格式、退出码、旧脚本兼容层 |
| [配置](docs/configuration.md) | 全部配置键、优先级、`.env` 规则、脱敏 |
| [适配器](docs/adapters.md) | Bing/Yahoo/X 行为、follow-links、插件契约 |
| [架构](docs/architecture.md) | 模块地图、请求流程、错误模型、设计决策 |
| [MCP](docs/mcp.md) | 协议、工具、错误码、宿主配置、示例 |
| [安全](docs/security.md) | 信任边界、凭据、浏览器/插件安全 |
| [故障排查](docs/troubleshooting.md) | 常见错误与解决办法 |
| [开发](docs/development.md) | 环境、测试、CI、打包、发布清单 |
| [学习指南](docs/learning-guide.zh-CN.md) | 代码导览、设计要点与离线练习 |
| [更新日志](CHANGELOG.md) | Unreleased 内容与补录的 0.2.0 / 0.1.0 历史 |
| [贡献指南](CONTRIBUTING.md) · [安全策略](SECURITY.md) | 如何参与、如何私下报告安全问题 |

## 使用与条款

请仅在你有权访问的系统上使用 All_Crawler，使用**你自己的**账号与 Token，并遵守各平台的服务条款。它面向学习以及你
有权获取的数据——如何使用由你负责。本项目不会添加 Google/Yandex/YouTube/TikTok 适配器、验证码/反爬绕过、隐身模式、
打包小红书资源，或任何与本工具包无关的功能。详见 [docs/scope-and-non-goals.md](docs/scope-and-non-goals.md)。

## 许可证

Apache License 2.0 —— [LICENSE](LICENSE)。第三方声明：[NOTICE](NOTICE)。
