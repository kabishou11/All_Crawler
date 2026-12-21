from io import BytesIO

from all_crawler.config import config_from_mapping
from all_crawler.mcp_server import PROTOCOL_VERSION, McpServer, _read_message, _write_message
from all_crawler.toolkit import Toolkit


def test_initialize_and_tools(app_config) -> None:
    server = McpServer(toolkit=Toolkit(app_config))
    init = server.handle(
        {
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {"protocolVersion": PROTOCOL_VERSION, "capabilities": {}, "clientInfo": {"name": "test"}},
        }
    )
    assert init["result"]["serverInfo"]["name"] == "all-crawler"
    listed = server.handle({"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}})
    names = {tool["name"] for tool in listed["result"]["tools"]}
    assert names == {"list_adapters", "search", "show_config", "doctor"}


def test_search_tool_dry_run(app_config) -> None:
    server = McpServer(toolkit=Toolkit(app_config))
    reply = server.handle(
        {
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {
                "name": "search",
                "arguments": {"platform": "yahoo", "query": "cats", "dry_run": True, "limit": 1},
            },
        }
    )
    text = reply["result"]["content"][0]["text"]
    assert "dry_run" in text
    assert "yahoo" in text


def test_unknown_method(app_config) -> None:
    server = McpServer(toolkit=Toolkit(app_config))
    reply = server.handle({"jsonrpc": "2.0", "id": 9, "method": "nope", "params": {}})
    assert reply["error"]["code"] == -32601


def test_initialized_notification_is_silent(app_config) -> None:
    server = McpServer(toolkit=Toolkit(app_config))
    assert server.handle({"jsonrpc": "2.0", "method": "notifications/initialized", "params": {}}) is None


def test_show_config_masks_secrets() -> None:
    cfg = config_from_mapping({"x": {"bearer_token": "super-secret-token-value"}})
    server = McpServer(toolkit=Toolkit(cfg))
    reply = server.handle({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "show_config"}})
    text = reply["result"]["content"][0]["text"]
    assert "super-secret-token-value" not in text
    assert "***" in text


def test_content_length_framing() -> None:
    payload = {"jsonrpc": "2.0", "id": 1, "method": "ping"}
    buf = BytesIO()
    _write_message(payload, buf)
    buf.seek(0)
    assert _read_message(buf)["method"] == "ping"
