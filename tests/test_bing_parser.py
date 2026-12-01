from all_crawler.adapters.bing import (
    BING_READY_SELECTORS,
    BingAdapter,
    is_bing_no_results,
    parse_bing_html,
    unwrap_bing_href,
)
from all_crawler.models import SearchQuery
from all_crawler.text import looks_like_challenge
from tests.support import StaticFetcher


def test_parse_bing_fixture(fixtures_dir) -> None:
    html = (fixtures_dir / "bing_results.html").read_text(encoding="utf-8")
    results = parse_bing_html(html)
    assert [item.url for item in results] == [
        "https://example.com/apache",
        "https://example.org/notice",
    ]
    assert "permissive" in results[0].snippet


def test_bing_adapter_uses_injected_fetcher(app_config, fixtures_dir) -> None:
    html = (fixtures_dir / "bing_results.html").read_text(encoding="utf-8")
    fetcher = StaticFetcher(html)
    adapter = BingAdapter(app_config, fetcher=fetcher)
    results = adapter.search(SearchQuery(text="apache", limit=10))
    assert len(results) == 2
    assert fetcher.urls
    assert "q=apache" in fetcher.urls[0]


def test_bing_dry_run_does_not_fetch(app_config, fixtures_dir) -> None:
    fetcher = StaticFetcher("should-not-be-read")
    adapter = BingAdapter(app_config, fetcher=fetcher)
    results = adapter.search(SearchQuery(text="apache", limit=5, dry_run=True))
    assert results[0].metadata["dry_run"] is True
    assert fetcher.urls == []


def test_bing_no_results_ignores_recommended_and_sponsored(fixtures_dir) -> None:
    html = (fixtures_dir / "bing_no_results.html").read_text(encoding="utf-8")
    assert is_bing_no_results(html) is True
    results = parse_bing_html(html)
    assert results == []
    blob = " ".join(item.title for item in results)
    assert "Marine" not in blob
    assert "waitress" not in blob


def test_bing_adapter_empty_on_no_results_page(app_config, fixtures_dir) -> None:
    html = (fixtures_dir / "bing_no_results.html").read_text(encoding="utf-8")
    fetcher = StaticFetcher(html)
    adapter = BingAdapter(app_config, fetcher=fetcher)
    results = adapter.search(SearchQuery(text="Apache License 2.0", limit=5))
    assert results == []
    assert fetcher.ready_css
    assert fetcher.ready_css[0] == BING_READY_SELECTORS


def test_bing_unwraps_ck_redirect_and_skips_ads(fixtures_dir) -> None:
    html = (fixtures_dir / "bing_ck_redirect.html").read_text(encoding="utf-8")
    results = parse_bing_html(html)
    assert [item.url for item in results] == [
        "https://www.apache.org/licenses/LICENSE-2.0",
        "https://example.org/notice",
    ]
    assert all("bing.com/ck/a" not in item.url for item in results)
    assert all("ads.example" not in item.url for item in results)


def test_unwrap_bing_href_from_u_param() -> None:
    href = (
        "https://www.bing.com/ck/a?!&&p=abc"
        "&u=a1aHR0cHM6Ly93d3cuYXBhY2hlLm9yZy9saWNlbnNlcy9MSUNFTlNFLTIuMA&ntb=1"
    )
    assert unwrap_bing_href(href) == "https://www.apache.org/licenses/LICENSE-2.0"


def test_no_results_html_is_not_classified_as_challenge(fixtures_dir) -> None:
    html = (fixtures_dir / "bing_no_results.html").read_text(encoding="utf-8")
    assert looks_like_challenge("Apache License 2.0 - Search", html) is False
