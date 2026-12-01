# Xiaohongshu optional plugin

All_Crawler does **not** include a Xiaohongshu crawler.

It does not copy [Spider_XHS](https://github.com/cv-cat/Spider_XHS) or the owner's fork, and it will not import a checkout that looks like that project (signature JS under `static/`, `apis/xhs_pc_apis.py`, and similar). Those trees have no license file, and this toolkit will not ship login bypass, signature cracking, or creator-platform upload scripts.

## What you can do

1. Export cookies from **your own** logged-in Xiaohongshu session and keep them in `.env` (`ALL_CRAWLER_XHS_COOKIE`). Never commit them.
2. Write a wrapper module that talks to an API or local tool **you** are allowed to run.
3. Expose `create_adapter(config)` that returns an object with `search(query)` and `fetch(url)`.
4. Point All_Crawler at that wrapper:

```bash
export ALL_CRAWLER_XHS_PLUGIN_MODULE=xhs_local_plugin
export ALL_CRAWLER_XHS_PLUGIN_PATH="$HOME/src/my-xhs-wrapper"
# optional: copy examples/xhs_local_plugin.py into that folder and implement search()
```

Or in `config.yaml`:

```yaml
xhs:
  enabled: true
  plugin_module: xhs_local_plugin
  plugin_path: /home/you/src/my-xhs-wrapper
  cookie: ${ALL_CRAWLER_XHS_COOKIE}
```

A stub you can copy is `examples/xhs_local_plugin.py`.

## What this project will not do

- Scrape competitor notes, rewrite them, and auto-publish.
- Bundle `xhs_xray.js`, creator `sign` scripts, or `.env` files from other repos.
- Pretend Xiaohongshu support is built in when the plugin is missing.

If the plugin is not configured, `all-crawler search xhs "topic"` exits with an error. `--dry-run` explains how to wire it without calling the network.
