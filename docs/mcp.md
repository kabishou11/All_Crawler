# Agent interface (MCP)

All_Crawler exposes a stdio MCP server so desktop agents can call `list_adapters`, `search`, and `show_config`. Secrets stay in the environment. Do not paste tokens into config snippets.

Start it yourself:

```bash
pip install -e .
all-crawler mcp
```

The process speaks JSON-RPC 2.0 with `Content-Length` framing on stdin/stdout (MCP protocol `2024-11-05`). Logs must not be written to stdout.

## Environment

| Variable | Purpose |
| --- | --- |
| `ALL_CRAWLER_CONFIG` | Optional path to YAML config |
| `ALL_CRAWLER_X_BEARER_TOKEN` | X API v2 bearer from your developer portal |
| `ALL_CRAWLER_X_COOKIE` | Your own `auth_token` + `ct0` cookie string (cookie mode) |
| `ALL_CRAWLER_X_WEB_BEARER` | Authorization bearer copied from your own browser DevTools (cookie mode) |
| `ALL_CRAWLER_XHS_PLUGIN_MODULE` | Optional user plugin module |
| `ALL_CRAWLER_XHS_COOKIE` | Your own Xiaohongshu cookies, used only by that plugin |

A copy-paste skeleton is in `examples/mcp-stdio.json`. Leave the values empty in files you share; set them in the host's secret store or a local `.env` that is gitignored.

## Cursor

User MCP config (`~/.cursor/mcp.json` or project `.cursor/mcp.json`):

```json
{
  "mcpServers": {
    "all-crawler": {
      "command": "all-crawler",
      "args": ["mcp"],
      "env": {
        "ALL_CRAWLER_X_BEARER_TOKEN": ""
      }
    }
  }
}
```

If the package is not on `PATH`, set `command` to your interpreter and `args` to `["-m", "all_crawler", "mcp"]`.

## Claude Desktop

`claude_desktop_config.json`:

```json
{
  "mcpServers": {
    "all-crawler": {
      "command": "all-crawler",
      "args": ["mcp"],
      "env": {
        "ALL_CRAWLER_X_BEARER_TOKEN": ""
      }
    }
  }
}
```

## Other agents

Any host that can spawn a stdio MCP server can use the same command. Prefer `dry_run: true` until credentials and Chrome are confirmed.

## Example calls

After `initialize` and `notifications/initialized`:

```json
{
  "jsonrpc": "2.0",
  "id": 2,
  "method": "tools/list",
  "params": {}
}
```

Dry-run search (no network):

```json
{
  "jsonrpc": "2.0",
  "id": 3,
  "method": "tools/call",
  "params": {
    "name": "search",
    "arguments": {
      "platform": "bing",
      "query": "apache license",
      "limit": 5,
      "dry_run": true
    }
  }
}
```

Live X API search (needs `ALL_CRAWLER_X_BEARER_TOKEN`):

```json
{
  "jsonrpc": "2.0",
  "id": 4,
  "method": "tools/call",
  "params": {
    "name": "search",
    "arguments": {
      "platform": "x",
      "query": "from:You —is:retweet",
      "limit": 10,
      "dry_run": false
    }
  }
}
```

`show_config` returns the loaded YAML with tokens masked as `ab***yz`.
