# Xiaohongshu optional plugin

All_Crawler does **not** include a Xiaohongshu crawler.

It does not copy [Spider_XHS](https://github.com/cv-cat/Spider_XHS) or the owner's fork, and it will not import a
checkout that looks like that project (signature JS under `static/`, `apis/xhs_pc_apis.py`, `xhs_utils/xhs_util.py`,
and similar). Those trees have no license file, and this toolkit will not ship login bypass, signature cracking, or
creator-platform upload scripts.

What it *does* provide is a narrow, explicit **plugin slot**: if you already have code you are allowed to run, you
can wire it in as a wrapper module without modifying All_Crawler.

## What you can do

1. Export cookies from **your own** logged-in Xiaohongshu session and keep them in `.env`
   (`ALL_CRAWLER_XHS_COOKIE`) or `config.yaml` (`xhs.cookie`). Never commit them.
2. Write a wrapper module that talks to an API or local tool **you** are allowed to run. A template is
   [`examples/xhs_local_plugin.py`](../examples/xhs_local_plugin.py).
3. Expose `create_adapter(config)` that returns an object with:
   - `search(query: SearchQuery) -> list[SearchResult]` (required);
   - `fetch(url: str) -> PageContent | None` (optional but recommended).
4. Point All_Crawler at that wrapper via config or environment variables.

## Contract

```python
# my_xhs_wrapper.py — code you own and are allowed to run
from all_crawler.models import PageContent, SearchQuery, SearchResult


class MyAdapter:
    name = "xhs"

    def __init__(self, config):
        self.config = config  # has .xhs.cookie and the rest of AppConfig

    def search(self, query: SearchQuery) -> list[SearchResult]:
        if query.dry_run:
            return [
                SearchResult(
                    platform="xhs",
                    title="[dry-run] my XHS client",
                    url="https://www.xiaohongshu.com/",
                    snippet="Would call my own authorized client.",
                    metadata={"cookie_present": bool(self.config.xhs.cookie)},
                )
            ]
        ...  # your code; return SearchResult objects, respect query.limit

    def fetch(self, url: str) -> PageContent | None:
        ...  # optional


def create_adapter(config):
    return MyAdapter(config)
```

The loader (`all_crawler/adapters/xhs.py`) behaves as follows:

- If `xhs.enabled`, `xhs.plugin_module`, and `xhs.plugin_path` are all unset/false → no plugin (`None`).
- If `plugin_path` is set and exists and contains any Spider_XHS marker
  (`static/xhs_xray.js`, `apis/xhs_pc_apis.py`, `xhs_utils/xhs_util.py`) → raises `PluginNotConfigured` mentioning
  `Spider_XHS` and refusing to import the tree.
- If `enabled` is true but no `plugin_module` is set → raises `PluginNotConfigured` with setup help.
- Otherwise it prepends `plugin_path` (if any) to `sys.path`, imports `plugin_module`, and calls `create_adapter(config)`.
  Import errors, a missing factory, or an object without callable `search` raise `PluginNotConfigured`.
- The plugin runs **in-process** with your user permissions. The marker check is a best-effort refusal, not a
  sandbox — only install wrappers you trust.

## Configuration

```yaml
xhs:
  enabled: true
  plugin_module: my_xhs_wrapper
  plugin_path: /home/you/src/my-xhs-wrapper
  cookie: "${ALL_CRAWLER_XHS_COOKIE}"
```

Or via `.env` (values only reach the config if the YAML uses `${...}` placeholders; `config.example.yaml` already
does):

```dotenv
ALL_CRAWLER_XHS_PLUGIN_MODULE=xhs_local_plugin
ALL_CRAWLER_XHS_PLUGIN_PATH=/home/you/src/my-xhs-wrapper
ALL_CRAWLER_XHS_COOKIE=your_own_cookie_string
```

Try the bundled template wrapper outside this repository:

```sh
export ALL_CRAWLER_XHS_PLUGIN_MODULE=xhs_local_plugin
export ALL_CRAWLER_XHS_PLUGIN_PATH="$HOME/src/my-xhs-wrapper"
cp examples/xhs_local_plugin.py "$ALL_CRAWLER_XHS_PLUGIN_PATH/"
all-crawler search xhs "topic" --dry-run
```

The template returns a dry-run placeholder and raises `PluginNotConfigured` for live calls until you implement
`search()`.

## Behavior when unconfigured

- `all-crawler search xhs "topic" --dry-run` with no plugin configured (`enabled: false`, no module/path) returns
  one explanatory placeholder with `metadata.configured: false` and exits `0`.
- `all-crawler search xhs "topic"` (live) with no plugin configured exits `1` with setup instructions.
- `all-crawler doctor` reports `xhs` readiness as `optional plugin not configured (Xiaohongshu is not bundled)` or
  `optional plugin module configured: <name>` — never cookies.
- If `xhs.enabled: true` but no `plugin_module` is set, even `--dry-run` raises `PluginNotConfigured`.

## What this project will not do

- Scrape competitor notes, rewrite them, and auto-publish.
- Bundle `xhs_xray.js`, creator `sign` scripts, or `.env` files from other repos.
- Pretend Xiaohongshu support is built in when the plugin is missing.
- Act as your plugin's security review or license compliance check — that responsibility is yours.

See [scope-and-non-goals.md](scope-and-non-goals.md) and [security.md](security.md).
