"""Stdio MCP server (JSON-RPC 2.0, 2024-11-05).

Secrets are read from the environment / config file. They are never hard-coded
and are not echoed in tool results.
"""

from __future__ import annotations

import json
import sys
from typing import Any, Mapping

from all_crawler import __version__
from all_crawler.config import public_view
from all_crawler.exceptions import AllCrawlerError
from all_crawler.toolkit import Toolkit

PROTOCOL_VERSION = "2024-11-05"
SERVER_NAME = "all-crawler"

TOOLS = [
    {
        "name": "list_adapters",
        "description": "List built-in adapters (bing, yahoo, x) and the optional xhs plugin slot.",
        "inputSchema": {"type": "object", "properties": {}, "additionalProperties": False},
    },
    {
        "name": "search",
        "description": (
            "Search one platform. Use dry_run=true to inspect the planned request "
            "without a network call. Platform: bing, yahoo, x, or xhs."
        ),
        "inputSchema": {
            "type": "object",
            "properties": {
                "platform": {"type": "string"},
                "query": {"type": "string"},
                "limit": {"type": "integer", "minimum": 1, "default": 10},
                "region": {"type": "string"},
                "dry_run": {"type": "boolean", "default": False},
            },
            "required": ["platform", "query"],
            "additionalProperties": False,
        },
    },
    {
        "name": "show_config",
        "description": "Show loaded configuration with secrets masked.",
        "inputSchema": {"type": "object", "properties": {}, "additionalProperties": False},
    },
]


def _content(text: str) -> dict[str, Any]:
    return {"content": [{"type": "text", "text": text}]}


def _dump(payload: Any) -> str:
    return json.dumps(payload, ensure_ascii=False, indent=2)


class McpServer:
    def __init__(self, toolkit: Toolkit | None = None, config_path: str | None = None):
        self.toolkit = toolkit or Toolkit.from_path(config_path)

    def handle(self, message: Mapping[str, Any]) -> dict[str, Any] | None:
        method = message.get("method")
        msg_id = message.get("id")
        params = message.get("params") or {}
        if method == "notifications/initialized" or method == "notifications/cancelled":
            return None
        if method == "initialize":
            return _ok(
                msg_id,
                {
                    "protocolVersion": PROTOCOL_VERSION,
                    "capabilities": {"tools": {}},
                    "serverInfo": {"name": SERVER_NAME, "version": __version__},
                },
            )
        if method == "ping":
            return _ok(msg_id, {})
        if method == "tools/list":
            return _ok(msg_id, {"tools": TOOLS})
        if method == "tools/call":
            name = params.get("name")
            arguments = params.get("arguments") or {}
            try:
                result = self.call_tool(name, arguments)
            except AllCrawlerError as exc:
                return _ok(
                    msg_id,
                    {"content": [{"type": "text", "text": str(exc)}], "isError": True},
                )
            except Exception as exc:  # pragma: no cover - defensive
                return _ok(
                    msg_id,
                    {
                        "content": [{"type": "text", "text": f"internal error: {exc}"}],
                        "isError": True,
                    },
                )
            return _ok(msg_id, result)
        return {
            "jsonrpc": "2.0",
            "id": msg_id,
            "error": {"code": -32601, "message": f"Method not found: {method}"},
        }

    def call_tool(self, name: str, arguments: Mapping[str, Any]) -> dict[str, Any]:
        if name == "list_adapters":
            return _content(_dump(self.toolkit.adapters()))
        if name == "show_config":
            return _content(_dump(public_view(self.toolkit.config)))
        if name == "search":
            platform = str(arguments.get("platform") or "")
            query = str(arguments.get("query") or "")
            limit = int(arguments.get("limit") or 10)
            region = arguments.get("region")
            dry_run = bool(arguments.get("dry_run"))
            results = self.toolkit.search(
                platform,
                query,
                limit=limit,
                region=region,
                dry_run=dry_run,
            )
            return _content(_dump([item.to_dict() for item in results]))
        raise AllCrawlerError(f"Unknown tool: {name}")


def _ok(msg_id: Any, result: Any) -> dict[str, Any]:
    return {"jsonrpc": "2.0", "id": msg_id, "result": result}


def _read_message(stdin_buffer) -> dict[str, Any] | None:
    header_line = stdin_buffer.readline()
    if not header_line:
        return None
    if isinstance(header_line, bytes):
        header_line = header_line.decode("utf-8")
    if header_line.lower().startswith("content-length:"):
        length = int(header_line.split(":", 1)[1].strip())
        while True:
            line = stdin_buffer.readline()
            if line in (b"\r\n", b"\n", "\r\n", "\n"):
                break
            if not line:
                return None
        body = stdin_buffer.read(length)
        if isinstance(body, bytes):
            body = body.decode("utf-8")
        return json.loads(body)
    line = header_line.strip()
    if not line:
        return _read_message(stdin_buffer)
    return json.loads(line)


def _write_message(payload: dict[str, Any], stdout_buffer) -> None:
    raw = json.dumps(payload, ensure_ascii=False).encode("utf-8")
    header = f"Content-Length: {len(raw)}\r\n\r\n".encode("ascii")
    stdout_buffer.write(header + raw)
    stdout_buffer.flush()


def run_stdio(config_path: str | None = None) -> None:
    server = McpServer(config_path=config_path)
    stdin = sys.stdin.buffer
    stdout = sys.stdout.buffer
    while True:
        try:
            message = _read_message(stdin)
        except json.JSONDecodeError as exc:
            _write_message(
                {"jsonrpc": "2.0", "id": None, "error": {"code": -32700, "message": str(exc)}},
                stdout,
            )
            continue
        if message is None:
            break
        reply = server.handle(message)
        if reply is not None:
            _write_message(reply, stdout)
