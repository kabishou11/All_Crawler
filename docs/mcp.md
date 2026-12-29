# Agent interface (MCP)

All_Crawler ships a **stdio MCP server** so desktop agents (Claude Desktop, Claude Code, Cursor, Codex, or any
JSON-RPC host) can list adapters, run searches, run batches, fetch pages, inspect masked config, and run
environment checks. The server is local-only: it reads stdin, writes stdout, never opens a port, and uses the
same config loading, masking, and scope as the CLI.

```sh
all-crawler mcp                      # default config discovery
all-crawler --config my.yaml mcp     # or: all-crawler mcp --config my.yaml
```

## Protocol and transport

- **Protocol version**: `2024-11-05` (returned in `initialize`).
- **Server info**: `{"name": "all-crawler", "version": "0.2.0"}` (matches the crate version).
- **Capabilities**: `{"tools": {}}`.
- **Input framing**: accepts `Content-Length: N\r\n...\r\n\r\n` framed JSON objects **and** newline-delimited JSON
  objects (one per line; blank lines skipped). Header lines may appear in any order; `Content-Length` must be
  non-negative, unique, and at most 16 MiB (`16777216` bytes).
- **Output framing**: every response is `Content-Length: N\r\n\r\n` followed by UTF-8 JSON. Nothing else is ever
  written to stdout; process errors go to stderr.
- **Lifecycle**: the loop ends at EOF on stdin. `initialize` is stateless — the server accepts requests in any
  order after start.

## Methods

| Method | Behavior |
| --- | --- |
| `initialize` | Returns protocol version, capabilities, and server info. |
| `ping` | Returns `{}`. |
| `tools/list` | Returns the six tool descriptors (`name`, `description`, `inputSchema`). |
| `tools/call` | Runs a tool. `params` must be an object; `params.arguments` must be an object if present. |
| Anything with **no `id`** | Treated as a notification (`notifications/initialized`, progress, cancelled, …): **never receives a reply**. |
| Anything with an `id` but unknown method | JSON-RPC error `-32601`. |

## Errors

Protocol errors are normal JSON-RPC error responses:

| Code | Meaning | When |
| --- | --- | --- |
| `-32700` | Parse error | stdin line/frame is not valid JSON, a `Content-Length` header is missing, invalid, negative, duplicated, or exceeds 16 MiB, or the frame is truncated. The loop continues. |
| `-32600` | Invalid request | Message is not a JSON object, `method` is missing/not a string, or the id-less message has no method. |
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

| Property | Type | Notes |
| --- | --- | --- |
| `platform` | string | Required. `bing`, `yahoo`, `x` (`twitter`), or `xhs` (`xiaohongshu`). |
| `query` | string | Required, non-empty after trimming. |
| `limit` | integer 1–1000 | Default `10`. Strings like `"3"`, and integral floats like `3.0`, are accepted like the Python-era server; bools and `1.5` are rejected as tool errors. |
| `region`, `language`, `since`, `until` | string | Same semantics as the CLI flags. |
| `dry_run` | boolean | Default `false`. |
| `follow_links` | boolean | Default `false`. |

Returns a text block with a JSON array of result objects (same shape as CLI `--format json`).

### `batch_search`

Input schema adds to `search`:

| Property | Type | Notes |
| --- | --- | --- |
| `queries` | array of strings | Required, non-empty. One search per entry, sharing a single browser session for Bing/Yahoo. |
| `limit_total` | integer ≥ 1 | Optional cap on the combined number of results. |

Each returned row carries `metadata.query` with its source query. Validation (empty queries, bad element types,
`limit_total < 1`) happens before any browser launch or network call.

### `fetch_page`

Input schema:

| Property | Type | Notes |
| --- | --- | --- |
| `platform` | string | Required. `bing`, `yahoo`, or `xhs` (with a configured plugin). |
| `url` | string | Required. Must be absolute HTTP(S). |

Returns the `PageContent` object (`url`, `title`, `text`, `metadata`). `x` reporting has no page fetch — the tool
returns an `isError` result explaining that.

### `show_config`

Input: `{}`. Returns the resolved configuration as JSON with every secret masked (same as `all-crawler config
--json`).

### `doctor`

Input: `{}`. Returns the readiness report (Chrome/chromedriver discovery, per-adapter readiness) with booleans
and paths only.

## Host configuration

Claude Desktop / Claude Code (`claude_desktop_config.json` or `.mcp.json`):

```json
{
  "mcpServers": {
    "all-crawler": {
      "command": "all-crawler",
      "args": ["mcp"],
      "env": {
        "ALL_CRAWLER_X_BEARER_TOKEN": "",
        "ALL_CRAWLER_X_COOKIE": "",
        "ALL_CRAWLER_X_WEB_BEARER": "",
        "ALL_CRAWLER_XHS_COOKIE": "",
        "ALL_CRAWLER_XHS_PLUGIN_COMMAND": ""
      }
    }
  }
}
```

A ready-to-edit copy is [`examples/mcp-stdio.json`](../examples/mcp-stdio.json). With the default
`config.example.yaml` placeholders, credentials only reach the server through `${...}` expansion — copy the
template to `config.yaml` (or run `all-crawler init`) in the server's working directory.

## Smoke test

```sh
printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"ping"}' | all-crawler mcp
# → Content-Length: 45
#
# {"jsonrpc":"2.0","id":1,"result":{}}
```

CI runs this exact check plus `initialize`, `tools/list`, and a dry-run `tools/call` against the release binary.
