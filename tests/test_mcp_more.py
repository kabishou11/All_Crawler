from __future__ import annotations

import json
from io import BytesIO

import pytest

from all_crawler.mcp_server import (
    McpServer,
    _read_message,
    _write_message,
    run_stdio,
)
from all_crawler.toolkit import Toolkit


def _frame(payload) -> bytes:
    raw = json.dumps(payload).encode("utf-8")
    return b"Content-Length: %d\r\n\r\n%s" % (len(raw), raw)


def _read_all(data: bytes) -> list[dict]:
    buf = BytesIO(data)
    messages = []
    while True:
        message = _read_message(buf)
        if message is None:
            break
        messages.append(message)
    return messages


def _call(server: McpServer, name: str, arguments=None, msg_id: int = 1) -> dict:
    return server.handle(
        {
            "jsonrpc": "2.0",
            "id": msg_id,
            "method": "tools/call",
            "params": {"name": name, "arguments": arguments or {}},
        }
    )


def test_any_notification_is_silent(app_config) -> None:
    server = McpServer(toolkit=Toolkit(app_config))
    for method in ("notifications/initialized", "notifications/progress", "notifications/cancelled", "unknown/note"):
        assert server.handle({"jsonrpc": "2.0", "method": method, "params": {}}) is None
    assert server.handle({"jsonrpc": "2.0", "method": "tools/call", "params": {}}) is None


def test_invalid_requests(app_config) -> None:
    server = McpServer(toolkit=Toolkit(app_config))
    assert server.handle(["not", "a", "mapping"])["error"]["code"] == -32600  # type: ignore[arg-type]
    no_method = server.handle({"jsonrpc": "2.0", "id": 1})
    assert no_method["error"]["code"] == -32600
    non_str_method = server.handle({"jsonrpc": "2.0", "id": 1, "method": 5})
    assert non_str_method["error"]["code"] == -32600
    assert server.handle({"jsonrpc": "2.0", "id": 2, "method": "ping"})["result"] == {}


def test_invalid_params_objects(app_config) -> None:
    server = McpServer(toolkit=Toolkit(app_config))
    reply = server.handle({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": []})
    assert reply["error"]["code"] == -32602
    reply = server.handle(
        {"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "search", "arguments": ["x"]}}
    )
    assert reply["error"]["code"] == -32602
    for bad_arguments in ([], "", 0, False):
        reply = server.handle(
            {
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/call",
                "params": {"name": "search", "arguments": bad_arguments},
            }
        )
        assert reply["error"]["code"] == -32602
    reply = server.handle({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {}})
    assert reply["result"]["isError"] is True
    assert "Unknown tool" in reply["result"]["content"][0]["text"]


def test_search_tool_argument_errors(app_config) -> None:
    server = McpServer(toolkit=Toolkit(app_config))
    missing_platform = _call(server, "search", {"query": "cats"})
    assert missing_platform["result"]["isError"] is True
    assert "platform is required" in missing_platform["result"]["content"][0]["text"]
    missing_query = _call(server, "search", {"platform": "bing"})
    assert "query is required" in missing_query["result"]["content"][0]["text"]
    bad_limit = _call(server, "search", {"platform": "bing", "query": "q", "dry_run": True, "limit": "abc"})
    assert bad_limit["result"]["isError"] is True
    assert "limit must be an integer" in bad_limit["result"]["content"][0]["text"]
    bool_limit = _call(server, "search", {"platform": "bing", "query": "q", "dry_run": True, "limit": True})
    assert bool_limit["result"]["isError"] is True
    float_limit = _call(server, "search", {"platform": "bing", "query": "q", "dry_run": True, "limit": 1.5})
    assert "limit must be an integer" in float_limit["result"]["content"][0]["text"]
    zero_limit = _call(server, "search", {"platform": "bing", "query": "q", "dry_run": True, "limit": 0})
    assert zero_limit["result"]["isError"] is True
    assert "limit must be >= 1" in zero_limit["result"]["content"][0]["text"]
    empty_platform = _call(server, "search", {"platform": "  ", "query": "q"})
    assert "platform is required" in empty_platform["result"]["content"][0]["text"]


def test_search_tool_string_limit_and_full_options(app_config) -> None:
    server = McpServer(toolkit=Toolkit(app_config))
    reply = _call(
        server,
        "search",
        {
            "platform": "x",
            "query": "python",
            "limit": "3",
            "region": "US",
            "language": "en",
            "since": "2026-01-01",
            "until": "2026-01-31",
            "dry_run": True,
            "follow_links": False,
        },
    )
    payload = json.loads(reply["result"]["content"][0]["text"])
    assert payload[0]["platform"] == "x"
    params = payload[0]["metadata"]["params"]
    assert params["query"] == "python"
    assert params["start_time"] == "2026-01-01T00:00:00Z"
    assert params["end_time"] == "2026-01-31T00:00:00Z"


def test_doctor_and_list_tools(app_config) -> None:
    server = McpServer(toolkit=Toolkit(app_config))
    listed = json.loads(_call(server, "list_adapters")["result"]["content"][0]["text"])
    assert {row["name"] for row in listed} == {"bing", "yahoo", "x", "xhs"}
    doctor = json.loads(_call(server, "doctor")["result"]["content"][0]["text"])
    assert doctor["python"]["ok"] is True
    assert "x" in doctor["adapters"]
    # empty optional strings collapse to None / defaults
    reply = _call(server, "search", {"platform": "bing", "query": "q", "region": "", "dry_run": True})
    assert reply["result"]["content"][0]["text"]


def test_read_message_framing_variants() -> None:
    payload = {"jsonrpc": "2.0", "id": 1, "method": "ping"}
    raw = json.dumps(payload).encode("utf-8")
    buf = BytesIO(
        b"\n\n"
        b"content-length: %d\r\n"
        b"Content-Type: application/json\r\n"
        b"\r\n" % len(raw)
        + raw
    )
    assert _read_message(buf) == payload
    assert _read_message(BytesIO(b"")) is None
    assert _read_message(BytesIO(b"\n\n")) is None
    assert _read_message(BytesIO(json.dumps(payload).encode() + b"\n")) == payload


def test_read_message_bad_headers() -> None:
    with pytest.raises(json.JSONDecodeError):
        _read_message(BytesIO(b"Content-Length: nope\r\n\r\n{}"))
    with pytest.raises(json.JSONDecodeError):
        _read_message(BytesIO(b"Content-Length: -5\r\n\r\n"))
    with pytest.raises(json.JSONDecodeError):
        _read_message(BytesIO(b"Content-Length: 3\r\n\r\n{bad"))
    with pytest.raises(json.JSONDecodeError):
        _read_message(BytesIO(b"{bad json\n"))


def test_write_message_roundtrip() -> None:
    buf = BytesIO()
    _write_message({"jsonrpc": "2.0", "id": 1, "result": {"text": "你好"}}, buf)
    buf.seek(0)
    assert _read_message(buf)["result"]["text"] == "你好"


def test_run_stdio_loop(app_config) -> None:
    server = McpServer(toolkit=Toolkit(app_config))
    stream = bytearray()
    stream += _frame({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}})
    stream += json.dumps({"jsonrpc": "2.0", "id": 2, "method": "ping"}).encode() + b"\n"
    stream += json.dumps({"jsonrpc": "2.0", "method": "notifications/initialized"}).encode() + b"\n"
    stream += b"{not json\n"
    stream += json.dumps([1, 2, 3]).encode() + b"\n"
    stream += _frame({"jsonrpc": "2.0", "id": 3, "method": "tools/list"})
    out = BytesIO()
    run_stdio(server=server, stdin=BytesIO(stream), stdout=out)
    replies = _read_all(out.getvalue())
    assert [reply.get("id") for reply in replies] == [1, 2, None, None, 3]
    assert replies[0]["result"]["serverInfo"]["name"] == "all-crawler"
    assert replies[1]["result"] == {}
    assert "Parse error" in replies[2]["error"]["message"]
    assert replies[3]["error"]["code"] == -32600
    assert len(replies[4]["result"]["tools"]) == 4


def test_run_stdio_defaults_and_constructor(monkeypatch, tmp_path) -> None:
    cfg = tmp_path / "cfg.yaml"
    cfg.write_text("bing:\n  max_pages: 1\n", encoding="utf-8")
    out = BytesIO()

    class FakeStdin:
        buffer = BytesIO(json.dumps({"jsonrpc": "2.0", "id": 1, "method": "ping"}).encode() + b"\n")

    monkeypatch.setattr("sys.stdin", FakeStdin())

    class FakeStdout:
        buffer = out

    monkeypatch.setattr("sys.stdout", FakeStdout())
    run_stdio(config_path=str(cfg))
    replies = _read_all(out.getvalue())
    assert replies == [{"jsonrpc": "2.0", "id": 1, "result": {}}]


def test_mcp_server_constructs_toolkit_from_path(tmp_path) -> None:
    cfg = tmp_path / "cfg.yaml"
    cfg.write_text("bing:\n  max_pages: 1\n", encoding="utf-8")
    server = McpServer(config_path=str(cfg))
    assert server.toolkit.config.bing.max_pages == 1


def test_search_tool_live_error_is_reported_as_tool_error() -> None:
    from all_crawler.config import config_from_mapping

    cfg = config_from_mapping({"x": {"mode": "api", "bearer_token": ""}})
    server = McpServer(toolkit=Toolkit(cfg))
    reply = _call(server, "search", {"platform": "x", "query": "python", "limit": 1})
    assert reply["result"]["isError"] is True
    assert "BEARER" in reply["result"]["content"][0]["text"]
