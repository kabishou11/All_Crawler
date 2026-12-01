from all_crawler.adapters.yahoo import YahooAdapter, parse_yahoo_html
from all_crawler.models import SearchQuery
from tests.support import StaticFetcher


def test_parse_yahoo_fixture(fixtures_dir) -> None:
    html = (fixtures_dir / "yahoo_results.html").read_text(encoding="utf-8")
    results = parse_yahoo_html(html)
    urls = [item.url for item in results]
    assert urls == ["https://example.com/yahoo-one", "https://example.com/yahoo-two"]


def test_yahoo_adapter_injected_fetcher(app_config, fixtures_dir) -> None:
    html = (fixtures_dir / "yahoo_results.html").read_text(encoding="utf-8")
    fetcher = StaticFetcher(html)
    adapter = YahooAdapter(app_config, fetcher=fetcher)
    results = adapter.search(SearchQuery(text="cats", limit=10))
    assert len(results) == 2
    assert "p=cats" in fetcher.urls[0]
