from all_crawler.adapters.bing import BingAdapter, parse_bing_html
from all_crawler.models import SearchQuery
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
