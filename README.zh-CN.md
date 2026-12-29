<p align="center">
  <img src="assets/social-preview.svg" alt="All_Crawler — Bing · Yahoo · X，原生 Rust" width="820">
</p>

<h1 align="center">All_Crawler</h1>

<p align="center"><strong>三个搜索适配器。一个诚实的插件槽。零黑魔法 —— 现已原生 Rust。</strong></p>

<p align="center">
  <a href="https://github.com/kabishou11/All_Crawler/actions/workflows/tests.yml"><img src="https://github.com/kabishou11/All_Crawler/actions/workflows/tests.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache--2.0-blue.svg" alt="License: Apache-2.0"></a>
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/rust-1.88%2B-dea584.svg" alt="Rust 1.88+"></a>
  <a href="docs/mcp.md"><img src="https://img.shields.io/badge/MCP-stdio-d5472a.svg" alt="MCP stdio"></a>
  <a href="docs/development.md"><img src="https://img.shields.io/badge/tests-offline--first-2b5a86.svg" alt="离线优先测试"></a>
</p>

[English](README.md) · **简体中文**

All_Crawler 是一个小巧、快速的**原生 Rust** 工具箱（单个二进制），提供 **Bing** 与 **Yahoo** 的 HTML 搜索（通过 W3C
WebDriver 协议驱动 Chrome —— 无 Selenium、无 webdriver-manager）和**鉴权的 X（Twitter）**搜索，附带 CLI（`all-crawler`）、可嵌入的库
API、面向 Agent 的 stdio **MCP 服务器**，以及一个可选的**小红书插件槽**（运行任何会说小型 JSON 行协议的可执行程序）。

> **先说清楚范围。** 本仓库**不**搜索 Google、Yandex、YouTube、TikTok；**不**破解验证码、绕过反爬、隐藏
> WebDriver 或伪造指纹；**不**内置小红书爬虫、Spider_XHS 源码或签名 JS；没有网站、Web UI 或部署流程。
> 贡献前请先读 [范围与非目标](docs/scope-and-non-goals.md)。

---

## 60 秒离线体验

需要 Rust 1.88+（`rustup`）。以下操作不需要 API key、Chrome、chromedriver 和网络：

```sh
git clone https://github.com/kabishou11/All_Crawler.git
cd All_Crawler
cargo build

cargo run -- demo                    # 解析内置夹具（Bing + Yahoo + X）
cargo run -- demo --platform x --format json
cargo run -- doctor                  # Chrome / chromedriver / 凭据就绪检查
cargo run -- search bing "apache license" --dry-run --limit 2
cargo run -- adapters --json
cargo run -- batch bing "apache license" "bsd license" --dry-run --format json
```

`demo` 解析编译进二进制的夹具，绝不联网：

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

`--dry-run` 只打印将要请求的 URL / API 端点，不建立任何 socket、不启动浏览器。`doctor` 永远不输出明文密钥。

## 内置适配器

| 适配器 | 工作方式 | 鉴权 | 限制 / 行为 |
| --- | --- | --- | --- |
| `bing` | 通过 chromedriver 的 **W3C WebDriver** 协议驱动 Chrome（内置客户端，无 Selenium），解析 Bing 自然结果 | 无 | 每个 region 最多 `max_pages`（默认 3）页，每页 10 条；遇到无结果标记即停止；解包 `bing.com/ck/a` 重定向；遇到人机校验页即停止 |
| `yahoo` | 同一 WebDriver 路径，解析 Yahoo 主结果 | 无 | 最多 `max_pages`（默认 3）页；过滤 sitelink；清洗被拆分的标题与面包屑 |
| `x` / `twitter` | 官方 X API v2 **或** Cookie 会话 GraphQL | 你自己的 bearer token **或** 从**自己**浏览器会话导出的 Cookie | API 模式把 `--since`/`--until` 映射为 `start_time`/`end_time`，跟随 `next_token` 翻页；429 报告重置时间；Cookie 模式单页 |
| `xhs` | **可选插件槽** —— 运行你提供的外部可执行程序 | 你自己的 Cookie（由插件定义） | 不内置爬虫、不内置签名资产；拒绝形似 Spider_XHS 的目录 |

公共 HTML 行为集中在一个分页循环里：确定性的计划 URL、ready-CSS 等待、无结果提前停止、URL 去重、limit 截断，以及可选的
**follow-links**（抓取每个结果页，把真实 `<title>` 写入 `metadata.page_title` 并附文本摘要）。

### 聚焦新增功能

- **`batch`** —— 一条命令跑多个查询，共享同一个 Chrome 会话；每行结果带 `metadata.query`，`--limit-total` 封顶总条数。
- **`fetch`** —— 通过适配器抓取单个 HTTP(S) 页面，返回标题与可见文本。
- **JSONL** —— `--format jsonl`（以及 `--out results.jsonl`）流式友好输出，与 `table`、`json`、`csv` 并列。
- **`init`** —— 生成带注释的起步 `config.yaml`（`--force` 覆盖）。
- **MCP 新工具** —— `batch_search` 与 `fetch_page` 加入 `search`、`list_adapters`、`show_config`、`doctor`。

## 安装

```sh
cargo install --path .        # 安装 `all-crawler` 二进制
```

也可以直接在仓库里用 `cargo run -- …`。真实 Bing/Yahoo 搜索还需要安装 Chrome/Chromium 以及版本匹配、位于 `PATH`
的 `chromedriver`（或在配置里设置 `browser.chrome_binary` / `browser.chromedriver`）；`all-crawler doctor`
会帮你检查。

```sh
cargo run -- init                   # 生成 config.yaml（已 gitignore）
cp .env.example .env                # 已 gitignore
all-crawler search bing "apache license" --dry-run --limit 5
```

## CLI 速览

```sh
all-crawler adapters [--json]
all-crawler search bing "open source" --limit 10 --region US
all-crawler search yahoo "open source" --limit 10 --language en --out output/yahoo.csv
all-crawler search x "from:python" --limit 20 --since 2026-01-01 --until 20260131
all-crawler batch bing --queries-file topics.txt --limit-total 50 --format jsonl
all-crawler fetch bing https://www.apache.org/licenses/LICENSE-2.0
all-crawler config [--json]          # 默认平铺 key/value 表格；密钥打码
all-crawler doctor [--json]          # 环境就绪检查；无密钥
all-crawler demo [--platform bing|yahoo|x|all] [--limit N] [--format table|json|csv|jsonl]
all-crawler init [--path config.yaml] [--force]
all-crawler mcp                      # stdio MCP 服务器
```

- `--config PATH` 与 `--version` 可放在子命令**之前或之后**；`--version` 精确输出 `0.2.0`，缺少必需子命令参数时也会直接输出版本。
- 退出码：`0` 成功/帮助，`1` 运行时失败（网络、鉴权、Chrome、插件），`2` 用法/配置错误。
- `--format` 支持 `table`、`json`、`csv`、`jsonl`（search/batch/demo）；`--out PATH` 写文件（显式
  `--format json`/`csv`/`jsonl` 优先于 `.csv`/`.jsonl` 后缀识别；CSV 为带 BOM 的 UTF-8）并打印路径。
- `search` 选项：`--limit`（1–1000）、`--region`、`--language`、`--since`、`--until`、`--dry-run`、
  `--follow-links`、`--format`、`--out`。
- `batch` 额外支持 `QUERY...`、`--queries-file`（每行一个查询，`#` 注释）与 `--limit-total`。

完整参考：[docs/cli.md](docs/cli.md)。

## 库 API

CLI 的每件事都是 [`Toolkit`](docs/architecture.md) 上的一个库调用：

```rust
use all_crawler::{SearchQuery, Toolkit};

fn main() -> Result<(), all_crawler::CrawlError> {
    let toolkit = Toolkit::from_path(None)?;               // ./config.yaml + .env（如存在）
    let query = SearchQuery::new("apache license", 5)?
        .region("US")
        .dry_run(true);
    for result in toolkit.search("bing", &query)? {
        println!("[{}] {} — {}", result.platform, result.title, result.url);
    }
    Ok(())
}
```

适配器、WebDriver 客户端、配置加载/打码、输出与 MCP 服务器全部是公开模块 —— 注入你自己的
[`PageFetcher`](docs/architecture.md) 或 HTTP 传输即可做完全离线的测试。

## 配置

优先级：内置默认值 → 工作目录的 `.env`（永不覆盖已有环境变量）→ 配置文件（`--config` / `ALL_CRAWLER_CONFIG` /
`./config.yaml`）→ `${VAR}` / `${VAR:-default}` 展开。**`config.example.yaml` 只是模板，永远不会被自动加载。**

```yaml
# config.yaml（已 gitignore）
x:
  mode: api                                   # 或: cookie
  bearer_token: "${ALL_CRAWLER_X_BEARER_TOKEN}"
bing:
  max_pages: 3
  regions: ["US"]
  follow_links: false
browser:
  headless: true
  no_sandbox: false                           # 只在一次性容器里才考虑开启
```

```dotenv
# .env（已 gitignore）
ALL_CRAWLER_X_BEARER_TOKEN=你自己的开发者门户bearer
```

每个键都会被校验，出错时指名道姓；`all-crawler config` 显示解析后的值，所有 token/cookie 均打码（`ab***yz`）。`.env`
解析器支持 `export KEY=VALUE`、引号、行内注释和 UTF-8 BOM。环境变量只有在 YAML 里写了 `${...}` 占位符的地方才会生效
—— 复制 `config.example.yaml` 为 `config.yaml`，或显式传入。

全部键、范围与打码规则见 [docs/configuration.md](docs/configuration.md)。

## X（Twitter）：两种官方模式

**API 模式（默认）。** 在 X 开发者门户创建自己的应用，复制 bearer token 放进 `.env`/配置。适配器调用文档化的
`/2/tweets/search/recent` 端点，把 `--since`/`--until` 映射为 `start_time`/`end_time`，按 `next_token` 翻页到
`--limit`，并在 429 时报告重置窗口。

**Cookie 模式。** 从**你自己已登录的会话**导出 Cookie（`auth_token` + `ct0`），并复制同一会话 DevTools 里的 web
bearer。适配器只调用一个文档化 GraphQL 端点。GraphQL query id 会轮换，调用开始失败时从你自己的 DevTools 更新
`x.search_query_id`。永远不要用别人的 Cookie。

本仓库不内置、不硬编码任何 token、Cookie 或账号。401/403 → 鉴权错误（退出码 `1`）。

## 小红书：自带插件

`xhs` 是一个槽位，不是爬虫。把 `xhs.plugin_command` 指向任何可执行程序（Rust、Python、shell 皆可），它从 stdin 读一行
JSON 请求、向 stdout 写一行 JSON 响应即可：

```yaml
xhs:
  plugin_command: ["target/release/examples/xhs_local_plugin"]
  cookie: "${ALL_CRAWLER_XHS_COOKIE}"
```

请求：`{"action":"search","query":{...}}` 与 `{"action":"fetch","url":"..."}`；你的 cookie 通过
`ALL_CRAWLER_XHS_COOKIE` 环境变量传给插件。参考实现见
[`examples/xhs_local_plugin.rs`](examples/xhs_local_plugin.rs)，契约见 [docs/xhs-plugin.md](docs/xhs-plugin.md)。
形似 Spider_XHS 的目录会被拒绝并说明原因。

## MCP 服务器（面向 Agent）

`all-crawler mcp` 在 stdio 上讲 JSON-RPC 2.0 / MCP `2024-11-05`：`initialize`、`ping`、`tools/list`、
`tools/call`。工具：`list_adapters`、`search`、`batch_search`、`fetch_page`、`show_config`（打码）、`doctor`。
工具失败以 `isError` 结果返回，绝不带堆栈。详见 [docs/mcp.md](docs/mcp.md) 与
[`examples/mcp-stdio.json`](examples/mcp-stdio.json)。

## 测试、CI 与质量

- **离线优先**：140 个测试（单元、集成与一个 doctest）全部离线运行（夹具通过 `include_str!` 内嵌）。真实网络测试需显式开启：
  `ALL_CRAWLER_LIVE=1 cargo test --test live -- --ignored`。
- **CI**（GitHub Actions）：`cargo fmt --check`、`clippy -D warnings`、`rustdoc -D warnings`、stable 与 MSRV 双档测试、
  release 构建 + 二进制冒烟（`--version`、`adapters --json`、`doctor --json`、`demo --format json`、dry-run 搜索、MCP ping）。没有部署步骤。
- **策略守卫即测试**：禁止 XHS 签名资产、禁止 stealth/CDP 字符串、live 测试保持显式开启。

```sh
make test       # cargo test
make lint       # cargo fmt --check + clippy -D warnings + rustdoc -D warnings
make demo       # 离线解析演示
make doctor     # 环境就绪检查
```

## 文档

| 文档 | 内容 |
| --- | --- |
| [docs/scope-and-non-goals.md](docs/scope-and-non-goals.md) | 做什么、永不做什么（先读） |
| [docs/cli.md](docs/cli.md) | 全部命令、参数、格式与退出码 |
| [docs/configuration.md](docs/configuration.md) | 配置优先级、全部键的默认值/校验、dotenv 规则、打码 |
| [docs/adapters.md](docs/adapters.md) | Bing/Yahoo/X 行为、分页、follow-links、X 鉴权模式、插件槽 |
| [docs/architecture.md](docs/architecture.md) | crate 结构图、请求流、错误模型、WebDriver 客户端、设计决策 |
| [docs/mcp.md](docs/mcp.md) | stdio MCP 服务器：协议、工具、错误、宿主配置 |
| [docs/xhs-plugin.md](docs/xhs-plugin.md) | 可选小红书插件契约与拒绝规则 |
| [docs/security.md](docs/security.md) | 信任边界、凭据处理、浏览器/插件/网络安全 |
| [docs/troubleshooting.md](docs/troubleshooting.md) | 常见故障与修复（Chrome、配置、X、MCP、demo） |
| [docs/development.md](docs/development.md) | 环境搭建、测试、CI、打包、发布清单 |
| [docs/learning-guide.zh-CN.md](docs/learning-guide.zh-CN.md) | 中文学习指南：代码导览、设计要点与离线练习 |

## 许可证

Apache-2.0（见 [LICENSE](LICENSE) 与 [NOTICE](NOTICE)）。Cookie 会话 GraphQL 解析改编自
caolvchong-top/twitter_download（MIT）—— 见 [licenses/](licenses/)。
