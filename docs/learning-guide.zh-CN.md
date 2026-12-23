# 学习指南：把这个仓库当成 Rust 工程练习场

> 这份指南写给想通过读代码、改代码来学习 Rust 工程实践的人。所有练习都可以**离线**完成：不需要真实账号、
> API Key、Chrome、chromedriver，也不会访问任何网站。请先读 [scope-and-non-goals.md](scope-and-non-goals.md)，
> 不要给仓库加超出边界的平台或反爬功能。

## 1. 这个仓库是什么、不是什么

**是**：一个原生 Rust crate（`all-crawler` 二进制 + `all_crawler` 库），把三件事做得比较完整：

- 通过 chromedriver 的 W3C WebDriver 协议驱动 Chrome 打开 Bing / Yahoo 搜索结果页，并用纯函数解析 HTML；
- 用官方 API v2 或**你自己**的登录 Cookie 查询 X（Twitter）；
- 通过 CLI 和 stdio MCP 两种入口把能力交给人或 AI Agent。

**不是**：通用爬虫合集、反爬绕过工具、网站或 Web UI。小红书（`xhs`）只保留一个可选插件槽位（外部可执行程序 +
JSON 行协议），不包含任何爬虫源码、签名脚本或 `Spider_XHS` 代码。

建议先读 [architecture.md](architecture.md) 和 [scope-and-non-goals.md](scope-and-non-goals.md)，再看代码。

## 2. 目录导览

| 路径 | 看什么 |
| --- | --- |
| `src/models.rs` | `SearchQuery`（校验 + builder）、`SearchResult`、`PageContent`；serde 共享的数据形状 |
| `src/error.rs` | `CrawlError` 六类错误与 `exit_code()` 的 1/2 映射 |
| `src/config.rs` | 配置结构体、YAML 校验、dotenv 解析、`${VAR}` 展开、`public_view` 脱敏 |
| `src/adapters/base.rs` | `Adapter` trait、URL 校验、`execute_paginated` 分页模板 |
| `src/adapters/bing.rs` / `yahoo.rs` | 纯解析函数 + 很薄的适配器；看"纯函数与 I/O 分离" |
| `src/adapters/x_twitter.rs` | API/Cookie 两种模式、日期归一化、`next_token` 分页、可注入的 `HttpClient` |
| `src/adapters/xhs.rs` | 插件解析（Spider_XHS 拒绝）与子进程 JSON 行协议 |
| `src/browser.rs` | `PageFetcher` trait、手写 W3C WebDriver 客户端、Chrome 参数与安全默认值 |
| `src/text.rs` | 标题提取、页面正文清洗、面包屑/站点名裁剪、人机校验识别 |
| `src/toolkit.rs` / `registry.rs` | 统一门面（含 `batch_search`）与适配器注册、别名解析 |
| `src/cli.rs` / `output.rs` | clap 参数解析、退出码、table/json/csv/jsonl 输出与文件写入 |
| `src/doctor.rs` / `demo.rs` | 环境诊断（不输出密钥）与 `include_str!` 内嵌夹具的离线演示 |
| `src/mcp.rs` | JSON-RPC 2.0 / MCP 协议处理、帧解析、可注入的 `run_stdio_with` |
| `fixtures/demo/` | 编译进二进制的离线演示 HTML/JSON 样例 |
| `tests/` | 全部离线集成测试；`tests/common/mod.rs` 是测试替身，`tests/policy.rs` 是边界守卫 |

## 3. 推荐阅读路线（从易到难）

1. `error.rs` → `models.rs`：先理解错误分类与数据结构。注意 `SearchQuery` 不允许空白查询、`limit` 必须是
   `1..=1000`（用 builder 方法挂 region/language/dates/flags）。
2. `adapters/bing.rs` 的 `parse_bing_html`、`decode_bing_u_param`、`unwrap_bing_href`：都是纯函数，配合
   `tests/fixtures/bing_*.html` 阅读。
3. `adapters/yahoo.rs` 的 `is_yahoo_sitelink`、`text.rs` 的 `title_from_link`：理解为什么标题会被裁剪。
4. `adapters/base.rs`：重点看 `execute_paginated` 的模板流程，以及 `dedupe_and_limit`、`attach_page_text`。
5. `browser.rs`：`PageFetcher` trait 如何让适配器不依赖真实 Chrome；手写 WebDriver 客户端如何启动
   chromedriver、创建会话、等待 ready CSS、在 `Drop` 里清理；`chrome_arguments` 如何做到默认不传
   `--no-sandbox`、不传 stealth 参数。
6. `config.rs`：对比 `parse_dotenv_line`、`expand_env_value`、`as_bool`/`as_int`、`public_view`。
7. `adapters/x_twitter.rs`：看 `format_time_bound`、MockClient 测试（`tests/x_adapter.rs`）、以及
   `rate_limit_message` 如何从 `x-rate-limit-reset` 生成 UTC 时间。
8. `mcp.rs`：先看 `McpServer::handle` 的分支，再看 `read_message` / `run_stdio_with` 的帧协议。
9. `tests/policy.rs`：理解项目如何用测试守住"不做反爬、不打包签名资产"的边界。

## 4. 关键设计点

### 4.1 依赖注入与可测试性

`Adapter::search(query, fetcher: Option<Arc<dyn PageFetcher>>)` 接受任意实现了
`get(url, ready_css) -> Result<String, CrawlError>` 的对象。生产环境用 `ChromePageFetcher`，测试里用
`tests/common/mod.rs` 的 `StaticFetcher` / `MappingFetcher`：

- 不需要浏览器即可测试分页、提前停止、去重、`limit`、follow-links；
- `query.dry_run = true` 时根本不打开 fetcher，保证 `--dry-run` 真正离线。

X 适配器同理：`XAdapter::with_client(config, client)` 允许注入任意 `HttpClient`（`tests/x_adapter.rs` 的
`MockClient` 会记录请求并返回构造好的响应）。自己的请求逻辑（分页、错误处理）完全不依赖网络。

### 4.2 模板函数：`execute_paginated`

调用方只提供：

- `planned_urls(query)`：确定性生成待访问 URL（也是 dry-run 的数据来源）；
- `parse_html(html)`：纯函数，把一页 HTML 变成 `Vec<SearchResult>`；
- `should_stop(html)`：可选，例如 Bing 的"无结果"标记；
- `ready_css`：等待页面就绪的选择器；
- `follow_links` 开关。

基函数负责：打开 fetcher、等待 ready CSS、累加结果、提前停止、去重限流、必要时补抓结果页标题/正文。想加第三方
站点的解析练习，可以在**自己的 fork**里实现 `Adapter` trait，但不要给上游提超出范围的平台 PR。

### 4.3 配置：显式、可预测、失败要响

- 优先级：内置默认值 → 当前目录 `.env`（不覆盖已有环境变量）→ 配置文件（`--config` / `ALL_CRAWLER_CONFIG` /
  `./config.yaml`）→ `${VAR}` / `${VAR:-default}` 展开。`config.example.yaml` **不会**被自动加载。
- 每个字段经过类型/范围校验，错误信息带键名（如 `bing.max_pages must be <= 50`），CLI 统一以退出码 `2` 退出。
- 密钥脱敏集中在 `public_view`：`config` 命令和 MCP `show_config` 共用它，`doctor` 只输出"存在/缺失"和路径。

### 4.4 错误与退出码

- 库层所有失败都是 `CrawlError`，带 `kind()`（机器名）与 `exit_code()`（CLI 映射）。
- CLI 退出码：`0` 成功/帮助/版本，`1` 运行时失败（网络、认证、适配器、插件），`2` 用法/配置错误。
- MCP 协议错误用 JSON-RPC 错误码（`-32700`、`-32600`、`-32601`、`-32602`）；工具执行失败用正常响应加
  `result.isError = true`，不向客户端抛栈。
- 无 `id` 的 JSON-RPC 消息是通知，**绝不回复**。

### 4.5 安全默认值

- 只允许 `http`/`https` 抓取；`file:`、`javascript:` 等直接拒绝。
- Chrome 默认保留 sandbox；`browser.no_sandbox` 仅在用户显式配置时才加 `--no-sandbox`。
- 从不设置 stealth/隐藏 WebDriver 的参数；遇到明显人机校验页面直接抛 Fetch 错误停止。
- `resolve_plugin` 拒绝看起来像 Spider_XHS 的目录；插件以你的权限作为**子进程**运行，因此只指向你信任的程序。
- XHS 插件的 stdout 被严格当作 JSON 解析，错误尾巴截断后作为文本引用，绝不执行。

### 4.6 测试策略

- 解析器：最小 HTML/JSON fixture + 断言精确输出；
- 编排：`StaticFetcher` / `MappingFetcher` + 记录 URL/ready_css；
- 网络：`MockClient` 模拟 200/401/403/429/500/坏 JSON/网络异常；
- CLI：`cli::run_with` 注入 `Vec<u8>` 捕获 stdout/stderr，断言退出码与输出；
- MCP：`Cursor<Vec<u8>>` 测 `Content-Length` 帧和换行 JSON，验证通知、错误码、完整循环；
- 插件：向临时目录写真实的 `/bin/sh` 脚本，走真正的子进程协议；
- 策略守卫：`tests/policy.rs` 防止 stealth 参数和签名资产回流。

## 5. 离线动手练习

先准备环境：

```sh
cargo build
cargo test
cargo run -- demo
```

### 练习 1：观察分页与去重

读 `tests/bing_parser.rs` 的 `bing_pagination_walks_pages_until_limit`。用 `StaticFetcher` 传入同一份
`bing_results.html`，把 `limit` 改成 5 和 25，观察访问的 URL 数量为什么不同；再解释 `dedupe_and_limit` 的作用。

### 练习 2：给纯解析器加一个 fixture 测试

在 `tests/fixtures/` 新建一个极简 Bing 或 Yahoo HTML（不要复制真实页面里的个人信息），在 `tests/bing_parser.rs`
或 `tests/yahoo_parser.rs` 写测试，覆盖一个边缘情况（例如 `ck/a` 重定向、空标题、站内链接、sitelink）。
运行 `cargo test --test bing_parser`。

### 练习 3：给 429 错误写 MockClient 测试

参考 `tests/x_adapter.rs` 的 `api_rate_limit_includes_reset_time`。给响应换一个 `x-rate-limit-reset` 时间戳，
断言错误信息中的 UTC 时间；再测试没有该响应头时错误信息仍包含 `rate limit exceeded`。

### 练习 4：扩展配置校验

`config.rs` 的 `as_int` 已拒绝浮点与布尔值，`clean_optional` 拒绝列表/字典。请为它们继续补边界测试（例如
`window_width: 199`、`x.mode: "scrape"`、`bing.regions: [""]`），断言错误信息包含键名。再想想：为什么
`as_bool` 要拒绝 `"maybe"` 而不是静默当作 `false`？

### 练习 5：用 `run_stdio_with` 测试 MCP

在 `src/mcp.rs` 的测试里用 `Cursor<Vec<u8>>` 构造输入：一条 `initialize`（带 `id`）、一条通知（不带 `id`）、
一条非法 JSON、一条 `ping`。调用 `run_stdio_with(&server, input, output)`，再用 `read_message` 解析输出，
验证通知没有回复、解析错误码是 `-32700`。

### 练习 6：写一个自己的 XHS 插件（不上传上游）

把 `examples/xhs_local_plugin.rs` 复制到仓库外实现（或直接用任何语言写个脚本）：读 stdin 一行 JSON，回 stdout
一行 JSON。用 `xhs.plugin_command` 指向它，跑 `all-crawler search xhs "topic" --dry-run` 与真实调用，观察协议。
注意：不要使用任何签名脚本、逆向接口或他人的 Cookie。

### 练习 7：阅读守卫测试

打开 `tests/policy.rs`，尝试在本地临时给 `chrome_arguments` 加上一个 stealth 参数，运行
`cargo test --test policy`，观察测试如何拦截；随后撤销改动。理解"用测试固化价值观"的做法。

### 练习 8：体验 batch 与 fetch

读 `tests/adapters.rs` 的 `batch_search_shares_one_fetcher_and_tags_queries`：两个查询为什么只访问两个 SERP URL？
再给 `MappingFetcher` 加一页结果，观察 `limit_total` 如何截断组合输出。最后跑 `all-crawler fetch bing <url>`，
对照 `fetch_page` 理解标题/正文提取。

## 6. 常用命令

```sh
make lint        # cargo fmt --check + clippy -D warnings + rustdoc -D warnings
make fmt         # cargo fmt
make test        # 离线 cargo test
make demo        # 离线解析演示
make doctor      # 环境体检（不输出密钥）
make build       # release 构建
make assets      # 从 SVG 重新渲染 PNG（resvg）
```

## 7. 边界与伦理（请牢记）

- 只用你**有权访问**的系统和数据；遵守目标网站的服务条款与当地法律。
- 不添加 Google / Yandex / YouTube / TikTok 适配器，不做验证码破解、反爬绕过、WebDriver 隐藏、指纹伪造。
- 不打包小红书爬虫、`Spider_XHS` 源码或签名 JS；`xhs` 只是用户自备外部可执行程序的槽位。
- 不把真实令牌、Cookie、`.env`、`config.yaml` 提交到仓库，也不粘贴到 issue/PR。
- 不为这个仓库增加网站、Web UI、托管服务或部署流程——它就是一个本地 CLI/库。

## 8. 小词典

| 术语 | 含义 |
| --- | --- |
| 适配器（`Adapter` trait） | 实现 `search`（可选 `fetch`）的平台模块 |
| `PageFetcher` | 抓取单页 HTML 的 trait；生产用 `ChromePageFetcher`（W3C WebDriver），测试用假对象 |
| `HttpClient` | X 适配器的 HTTP 传输 trait；生产用 reqwest（rustls），测试用 `MockClient` |
| dry-run | 只生成计划 URL/参数，不发起任何网络/浏览器请求 |
| follow-links | 对搜索结果逐条打开目标页，补充 `<title>` 与正文摘要 |
| MCP | Model Context Protocol；这里通过 stdio 的 JSON-RPC 2.0 暴露工具 |
| `public_view` | 带密钥脱敏的配置视图，供 `config` 与 MCP `show_config` 使用 |
| 通知（Notification） | 没有 `id` 的 JSON-RPC 消息，服务器不回复 |
| JSONL | 每行一个 JSON 对象的输出格式（`--format jsonl` / `--out *.jsonl`） |
