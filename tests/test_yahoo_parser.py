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


def test_yahoo_skips_sitelinks_and_keeps_main_urls(fixtures_dir) -> None:
    html = (fixtures_dir / "yahoo_sitelinks.html").read_text(encoding="utf-8")
    results = parse_yahoo_html(html)
    urls = [item.url for item in results]
    assert urls == [
        "https://www.apache.org/licenses/LICENSE-2.0",
        "https://opensource.org/license/apache-2-0",
    ]
    assert "httpd.apache.org" not in " ".join(urls)
    assert "apply-license" not in " ".join(urls)
    assert "portals.apache.org" not in " ".join(urls)
    assert results[0].title == "Apache License, Version 2.0 | Apache Software Foundation"
    assert "0" not in {item.title for item in results}
    assert "License" not in {item.title for item in results}


def test_yahoo_titles_drop_site_and_breadcrumb(fixtures_dir) -> None:
    html = (fixtures_dir / "yahoo_smeared_title.html").read_text(encoding="utf-8")
    results = parse_yahoo_html(html)
    assert [item.url for item in results] == [
        "https://www.apache.org/licenses/LICENSE-2.0",
        "https://en.wikipedia.org/wiki/Apache_License",
    ]
    assert results[0].title == "Apache License 2.0"
    assert results[1].title == "Apache License"
    assert "https://" not in results[0].title
    assert "›" not in results[0].title
    assert "The Apache Software Foundation" not in results[0].title
