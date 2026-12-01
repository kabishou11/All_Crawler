from __future__ import annotations

import json

import httpx

from all_crawler.adapters.x_twitter import (
    XAdapter,
    cookie_has_session,
    extract_ct0,
    parse_api_search,
    parse_graphql_search,
)
from all_crawler.config import config_from_mapping
from all_crawler.exceptions import AuthError
from all_crawler.models import SearchQuery


def test_parse_api_fixture(fixtures_dir) -> None:
    payload = json.loads((fixtures_dir / "x_api_search.json").read_text(encoding="utf-8"))
    results = parse_api_search(payload)
    assert results[0].url == "https://x.com/ada/status/123"
    assert results[0].author == "ada"


def test_parse_graphql_fixture(fixtures_dir) -> None:
    payload = json.loads((fixtures_dir / "x_graphql_search.json").read_text(encoding="utf-8"))
    results = parse_graphql_search(payload)
    assert len(results) == 1
    assert results[0].url.endswith("/status/999")
    assert "t.co" not in results[0].snippet


def test_cookie_helpers() -> None:
    cookie = "auth_token=aaa; ct0=csrf-value;"
    assert cookie_has_session(cookie)
    assert extract_ct0(cookie) == "csrf-value"
    assert not cookie_has_session("auth_token=only")


def test_api_mode_live_call_mocked(fixtures_dir) -> None:
    payload = json.loads((fixtures_dir / "x_api_search.json").read_text(encoding="utf-8"))

    def handler(request: httpx.Request) -> httpx.Response:
        assert request.headers["Authorization"] == "Bearer test-token"
        assert "tweets/search/recent" in str(request.url)
        return httpx.Response(200, json=payload)

    transport = httpx.MockTransport(handler)
    client = httpx.Client(transport=transport)
    cfg = config_from_mapping({"x": {"mode": "api", "bearer_token": "test-token"}})
    adapter = XAdapter(cfg, client=client)
    results = adapter.search(SearchQuery(text="hello", limit=10))
    assert results[0].author == "ada"


def test_api_mode_requires_token() -> None:
    cfg = config_from_mapping({"x": {"mode": "api", "bearer_token": ""}})
    adapter = XAdapter(cfg)
    try:
        adapter.search(SearchQuery(text="hello", limit=5))
        assert False, "expected AuthError"
    except AuthError as exc:
        assert "BEARER" in str(exc)


def test_cookie_mode_requires_user_tokens() -> None:
    cfg = config_from_mapping({"x": {"mode": "cookie"}})
    adapter = XAdapter(cfg)
    try:
        adapter.search(SearchQuery(text="hello", limit=5))
        assert False, "expected AuthError"
    except AuthError:
        pass


def test_cookie_mode_mocked_graphql(fixtures_dir) -> None:
    payload = json.loads((fixtures_dir / "x_graphql_search.json").read_text(encoding="utf-8"))

    def handler(request: httpx.Request) -> httpx.Response:
        assert "SearchTimeline" in str(request.url)
        assert request.headers["x-csrf-token"] == "csrf"
        assert "auth_token=aaa" in request.headers["cookie"]
        return httpx.Response(200, json=payload)

    transport = httpx.MockTransport(handler)
    client = httpx.Client(transport=transport)
    cfg = config_from_mapping(
        {
            "x": {
                "mode": "cookie",
                "cookie": "auth_token=aaa; ct0=csrf;",
                "web_bearer": "Bearer user-supplied",
            }
        }
    )
    adapter = XAdapter(cfg, client=client)
    results = adapter.search(SearchQuery(text="hello", limit=5))
    assert results[0].metadata["source"] == "cookie_graphql"
