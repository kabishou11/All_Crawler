from __future__ import annotations

import json

import httpx
import pytest

from all_crawler.adapters.x_twitter import (
    XAdapter,
    cookie_has_session,
    format_time_bound,
    parse_api_search,
    parse_graphql_search,
)
from all_crawler.config import config_from_mapping
from all_crawler.exceptions import AuthError, FetchError, QueryError
from all_crawler.models import SearchQuery


def _api_payload(ids: list[str], *, next_token: str | None = None) -> dict:
    payload = {
        "data": [
            {
                "id": tweet_id,
                "text": f"tweet {tweet_id}",
                "author_id": "7",
                "created_at": "2026-01-03T00:00:00.000Z",
            }
            for tweet_id in ids
        ],
        "includes": {"users": [{"id": "7", "username": "ada", "name": "Ada"}]},
    }
    if next_token:
        payload["meta"] = {"next_token": next_token}
    return payload


def _client(handler) -> httpx.Client:
    return httpx.Client(transport=httpx.MockTransport(handler))


def test_format_time_bound_normalization() -> None:
    assert format_time_bound(None, "since") is None
    assert format_time_bound("", "since") is None
    assert format_time_bound(" 20260102 ", "since") == "2026-01-02T00:00:00Z"
    assert format_time_bound("2026-01-02", "since") == "2026-01-02T00:00:00Z"
    assert format_time_bound("2026-01-02T03:04:05Z", "since") == "2026-01-02T03:04:05Z"
    with pytest.raises(QueryError, match="since"):
        format_time_bound("20261340", "since")
    with pytest.raises(QueryError, match="until"):
        format_time_bound("2026-13-40", "until")
    with pytest.raises(QueryError, match="until"):
        format_time_bound("not-a-date", "until")


def test_api_dry_run_includes_bounds_and_limit() -> None:
    cfg = config_from_mapping({"x": {"mode": "api", "bearer_token": ""}})
    adapter = XAdapter(cfg)
    query = SearchQuery(text="python", limit=25, since="2026-01-01", until="20260131", dry_run=True)
    results = adapter.search(query)
    assert len(results) == 1
    meta = results[0].metadata
    assert meta["dry_run"] is True
    assert meta["auth_present"] is False
    assert meta["params"]["max_results"] == "25"
    assert meta["params"]["start_time"] == "2026-01-01T00:00:00Z"
    assert meta["params"]["end_time"] == "2026-01-31T00:00:00Z"
    assert meta["params"]["query"] == "python"


def test_api_dry_run_rejects_invalid_bound() -> None:
    adapter = XAdapter(config_from_mapping({"x": {"mode": "api"}}))
    with pytest.raises(QueryError):
        adapter.search(SearchQuery(text="python", dry_run=True, since="garbage"))


def test_api_pagination_uses_next_token() -> None:
    calls: list[httpx.Request] = []

    def handler(request: httpx.Request) -> httpx.Response:
        calls.append(request)
        if "next_token" not in request.url.params:
            return httpx.Response(200, json=_api_payload(["1", "2"], next_token="page-2"))
        return httpx.Response(200, json=_api_payload(["3"]))

    adapter = XAdapter(
        config_from_mapping({"x": {"mode": "api", "bearer_token": "token-123456"}}),
        client=_client(handler),
    )
    results = adapter.search(SearchQuery(text="python", limit=3))
    assert [item.metadata["tweet_id"] for item in results] == ["1", "2", "3"]
    assert len(calls) == 2
    assert calls[0].url.params["max_results"] == "10"  # API minimum per page
    assert calls[1].url.params["next_token"] == "page-2"
    assert calls[0].headers["authorization"] == "Bearer token-123456"


def test_api_pagination_stops_without_next_token() -> None:
    calls: list[httpx.Request] = []

    def handler(request: httpx.Request) -> httpx.Response:
        calls.append(request)
        return httpx.Response(200, json=_api_payload(["1"]))

    adapter = XAdapter(
        config_from_mapping({"x": {"mode": "api", "bearer_token": "token-123456"}}),
        client=_client(handler),
    )
    results = adapter.search(SearchQuery(text="python", limit=5))
    assert len(results) == 1
    assert len(calls) == 1


def test_api_pagination_stops_on_empty_batch() -> None:
    calls: list[httpx.Request] = []

    def handler(request: httpx.Request) -> httpx.Response:
        calls.append(request)
        return httpx.Response(200, json={"meta": {"next_token": "still"}})

    adapter = XAdapter(
        config_from_mapping({"x": {"mode": "api", "bearer_token": "token-123456"}}),
        client=_client(handler),
    )
    assert adapter.search(SearchQuery(text="python", limit=5)) == []
    assert len(calls) == 1


@pytest.mark.parametrize("status", [401, 403])
def test_api_auth_errors(status: int) -> None:
    adapter = XAdapter(
        config_from_mapping({"x": {"mode": "api", "bearer_token": "token-123456"}}),
        client=_client(lambda request: httpx.Response(status, json={"title": "Unauthorized"})),
    )
    with pytest.raises(AuthError, match=str(status)):
        adapter.search(SearchQuery(text="python", limit=1))


def test_api_rate_limit_includes_reset_time() -> None:
    def handler(request: httpx.Request) -> httpx.Response:
        return httpx.Response(429, headers={"x-rate-limit-reset": "1767225600"}, text="slow down")

    adapter = XAdapter(
        config_from_mapping({"x": {"mode": "api", "bearer_token": "token-123456"}}),
        client=_client(handler),
    )
    with pytest.raises(FetchError, match="2026-01-01T00:00:00\\+00:00"):
        adapter.search(SearchQuery(text="python", limit=1))


def test_api_rate_limit_without_reset_header() -> None:
    adapter = XAdapter(
        config_from_mapping({"x": {"mode": "api", "bearer_token": "token-123456"}}),
        client=_client(lambda request: httpx.Response(429, text="slow down")),
    )
    with pytest.raises(FetchError, match="rate limit exceeded"):
        adapter.search(SearchQuery(text="python", limit=1))


def test_api_server_error_and_bad_json() -> None:
    cfg = config_from_mapping({"x": {"mode": "api", "bearer_token": "token-123456"}})
    adapter = XAdapter(cfg, client=_client(lambda request: httpx.Response(500, text="boom")))
    with pytest.raises(FetchError, match="HTTP 500"):
        adapter.search(SearchQuery(text="python", limit=1))

    adapter = XAdapter(cfg, client=_client(lambda request: httpx.Response(200, text="not json")))
    with pytest.raises(FetchError, match="non-JSON"):
        adapter.search(SearchQuery(text="python", limit=1))

    adapter = XAdapter(cfg, client=_client(lambda request: httpx.Response(200, json=["a", "b"])))
    with pytest.raises(FetchError, match="expected an object"):
        adapter.search(SearchQuery(text="python", limit=1))


def test_api_network_error_wrapped() -> None:
    def handler(request: httpx.Request) -> httpx.Response:
        raise httpx.ConnectError("offline", request=request)

    adapter = XAdapter(
        config_from_mapping({"x": {"mode": "api", "bearer_token": "token-123456"}}),
        client=_client(handler),
    )
    with pytest.raises(FetchError, match="request failed"):
        adapter.search(SearchQuery(text="python", limit=1))


def test_owned_client_is_closed(monkeypatch) -> None:
    closed = {"count": 0}

    class TrackingClient(httpx.Client):
        def close(self) -> None:
            closed["count"] += 1
            super().close()

    transport = httpx.MockTransport(lambda request: httpx.Response(200, json=_api_payload(["1"])))
    monkeypatch.setattr(
        "all_crawler.adapters.x_twitter.httpx.Client",
        lambda *args, **kwargs: TrackingClient(transport=transport),
    )
    adapter = XAdapter(config_from_mapping({"x": {"mode": "api", "bearer_token": "token-123456"}}))
    results = adapter.search(SearchQuery(text="python", limit=1))
    assert len(results) == 1
    assert closed["count"] == 1


def test_owned_client_is_closed_on_error(monkeypatch) -> None:
    closed = {"count": 0}

    class TrackingClient(httpx.Client):
        def close(self) -> None:
            closed["count"] += 1
            super().close()

    transport = httpx.MockTransport(lambda request: httpx.Response(500, text="boom"))
    monkeypatch.setattr(
        "all_crawler.adapters.x_twitter.httpx.Client",
        lambda *args, **kwargs: TrackingClient(transport=transport),
    )
    adapter = XAdapter(config_from_mapping({"x": {"mode": "api", "bearer_token": "token-123456"}}))
    with pytest.raises(FetchError):
        adapter.search(SearchQuery(text="python", limit=1))
    assert closed["count"] == 1


def test_cookie_mode_dry_run_metadata() -> None:
    cfg = config_from_mapping(
        {"x": {"mode": "cookie", "cookie": "auth_token=aaa; ct0=csrf;", "web_bearer": "Bearer x"}}
    )
    results = XAdapter(cfg).search(SearchQuery(text="python", limit=5, dry_run=True))
    assert results[0].metadata["cookie_present"] is True
    assert results[0].metadata["web_bearer_present"] is True
    assert results[0].url.endswith("/SearchTimeline")
    assert "?" not in results[0].url


def test_cookie_mode_requires_web_bearer() -> None:
    cfg = config_from_mapping({"x": {"mode": "cookie", "cookie": "auth_token=aaa; ct0=csrf;"}})
    with pytest.raises(AuthError, match="WEB_BEARER"):
        XAdapter(cfg).search(SearchQuery(text="python", limit=5))


@pytest.mark.parametrize("status", [401, 403])
def test_cookie_mode_auth_errors(status: int) -> None:
    cfg = config_from_mapping(
        {"x": {"mode": "cookie", "cookie": "auth_token=aaa; ct0=csrf;", "web_bearer": "Bearer x"}}
    )
    adapter = XAdapter(cfg, client=_client(lambda request: httpx.Response(status, text="denied")))
    with pytest.raises(AuthError, match=str(status)):
        adapter.search(SearchQuery(text="python", limit=2))


def test_cookie_mode_errors_and_payload() -> None:
    cfg = config_from_mapping(
        {"x": {"mode": "cookie", "cookie": "auth_token=aaa; ct0=csrf;", "web_bearer": "Bearer x"}}
    )
    adapter = XAdapter(cfg, client=_client(lambda request: httpx.Response(429, text="slow")))
    with pytest.raises(FetchError, match="rate limit"):
        adapter.search(SearchQuery(text="python", limit=2))

    adapter = XAdapter(cfg, client=_client(lambda request: httpx.Response(500, text="boom")))
    with pytest.raises(FetchError, match="HTTP 500"):
        adapter.search(SearchQuery(text="python", limit=2))

    adapter = XAdapter(cfg, client=_client(lambda request: httpx.Response(200, text="oops")))
    with pytest.raises(FetchError, match="non-JSON"):
        adapter.search(SearchQuery(text="python", limit=2))

    payload = {"data": {"search_by_raw_query": {}}}
    adapter = XAdapter(cfg, client=_client(lambda request: httpx.Response(200, json=payload)))
    assert adapter.search(SearchQuery(text="python", limit=2)) == []


def test_cookie_mode_network_error_and_fetch() -> None:
    def handler(request: httpx.Request) -> httpx.Response:
        raise httpx.ReadTimeout("timeout", request=request)

    cfg = config_from_mapping(
        {"x": {"mode": "cookie", "cookie": "auth_token=aaa; ct0=csrf;", "web_bearer": "Bearer x"}}
    )
    adapter = XAdapter(cfg, client=_client(handler))
    with pytest.raises(FetchError, match="request failed"):
        adapter.search(SearchQuery(text="python", limit=2))
    assert adapter.fetch("https://x.com/ada/status/1") is None
    assert cookie_has_session("auth_token=a; ct0=b") is True
    assert cookie_has_session("ct0=b") is False


def test_parse_helpers_handle_incomplete_payloads() -> None:
    assert parse_api_search({}) == []
    assert parse_graphql_search({}) == []
    assert parse_graphql_search({"data": {"search_by_raw_query": {"search_timeline": {"timeline": {}}}}}) == []
    timeline = {
        "data": {
            "search_by_raw_query": {
                "search_timeline": {
                    "timeline": {
                        "instructions": [
                            {"entries": [{"entryId": "promoted-tweet", "content": {}}, "not-a-dict"]},
                            {"moduleItems": [{"entryId": "tweet-1", "content": {}}, "junk"]},
                            {"entry": {"content": {}}},
                        ]
                    }
                }
            }
        }
    }
    assert parse_graphql_search(timeline) == []


def test_parse_graphql_tweet_without_screen_name_and_module_item() -> None:
    tweet = {
        "legacy": {"id_str": "55", "full_text": "module tweet text"},
        "core": {"user_results": {"result": {"legacy": {"name": "NoHandle", "screen_name": ""}}}},
    }
    timeline = {
        "data": {
            "search_by_raw_query": {
                "search_timeline": {
                    "timeline": {
                        "instructions": [
                            {
                                "moduleItems": [
                                    {
                                        "entryId": "tweet-55",
                                        "content": {"itemContent": {"tweet_results": {"result": tweet}}},
                                    }
                                ]
                            }
                        ]
                    }
                }
            }
        }
    }
    results = parse_graphql_search(timeline)
    assert len(results) == 1
    assert results[0].url == ""
    assert results[0].author is None
    assert results[0].snippet == "module tweet text"


def test_api_results_without_username_have_empty_url() -> None:
    payload = {"data": [{"id": "9", "text": "hi", "author_id": "404"}]}
    results = parse_api_search(payload)
    assert results[0].url == ""
    assert results[0].author is None


def test_json_object_with_entries_and_no_tweet_is_skipped() -> None:
    assert parse_graphql_search({"data": {"search_by_raw_query": {"search_timeline": {"timeline": {"instructions": [{"entry": {"content": {"x": 1}}}, "junk"]}}}}}) == []
    assert parse_graphql_search(json.loads('{"data": null}')) == []
