from __future__ import annotations

import pytest

from all_crawler.adapters.base import (
    dedupe_and_limit,
    ensure_http_url,
    fetch_page,
    is_http_url,
)
from all_crawler.adapters.bing import (
    BING_READY_SELECTORS,
    BingAdapter,
    bing_search_url,
    parse_bing_html,
    unwrap_bing_href,
)
from all_crawler.adapters.yahoo import YahooAdapter, parse_yahoo_html, yahoo_search_url
from all_crawler.browser import SeleniumFetcher
from all_crawler.config import config_from_mapping
from all_crawler.exceptions import AdapterError, FetchError
from all_crawler.models import SearchQuery, SearchResult
from all_crawler.toolkit import Toolkit
from tests.support import MappingFetcher, StaticFetcher


def test_url_helpers() -> None:
    assert is_http_url("https://example.com/a")
    assert is_http_url("http://example.com")
    assert not is_http_url("file:///etc/passwd")
    assert not is_http_url("javascript:alert(1)")
    assert not is_http_url("")
    assert ensure_http_url(" https://example.com ") == "https://example.com"
    with pytest.raises(AdapterError, match="non-http"):
        ensure_http_url("ftp://example.com/file")


def test_dedupe_and_limit() -> None:
    items = [
        SearchResult(platform="bing", title="a", url="https://a"),
        SearchResult(platform="bing", title="a2", url="https://a"),
        SearchResult(platform="bing", title="", url=""),
        SearchResult(platform="bing", title="b", url="https://b"),
        SearchResult(platform="bing", title="c", url="https://c"),
    ]
    unique = dedupe_and_limit(items, 2)
    assert [item.url for item in unique] == ["https://a", "https://b"]
    assert dedupe_and_limit([], 5) == []


def test_fetch_page_extracts_title_and_text() -> None:
    html = (
        "<html><head><title>  Apache   License </title><style>.x{}</style></head>"
        "<body><nav>skip</nav><p>Hello world</p><script>bad()</script></body></html>"
    )
    page = fetch_page(StaticFetcher(html), "https://example.com/apache")
    assert page.url == "https://example.com/apache"
    assert page.title == "Apache License"
    assert "Hello world" in page.text
    assert "bad()" not in page.text


def test_bing_planned_urls_pagination_regions_and_dates() -> None:
    cfg = config_from_mapping({"bing": {"max_pages": 3, "regions": ["US", "DE"]}})
    adapter = BingAdapter(cfg)
    query = SearchQuery(text="apache license", limit=15, since="20250101", until="20251231")
    urls = adapter.planned_urls(query)
    assert len(urls) == 4
    assert "first=1" in urls[0] and "first=11" in urls[1]
    assert "cc=US" in urls[0] and "cc=DE" in urls[2]
    assert "daterange%3A20250101-20251231" in urls[0]
    assert "first=21" not in urls[2]  # limit 15 -> only 2 pages per region
    regional = adapter.planned_urls(SearchQuery(text="q", limit=5, region="FR"))
    assert len(regional) == 1
    assert "cc=FR" in regional[0]


def test_bing_search_url_without_dates() -> None:
    url = bing_search_url("https://www.bing.com/search", "cats", region="US", page=1, since=None, until=None)
    assert "q=cats" in url
    assert "first=11" in url
    assert "daterange" not in url
    partial = bing_search_url("https://www.bing.com/search", "cats", region="US", page=0, since="20250101", until=None)
    assert "daterange" not in partial


def test_bing_pagination_stops_when_limit_reached(app_config, fixtures_dir) -> None:
    html = (fixtures_dir / "bing_results.html").read_text(encoding="utf-8")
    cfg = config_from_mapping({"bing": {"max_pages": 3}, "request_delay_seconds": 0})
    fetcher = StaticFetcher(html)
    adapter = BingAdapter(cfg, fetcher=fetcher)
    results = adapter.search(SearchQuery(text="apache", limit=2))
    assert len(results) == 2
    assert len(fetcher.urls) == 1  # limit reached after the first page
    assert fetcher.ready_css == [BING_READY_SELECTORS]


def test_bing_pagination_walks_pages_until_limit(app_config, fixtures_dir) -> None:
    html = (fixtures_dir / "bing_results.html").read_text(encoding="utf-8")
    cfg = config_from_mapping({"bing": {"max_pages": 3}, "request_delay_seconds": 0})
    fetcher = StaticFetcher(html)
    adapter = BingAdapter(cfg, fetcher=fetcher)
    results = adapter.search(SearchQuery(text="apache", limit=25))
    assert len(results) == 2  # duplicates across pages are removed
    assert len(fetcher.urls) == 3


def test_bing_no_results_marker_stops_pagination(fixtures_dir) -> None:
    html = (fixtures_dir / "bing_no_results.html").read_text(encoding="utf-8")
    cfg = config_from_mapping({"bing": {"max_pages": 5}, "request_delay_seconds": 0})
    fetcher = StaticFetcher(html)
    adapter = BingAdapter(cfg, fetcher=fetcher)
    results = adapter.search(SearchQuery(text="apache", limit=50))
    assert results == []
    assert len(fetcher.urls) == 1


def test_bing_follow_links_attaches_page_title_and_snippet(fixtures_dir) -> None:
    html = (fixtures_dir / "bing_results.html").read_text(encoding="utf-8")
    cfg = config_from_mapping({"bing": {"max_pages": 1}, "request_delay_seconds": 0})
    adapter = BingAdapter(cfg)
    planned = adapter.planned_urls(SearchQuery(text="apache", limit=2))
    pages = {
        planned[0]: html,
        "https://example.com/apache": (
            "<html><head><title>Apache License Page</title></head><body><p>Full page text here.</p></body></html>"
        ),
    }
    fetcher = MappingFetcher(pages)
    adapter = BingAdapter(cfg, fetcher=fetcher)
    results = adapter.search(SearchQuery(text="apache", limit=2, follow_links=True))
    assert len(results) == 2
    assert results[0].metadata["page_title"] == "Apache License Page"
    assert "Full page text here." in results[0].snippet
    # example.org page failed to load -> result kept, snippet untouched
    assert "page_title" not in results[1].metadata
    assert results[1].snippet


def test_bing_fetch_and_invalid_url(app_config, fixtures_dir) -> None:
    html = (fixtures_dir / "bing_results.html").read_text(encoding="utf-8")
    adapter = BingAdapter(app_config, fetcher=StaticFetcher(html))
    page = adapter.fetch("https://example.com/apache")
    assert page.title == "example - Bing"
    assert "Apache License" in page.text
    with pytest.raises(AdapterError):
        adapter.fetch("file:///etc/passwd")


def test_bing_href_decoding_edge_cases() -> None:
    assert unwrap_bing_href("https://example.com/direct") == "https://example.com/direct"
    bad = "https://www.bing.com/ck/a?u=a1!!!not-base64!!!"
    assert unwrap_bing_href(bad) == bad
    no_u = "https://www.bing.com/ck/a?p=1"
    assert unwrap_bing_href(no_u) == no_u


def test_bing_cite_fallback_for_ck_redirect() -> None:
    html = """
    <ol id="b_results">
      <li class="b_algo">
        <h2><a href="https://www.bing.com/ck/a?p=abc">Cited Title</a></h2>
        <cite>https://docs.example.com › guide › intro</cite>
        <p>snippet</p>
      </li>
    </ol>
    """
    results = parse_bing_html(html)
    assert results
    assert results[0].url == "https://docs.example.com/guide/intro"


def test_bing_cite_without_protocol_and_relative_skips() -> None:
    html = """
    <ol id="b_results">
      <li class="b_algo">
        <h2><a href="https://www.bing.com/ck/a?p=abc">Bare Cite</a></h2>
        <cite>www.example.com/path</cite>
      </li>
      <li class="b_algo">
        <h2><a href="/relative">Relative</a></h2>
      </li>
      <li class="b_algo"><h2>No link</h2></li>
    </ol>
    """
    results = parse_bing_html(html)
    assert [item.url for item in results] == ["https://www.example.com/path"]


def test_bing_cite_with_blank_or_relative_is_ignored() -> None:
    html = """
    <ol id="b_results">
      <li class="b_algo">
        <h2><a href="https://www.bing.com/ck/a?p=abc">Broken Cite</a></h2>
        <cite> /no/domain </cite>
      </li>
    </ol>
    """
    assert parse_bing_html(html) == []


def test_yahoo_planned_urls_language_region_pagination() -> None:
    cfg = config_from_mapping({"yahoo": {"max_pages": 3, "language": "en", "region": "US"}})
    adapter = YahooAdapter(cfg)
    urls = adapter.planned_urls(SearchQuery(text="cats", limit=15, language="zh", region="CN"))
    assert len(urls) == 2
    assert "vl=lang_zh" in urls[0]
    assert "b=1" in urls[0] and "b=11" in urls[1]
    assert "p=cats" in urls[0]
    no_region = yahoo_search_url("https://search.yahoo.com/search", "cats", page=0, language="en", region="")
    assert "ei=" not in no_region
    assert "fr2=" not in no_region


def test_yahoo_search_and_follow_links(fixtures_dir) -> None:
    search_html = (fixtures_dir / "yahoo_results.html").read_text(encoding="utf-8")
    pages = {
        "https://example.com/yahoo-one": "<html><head><title>One</title></head><body><p>One body</p></body></html>",
    }
    fetcher = MappingFetcher(pages)

    class AnySearchFetcher(MappingFetcher):
        def get(self, url, ready_css=None):
            if "search.yahoo.com" in url:
                return search_html
            return super().get(url, ready_css)

    fetcher = AnySearchFetcher(pages)
    cfg = config_from_mapping({"yahoo": {"max_pages": 1}, "request_delay_seconds": 0})
    adapter = YahooAdapter(cfg, fetcher=fetcher)
    results = adapter.search(SearchQuery(text="cats", limit=2, follow_links=True))
    assert len(results) == 2
    assert results[0].metadata["page_title"] == "One"
    assert "One body" in results[0].snippet
    assert "page_title" not in results[1].metadata


def test_yahoo_skips_yahoo_search_links_and_empty_html() -> None:
    assert parse_yahoo_html("") == []
    html = """
    <div id="web"><ol>
      <li><h3><a href="https://search.yahoo.com/search?p=next">Next</a></h3></li>
      <li><h3><a href="https://example.com/ok">Okay</a></h3><span>Snippet</span></li>
    </ol></div>
    """
    results = parse_yahoo_html(html)
    assert [item.url for item in results] == ["https://example.com/ok"]
    assert results[0].snippet == "Snippet"


def test_yahoo_fetch(app_config, fixtures_dir) -> None:
    html = (fixtures_dir / "yahoo_results.html").read_text(encoding="utf-8")
    adapter = YahooAdapter(app_config, fetcher=StaticFetcher(html))
    page = adapter.fetch("https://example.com/page")
    assert page.title == "example - Yahoo Search"
    assert "Yahoo result one" in page.text


def test_base_adapter_and_toolkit_fetch(monkeypatch, app_config, fixtures_dir) -> None:
    html = (fixtures_dir / "bing_results.html").read_text(encoding="utf-8")
    toolkit = Toolkit(app_config)
    toolkit.registry._adapters["bing"] = BingAdapter(app_config, fetcher=StaticFetcher(html))
    page = toolkit.fetch("bing", "https://example.com/apache")
    assert page.title == "example - Bing"
    with pytest.raises(AdapterError, match="does not implement fetch"):
        toolkit.fetch("x", "https://example.com")


def test_selenium_fetcher_import_and_reject() -> None:
    # SeleniumFetcher is exported from browser and used by open_fetcher.
    assert SeleniumFetcher is not None
    with pytest.raises(FetchError):
        SeleniumFetcher(config_from_mapping({})).get("https://example.com")
