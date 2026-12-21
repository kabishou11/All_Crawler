"""Stdio MCP server (JSON-RPC 2.0, MCP protocol ``2024-11-05``).

Tools: ``list_adapters``, ``search``, ``show_config``, ``doctor``.
Secrets are read from the environment / config file. They are never hard-coded
and are never echoed in tool results.

Transport: newline-delimited JSON or ``Content-Length`` framed JSON on
stdin/stdout. Notifications (messages without an ``id``) never receive a reply.
"""

from __future__ import annotations

import json
import sys
from collections.abc import Mapping
from typing import Any

from all_crawler import __version__
from all_crawler.config import public_view
from all_crawler.doctor import collect_doctor
from all_crawler.exceptions import AllCrawlerError, QueryError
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
            "without a network call. Platform: bing, yahoo, x, or xhs. "
            "This toolkit never bypasses CAPTCHAs or anti-bot checks."
        ),
        "inputSchema": {
            "type": "object",
            "properties": {
                "platform": {"type": "string"},
                "query": {"type": "string"},
                "limit": {"type": "integer", "minimum": 1, "maximum": 1000, "default": 10},
                "region": {"type": "string"},
                "language": {"type": "string"},
                "since": {"type": "string"},
                "until": {"type": "string"},
                "dry_run": {"type": "boolean", "default": False},
                "follow_links": {"type": "boolean", "default": False},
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
    {
        "name": "doctor",
        "description": "Report Chrome/chromedriver and credential readiness (booleans only, no secrets).",
        "inputSchema": {"type": "object", "properties": {}, "additionalProperties": False},
    },
]


def _content(text: str) -> dict[str, Any]:
    return {"content": [{"type": "text", "text": text}]}


def _dump(payload: Any) -> str:
    return json.dumps(payload, ensure_ascii=False, indent=2)


def _ok(msg_id: Any, result: Any) -> dict[str, Any]:
    return {"jsonrpc": "2.0", "id": msg_id, "result": result}


def _error(msg_id: Any, code: int, message: str) -> dict[str, Any]:
    return {"jsonrpc": "2.0", "id": msg_id, "error": {"code": code, "message": message}}


def _int_argument(arguments: Mapping[str, Any], key: str, default: int) -> int:
    value = arguments.get(key, default)
    if value is None or value == "":
        return default
    if isinstance(value, bool) or isinstance(value, float) and not value.is_integer():
        raise QueryError(f"{key} must be an integer")
    try:
        return int(value)
    except (TypeError, ValueError) as exc:
        raise QueryError(f"{key} must be an integer") from exc


def _optional_str(arguments: Mapping[str, Any], key: str) -> str | None:
    value = arguments.get(key)
    if value is None:
        return None
    text = str(value).strip()
    return text or None


class McpServer:
    def __init__(self, toolkit: Toolkit | None = None, config_path: str | None = None):
        self.toolkit = toolkit or Toolkit.from_path(config_path)

    def handle(self, message: Mapping[str, Any]) -> dict[str, Any] | None:
        if not isinstance(message, Mapping):
            return _error(None, -32600, "Invalid Request: expected a JSON object")
        method = message.get("method")
        msg_id = message.get("id")
        if not isinstance(method, str):
            if "id" not in message:
                return None
            return _error(msg_id, -32600, "Invalid Request: method must be a string")
        if "id" not in message:
            # Notifications (notifications/initialized, cancelled, progress, ...) never get a reply.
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
            params = message.get("params")
            if not isinstance(params, Mapping):
                return _error(msg_id, -32602, "Invalid params: params must be an object")
            arguments = params.get("arguments")
            if arguments is None:
                arguments = {}
            if not isinstance(arguments, Mapping):
                return _error(msg_id, -32602, "Invalid params: arguments must be an object")
            try:
                result = self.call_tool(params.get("name"), arguments)
            except AllCrawlerError as exc:
                return _ok(msg_id, {"content": [{"type": "text", "text": str(exc)}], "isError": True})
            except Exception as exc:  # pragma: no cover - defensive
                return _ok(msg_id, {"content": [{"type": "text", "text": f"internal error: {exc}"}], "isError": True})
            return _ok(msg_id, result)
        return _error(msg_id, -32601, f"Method not found: {method}")

    def call_tool(self, name: Any, arguments: Mapping[str, Any]) -> dict[str, Any]:
        if name == "list_adapters":
            return _content(_dump(self.toolkit.adapters()))
        if name == "show_config":
            return _content(_dump(public_view(self.toolkit.config)))
        if name == "doctor":
            return _content(_dump(collect_doctor(self.toolkit.config)))
        if name == "search":
            platform = _optional_str(arguments, "platform")
            query = _optional_str(arguments, "query")
            if not platform:
                raise QueryError("platform is required")
            if not query:
                raise QueryError("query is required")
            results = self.toolkit.search(
                platform,
                query,
                limit=_int_argument(arguments, "limit", 10),
                region=_optional_str(arguments, "region"),
                language=_optional_str(arguments, "language"),
                since=_optional_str(arguments, "since"),
                until=_optional_str(arguments, "until"),
                dry_run=bool(arguments.get("dry_run")),
                follow_links=bool(arguments.get("follow_links")),
            )
            return _content(_dump([item.to_dict() for item in results]))
        raise QueryError(f"Unknown tool: {name}")


def _read_message(stdin_buffer) -> dict[str, Any] | None:
    header_line = stdin_buffer.readline()
    if not header_line:
        return None
    if isinstance(header_line, bytes):
        header_line = header_line.decode("utf-8", errors="replace")
    line = header_line.strip()
    while not line:
        nxt = stdin_buffer.readline()
        if not nxt:
            return None
        line = nxt.decode("utf-8", errors="replace").strip() if isinstance(nxt, bytes) else nxt.strip()
    if line.lower().startswith("content-length:"):
        try:
            length = int(line.split(":", 1)[1].strip())
        except ValueError as exc:
            raise json.JSONDecodeError("invalid Content-Length header", line, 0) from exc
        if length < 0:
            raise json.JSONDecodeError("negative Content-Length", line, 0)
        while True:
            sep = stdin_buffer.readline()
            if sep in (b"\r\n", b"\n", "\r\n", "\n") or not sep:
                break
        body = stdin_buffer.read(length)
        if isinstance(body, bytes):
            body = body.decode("utf-8")
        return json.loads(body)
    return json.loads(line)


def _write_message(payload: dict[str, Any], stdout_buffer) -> None:
    raw = json.dumps(payload, ensure_ascii=False).encode("utf-8")
    header = f"Content-Length: {len(raw)}\r\n\r\n".encode("ascii")
    stdout_buffer.write(header + raw)
    stdout_buffer.flush()


def run_stdio(
    config_path: str | None = None,
    *,
    server: McpServer | None = None,
    stdin=None,
    stdout=None,
) -> None:
    server = server or McpServer(config_path=config_path)
    in_stream = stdin if stdin is not None else sys.stdin.buffer
    out_stream = stdout if stdout is not None else sys.stdout.buffer
    while True:
        try:
            message = _read_message(in_stream)
        except json.JSONDecodeError as exc:
            _write_message(_error(None, -32700, f"Parse error: {exc}"), out_stream)
            continue
        if message is None:
            break
        if not isinstance(message, Mapping):
            _write_message(_error(None, -32600, "Invalid Request: expected a JSON object"), out_stream)
            continue
        reply = server.handle(message)
        if reply is not None:
            _write_message(reply, out_stream)
