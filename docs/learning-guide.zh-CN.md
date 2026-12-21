# 学习指南：把这个仓库当成 Python 工程练习场

> 这份指南写给想通过读代码、改代码来学习 Python 工程实践的人。所有练习都可以**离线**完成：不需要真实账号、
> API Key、Chrome，也不会访问任何网站。请先读 [scope-and-non-goals.md](scope-and-non-goals.md)，不要给仓库加
> 超出边界的平台或反爬功能。

## 1. 这个仓库是什么、不是什么

**是**：一个可安装的 Python 包（`all_crawler`），把三件事做得比较完整：

- 用 Selenium 打开 Bing / Yahoo 搜索结果页，并用纯函数解析 HTML；
- 用官方 API v2 或**你自己**的登录 Cookie 查询 X（Twitter）；
- 通过 CLI 和 stdio MCP 两种入口把能力交给人或 AI Agent。

**不是**：通用爬虫合集、反爬绕过工具、网站或 Web UI。小红书（`xhs`）只保留一个可选插件槽位，不包含任何爬虫源码、
签名脚本或 `Spider_XHS` 代码。

建议先读 [architecture.md](architecture.md) 和 [scope-and-non-goals.md](scope-and-non-goals.md)，再看代码。

## 2. 目录导览

| 路径 | 看什么 |
| --- | --- |
| `all_crawler/models.py` | `SearchQuery`、`SearchResult`、`PageContent`；`SearchQuery.__post_init__` 的输入校验 |
| `all_crawler/exceptions.py` | 统一异常层级 `AllCrawlerError` 及子类 |
| `all_crawler/config.py` | 配置 dataclass、YAML 校验、dotenv 解析、`${VAR}` 展开、`public_view` 脱敏 |
| `all_crawler/adapters/base.py` | `Adapter` 协议、URL 校验、`PaginatedSearchAdapter` 分页模板方法 |
| `all_crawler/adapters/bing.py` / `yahoo.py` | 纯解析函数 + 很薄的子类；看“纯函数与 I/O 分离” |
| `all_crawler/adapters/x_twitter.py` | API/ Cookie 两种模式、日期归一化、`next_token` 分页、错误映射 |
| `all_crawler/adapters/xhs.py` | 插件加载契约与 Spider_XHS 目录拒绝逻辑 |
| `all_crawler/browser.py` | `PageFetcher` 协议、`SeleniumFetcher` 上下文管理、Chrome 选项与安全默认值 |
| `all_crawler/text.py` | 标题提取、页面正文清洗、面包屑/站点名裁剪、人机校验识别 |
| `all_crawler/toolkit.py` / `registry.py` | 统一门面与适配器注册、别名解析 |
| `all_crawler/cli.py` / `output.py` / `compat.py` | 参数解析、退出码、输出格式、旧脚本兼容层 |
| `all_crawler/doctor.py` / `demo.py` | 环境诊断（不输出密钥）与离线 fixture 演示 |
| `all_crawler/mcp_server.py` | JSON-RPC 2.0 / MCP 协议处理、帧解析、可注入的 `run_stdio` |
| `all_crawler/data/` | 随包分发的离线演示 HTML/JSON 样例 |
| `tests/` | 全部离线测试；`tests/support.py` 是测试替身，`tests/test_policy.py` 是边界守卫 |

## 3. 推荐阅读路线（从易到难）

1. `exceptions.py` → `models.py`：先理解数据结构和校验。注意 `SearchQuery` 不允许空白查询、`limit` 必须是
   `1..1000` 的整数（拒绝 `bool`）。
2. `adapters/bing.py` 的 `parse_bing_html`、`_decode_bing_u_param`、`unwrap_bing_href`：都是纯函数，配合
   `tests/fixtures/bing_*.html` 阅读。
3. `adapters/yahoo.py` 的 `is_yahoo_sitelink`、`text.py` 的 `title_from_link`：理解为什么标题会被裁剪。
4. `adapters/base.py`：重点看 `PaginatedSearchAdapter.search` 的模板流程，以及 `dedupe_and_limit`、
   `attach_page_text`。
5. `browser.py`：`PageFetcher` 协议如何让适配器不依赖真实 Chrome；`chrome_options` 如何做到默认不传
   `--no-sandbox`、不传 stealth 参数。
6. `config.py`：对比 `_parse_dotenv_line`、`expand_env_value`、`_as_bool/_as_int/_as_float`、`public_view`。
7. `adapters/x_twitter.py`：看 `format_time_bound`、`httpx.MockTransport` 测试（`tests/test_x_more.py`）、以及
   `_rate_limit_message` 如何从 `x-rate-limit-reset` 生成 UTC 时间。
8. `mcp_server.py`：先看 `McpServer.handle` 的分支，再看 `_read_message` / `run_stdio` 的帧协议。
9. `tests/test_policy.py`：理解项目如何用测试守住“不做反爬、不打包签名资产”的边界。

## 4. 关键设计点

### 4.1 依赖注入与可测试性

`PaginatedSearchAdapter.__init__(config, fetcher=None)` 接受任意实现了 `get(url, ready_css=None) -> str` 的对象。
生产环境用 `SeleniumFetcher`，测试里用 `tests/support.py` 的 `StaticFetcher` / `MappingFetcher`：

- 不需要浏览器即可测试分页、提前停止、去重、`limit`、follow-links；
- `dry_run=True` 时根本不打开 fetcher，保证 `--dry-run` 真正离线。

X 适配器同理：`XAdapter(config, client=None)` 允许注入 `httpx.Client(transport=httpx.MockTransport(...))`。
自己的请求逻辑（分页、错误处理）完全不依赖网络。

### 4.2 模板方法：`PaginatedSearchAdapter`

子类只实现：

- `planned_urls(query)`：确定性生成待访问 URL（也是 dry-run 的数据来源）；
- `parse_html(html)`：纯函数，把一页 HTML 变成 `list[SearchResult]`；
- `should_stop(html)`：可选，例如 Bing 的“无结果”标记；
- `follow_links_enabled()`：是否从配置开启 follow-links。

基类负责：打开 fetcher 上下文、等待 ready CSS、累加结果、提前停止、去重限流、必要时补抓结果页标题/正文。
想加第三方的站点解析练习，可以在**自己的 fork**里继承它，但不要给上游提超出范围的平台 PR。

### 4.3 配置：显式、可预测、失败要响

- 优先级：内置默认值 → 当前目录 `.env`（不覆盖已有环境变量）→ 配置文件（`--config` / `ALL_CRAWLER_CONFIG` /
  `./config.yaml`）→ `${VAR}` / `${VAR:-default}` 展开。`config.example.yaml` **不会**被自动加载。
- 每个字段经过类型/范围校验，错误信息带键名（如 `bing.max_pages must be <= 50`），CLI 统一以退出码 `2` 退出。
- 密钥脱敏集中在 `public_view()`：`config` 命令和 MCP `show_config` 共用它，`doctor` 只输出“存在/缺失”和路径。

### 4.4 错误与退出码

- 库层所有异常继承 `AllCrawlerError`；调用方可以只捕获一个基类。
- CLI 退出码：`0` 成功/帮助/版本，`1` 运行时失败（网络、认证、适配器、插件），`2` 用法/配置错误。
- MCP 协议错误用 JSON-RPC 错误码（`-32700`、`-32600`、`-32601`、`-32602`）；工具执行失败用正常响应加
  `result.isError = true`，不向客户端抛栈。
- 无 `id` 的 JSON-RPC 消息是通知，**绝不回复**。

### 4.5 安全默认值

- 只允许 `http`/`https` 抓取；`file:`、`javascript:` 等直接拒绝。
- Chrome 默认保留 sandbox；`browser.no_sandbox` 仅在用户显式配置时才加 `--no-sandbox`。
- 从不设置 stealth/隐藏 WebDriver 的参数；遇到明显人机校验页面直接抛 `FetchError` 停止。
- `load_xhs_plugin` 拒绝看起来像 Spider_XHS 的目录；插件以你的权限在进程内运行，因此只安装你信任的包装模块。

### 4.6 测试策略

- 解析器：最小 HTML/JSON fixture + 断言精确输出；
- 编排：`StaticFetcher` / `MappingFetcher` + 记录 URL/ready_css；
- 网络：`httpx.MockTransport` 模拟 200/401/403/429/500/坏 JSON/网络异常；
- 浏览器：假 driver/wait 对象，验证选项、等待、超时、退出清理；
- MCP：`BytesIO` 测 `Content-Length` 帧和换行 JSON，验证通知、错误码、完整循环；
- 策略守卫：`tests/test_policy.py` 防止 stealth 参数和签名资产回流。

## 5. 离线动手练习

先准备环境：

```sh
uv sync --extra dev --extra browser
uv run pytest
uv run all-crawler demo
```

### 练习 1：观察分页与去重

读 `tests/test_adapters_more.py::test_bing_pagination_walks_pages_until_limit`。用 `StaticFetcher` 传入同一份
`bing_results.html`，把 `limit` 改成 5 和 25，观察访问的 URL 数量为什么不同；再解释 `dedupe_and_limit` 的作用。

### 练习 2：给纯解析器加一个 fixture 测试

在 `tests/fixtures/` 新建一个极简 Bing 或 Yahoo HTML（不要复制真实页面里的个人信息），在 `tests/test_bing_parser.py`
或 `tests/test_yahoo_parser.py` 写测试，覆盖一个边缘情况（例如 `ck/a` 重定向、空标题、站内链接、sitelink）。
运行 `uv run pytest tests/test_bing_parser.py -q`。

### 练习 3：给 429 错误写 MockTransport 测试

参考 `tests/test_x_more.py::test_api_rate_limit_includes_reset_time`。给 `httpx.Response(429, headers={"x-rate-limit-reset": ...})`
换一个时间戳，断言错误信息中的 UTC 时间；再测试没有该响应头时错误信息仍包含 `rate limit exceeded`。

### 练习 4：扩展配置校验

`config.py` 的 `_as_int` 已经拒绝浮点与布尔值，`_clean_optional` 拒绝列表/字典。请为它们继续补边界测试（例如
`window_width: 199`、`x.mode: "scrape"`、`bing.regions: [""]`），断言抛出 `ConfigError` 且错误信息包含键名。再想想：
为什么 `_as_bool` 要拒绝 `"maybe"` 而不是静默当作 `False`？

### 练习 5：用 `run_stdio` 测试 MCP

在 `tests/test_mcp_more.py` 里用 `BytesIO` 构造一段输入：一条 `initialize`（带 `id`）、一条通知（不带 `id`）、一条
非法 JSON、一条 `ping`。调用 `run_stdio(server=..., stdin=..., stdout=...)`，用 `_read_message` 解析输出，验证
通知没有回复、解析错误码是 `-32700`。

### 练习 6：写一个自己的 XHS 包装模块（不上传上游）

把 `examples/xhs_local_plugin.py` 复制到仓库外的目录，实现一个只用打印/模拟数据的 `search()`；用
`ALL_CRAWLER_XHS_PLUGIN_MODULE`、`ALL_CRAWLER_XHS_PLUGIN_PATH` 和 `all-crawler search xhs "topic" --dry-run`
观察插件如何被加载。注意：不要使用任何签名脚本、逆向接口或他人的 Cookie。

### 练习 7：阅读守卫测试

打开 `tests/test_policy.py`，尝试在本地临时给 `chrome_options` 加上一个 stealth 参数，运行
`uv run pytest tests/test_policy.py`，观察测试如何拦截；随后撤销改动。理解“用测试固化价值观”的做法。

## 6. 常用命令

```sh
make lint        # ruff
make test        # 离线 pytest
make cov         # 覆盖率门槛 >= 90%
make demo        # 离线解析演示
make doctor      # 环境体检（不输出密钥）
make build       # 构建 wheel + sdist
uv build         # 直接构建
```

## 7. 边界与伦理（请牢记）

- 只用你**有权访问**的系统和数据；遵守目标网站的服务条款与当地法律。
- 不添加 Google / Yandex / YouTube / TikTok 适配器，不做验证码破解、反爬绕过、WebDriver 隐藏、指纹伪造。
- 不打包小红书爬虫、`Spider_XHS` 源码或签名 JS；`xhs` 只是用户自备包装模块的槽位。
- 不把真实令牌、Cookie、`.env`、`config.yaml` 提交到仓库，也不粘贴到 issue/PR。
- 不为这个仓库增加网站、Web UI、托管服务或部署流程——它就是一个本地 CLI/库。

## 8. 小词典

| 术语 | 含义 |
| --- | --- |
| 适配器（Adapter） | 实现 `search(query)`（可选 `fetch(url)`）的平台模块 |
| `PageFetcher` | 抓取单页 HTML 的协议；生产用 Selenium，测试用假对象 |
| dry-run | 只生成计划 URL/参数，不发起任何网络/浏览器请求 |
| follow-links | 对搜索结果逐条打开目标页，补充 `<title>` 与正文摘要 |
| MCP | Model Context Protocol；这里通过 stdio 的 JSON-RPC 2.0 暴露工具 |
| `public_view` | 带密钥脱敏的配置视图，供 `config` 与 MCP `show_config` 使用 |
| 通知（Notification） | 没有 `id` 的 JSON-RPC 消息，服务器不回复 |
