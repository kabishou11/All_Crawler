from __future__ import annotations

from dataclasses import fields

import pytest

from all_crawler.exceptions import QueryError
from all_crawler.models import PageContent, SearchQuery, SearchResult, results_to_dicts


def test_search_query_strips_text_and_defaults() -> None:
    query = SearchQuery(text="  hello  ")
    assert query.text == "hello"
    assert query.limit == 10
    assert query.dry_run is False


@pytest.mark.parametrize("limit", [0, -1, 1001, "5", True, 1.5])
def test_search_query_rejects_bad_limit(limit) -> None:
    with pytest.raises(QueryError, match="limit"):
        SearchQuery(text="hello", limit=limit)


@pytest.mark.parametrize("text", ["", "   ", None])
def test_search_query_requires_text(text) -> None:
    with pytest.raises(QueryError, match="query text"):
        SearchQuery(text=text)


def test_models_to_dict_roundtrip() -> None:
    result = SearchResult(platform="bing", title="T", url="https://example.com", snippet="S", metadata={"k": 1})
    data = result.to_dict()
    assert data["metadata"] == {"k": 1}
    assert {field.name for field in fields(SearchResult)} <= set(data)
    assert results_to_dicts([result])[0]["title"] == "T"
    page = PageContent(url="https://example.com", title="T", text="body")
    assert page.to_dict()["text"] == "body"
