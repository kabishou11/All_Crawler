# Agent interface (MCP)

All_Crawler ships a **stdio MCP server** so desktop agents (Claude Desktop, Claude Code, Cursor, Codex, or any
JSON-RPC host) can list adapters, run searches, inspect masked config, and run environment checks. The server is
local-only: it reads stdin, writes stdout, never opens a port, and uses the same config loading, masking, and
scope as the CLI.

```sh
all-crawler mcp                      # default config discovery
all-crawler --config my.yaml mcp     # or: all-crawler mcp --config my.yaml
```

## Protocol and transport

- **Protocol version**: `2024-11-05` (returned in `initialize`).
- **Server info**: `{"name": "all-crawler", "version": "0.2.0"}` (version matches `all_crawler.__version__`).
- **Capabilities**: `{"tools": {}}`.
- **Input framing**: accepts `Content-Length: N\r\n...\r\n\r\n` framed JSON objects **and** newline-delimited JSON
  objects (one per line; blank lines skipped).
- **Output framing**: every response is `Content-Length: N\r\n\r\n` followed by UTF-8 JSON. Nothing else is ever
  written to stdout; process errors go to stderr.
- **Lifecycle**: the loop ends at EOF on stdin. `initialize` is stateless — the server accepts requests in any
  order after start.

## Methods

| Method | Behavior |
| --- | --- |
| `initialize` | Returns protocol version, capabilities, and server info. |
| `ping` | Returns `{}`. |
| `tools/list` | Returns the four tool descriptors (`name`, `description`, `inputSchema`). |
| `tools/call` | Runs a tool. `params` must be an object; `params.arguments` must be an object if present. |
| Anything with **no `id`** | Treated as a notification (`notifications/initialized`, progress, cancelled, …): **never receives a reply**. |
| Anything with an `id` but unknown method | JSON-RPC error `-32601`. |

## Errors

Protocol errors are normal JSON-RPC error responses:

| Code | Meaning | When |
| --- | --- | --- |
| `-32700` | Parse error | stdin line/frame is not valid JSON, or a `Content-Length` header is invalid/negative. The loop continues. |
| `-32600` | Invalid request | Message is not a JSON object, `method` is missing/non-string/not a string with an `id`, or `method` is invalid. |
| `-32601` | Method not found | Unknown method with an `id`. |
| `-32602` | Invalid params | `tools/call` `params` is not an object, or `arguments` is not an object. |

Tool execution failures (missing argument, invalid `limit`, unknown tool, network/auth errors, …) are returned as a
**successful** `tools/call` response whose `result` has `isError: true` and a text content block explaining the
problem. No stack traces or secret values are included.

## Tools

### `list_adapters`

Input: `{}` (no arguments). Returns a text block containing a JSON array of `{name, status, notes}` for `bing`,
`yahoo`, `x`, and `xhs`.

### `search`

Input schema:

```json
{
  "type": "object",
  "properties": {
    "platform": {"type": "string"},
    "query": {"type": "string"},
    "limit": {"type": "integer", "minimum": 1, "maximum": 1000, "default": 10},
    "region": {"type": "string"},
    "language": {"type": "string"},
    "since": {"type": "string"},
    "until": {"type": "string"},
    "dry_run": {"type": "boolean", "default": false},
    "follow_links": {"type": "boolean", "default": false}
  },
  "required": ["platform", "query"],
  "additionalProperties": false
}
```

- `platform` accepts `bing`, `yahoo`, `x` (`twitter`), `xhs` (`xiaohongshu`).
- `limit` may be an integer or numeric string (`"5"`); booleans, fractional floats, and non-numeric values are
  rejected. Range `1..1000`.
- Empty optional strings (`region: ""`, `language: ""`) are treated as not set.
- `dry_run: true` returns planned URLs/endpoints and parameters without any network call.
- `since`/`until` follow the CLI semantics (Bing `daterange` when both are present; X API `start_time`/`end_time`).
- `region` applies to Bing (`cc`), Yahoo (region mode), and `xhs` plugins that read it; `language` applies to Yahoo
  (`vl=lang_<language>`) and `xhs` plugins. Bing and X ignore `language`.
- `follow_links: true` fetches each result page (only for Bing/Yahoo HTML adapters; a failed page is skipped).
- Result text is a JSON array of `SearchResult.to_dict()` objects.

### `show_config`

Input: `{}`. Returns a text block containing a JSON object of the resolved config with every secret masked
(`ab***yz` / `***`), same data as `all-crawler config --json`.

### `doctor`

Input: `{}`. Returns a text block containing the JSON readiness report from `all-crawler doctor --json` — Python,
config source, Selenium, Chrome/chromedriver paths, `webdriver-manager`, and per-adapter readiness booleans. It is
read-only and never includes credential values.

## Host configuration

Copy-paste skeleton: [`examples/mcp-stdio.json`](../examples/mcp-stdio.json). Leave values empty in shared files and
set real secrets in the host's secret store or a gitignored `.env` in the server's working directory.

### Claude Desktop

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

### Cursor

`~/.cursor/mcp.json` or project `.cursor/mcp.json`:

```json
{
  "mcpServers": {
    "all-crawler": {
      "command": "all-crawler",
      "args": ["mcp", "--config", "/absolute/path/to/config.yaml"],
      "env": {
        "ALL_CRAWLER_X_BEARER_TOKEN": ""
      }
    }
  }
}
```

### Codex

`~/.codex/config.toml`:

```toml
[mcp_servers.all-crawler]
command = "all-crawler"
args = ["mcp"]
env = { ALL_CRAWLER_X_BEARER_TOKEN = "" }
```

If `all-crawler` is not on `PATH`, use `"command": "/path/to/python"` with `"args": ["-m", "all_crawler", "mcp"]`.

Reminder: environment variables only populate tokens when the loaded YAML has `${VAR}` placeholders (for example
by passing `config.example.yaml` via `--config`, or copying it to `config.yaml`). See
[configuration.md](configuration.md).

## Example session

Framed messages (shown as JSON for readability; `Content-Length` headers omitted):

```json
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"demo","version":"1.0"}}}
```

Response:

```json
{
  "jsonrpc": "2.0",
  "id": 1,
  "result": {
    "protocolVersion": "2024-11-05",
    "capabilities": {"tools": {}},
    "serverInfo": {"name": "all-crawler", "version": "0.2.0"}
  }
}
```

Notification — send it and expect **no** response:

```json
{"jsonrpc":"2.0","method":"notifications/initialized"}
```

Dry-run search:

```json
{
  "jsonrpc": "2.0",
  "id": 2,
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

The response result contains `content: [{"type": "text", "text": "[...json array...]"}]`.

Live X API search (requires a configured bearer token; otherwise `result.isError` is `true` with the `AuthError`
message):

```json
{
  "jsonrpc": "2.0",
  "id": 3,
  "method": "tools/call",
  "params": {
    "name": "search",
    "arguments": {
      "platform": "x",
      "query": "from:python",
      "limit": 10,
      "since": "2026-01-01",
      "until": "2026-01-31",
      "dry_run": false
    }
  }
}
```

## Testing the server locally

```sh
printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"ping"}' | all-crawler mcp
# -> Content-Length framed {"jsonrpc": "2.0", "id": 1, "result": {}}
```

The offline test suite covers framing variants, notifications, protocol errors, tool argument validation, masked
config, doctor, and the full `run_stdio()` loop via injected `BytesIO` streams.

## Security notes

- The server runs with your user privileges and can trigger live web/API requests when `dry_run` is false. Only
  connect it to agents you trust with that capability, and prefer `dry_run: true` while setting things up.
- Credentials stay in the environment / `.env` / config file. MCP tool responses never echo raw tokens or cookies
  (`show_config` masks, `doctor` prints presence only), and error messages avoid dumping headers.
- The server does not write files, modify config, or expose a network listener.
- Scope still applies in MCP: only `bing`, `yahoo`, `x`, and the optional `xhs` plugin slot are available; there is
  no stealth/CAPTCHA bypass. See [scope-and-non-goals.md](scope-and-non-goals.md).
