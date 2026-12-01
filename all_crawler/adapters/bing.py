from __future__ import annotations

from urllib.parse import urlencode, urljoin

from bs4 import BeautifulSoup

from all_crawler.adapters.base import BaseAdapter
from all_crawler.browser import PageFetcher, open_fetcher
from all_crawler.config import AppConfig
from all_crawler.exceptions import FetchError
from all_crawler.models import PageContent, SearchQuery, SearchResult
from all_crawler.text import html_to_text

BING_RESULT_SELECTORS = (
    "li.b_algo h2 a",
    "ol#b_results h2 a",
    "li.b_algo a[href][h]",
)


def parse_bing_html(html: str, *, platform: str = "bing") -> list[SearchResult]:
    soup = BeautifulSoup(html or "", "lxml")
    seen: set[str] = set()
    results: list[SearchResult] = []
    for selector in BING_RESULT_SELECTORS:
        for link in soup.select(selector):
            href = (link.get("href") or "").strip()
            title = link.get_text(" ", strip=True)
            if not href.startswith("http") or href in seen:
                continue
            seen.add(href)
            snippet = ""
            parent = link.find_parent("li")
            if parent is not None:
                caption = parent.select_one("p") or parent.select_one(".b_caption")
                if caption is not None:
                    snippet = caption.get_text(" ", strip=True)
            results.append(
                SearchResult(platform=platform, title=title or href, url=href, snippet=snippet)
            )
        if results:
            break
    return results


def bing_search_url(base_url: str, query: str, *, region: str, page: int, since: str | None, until: str | None) -> str:
    text = query
    if since and until:
        text = f"{query} daterange:{since}-{until}"
    params = {"q": text, "first": page * 10 + 1, "cc": region}
    return f"{base_url}?{urlencode(params)}"


class BingAdapter(BaseAdapter):
    name = "bing"

    def __init__(self, config: AppConfig, fetcher: PageFetcher | None = None):
        self.config = config
        self._fetcher = fetcher

    def planned_urls(self, query: SearchQuery) -> list[str]:
        regions = [query.region] if query.region else list(self.config.bing.regions)
        pages = min(self.config.bing.max_pages, max(1, (query.limit + 9) // 10))
        urls: list[str] = []
        for region in regions:
            for page in range(pages):
                urls.append(
                    bing_search_url(
                        self.config.bing.base_url,
                        query.text,
                        region=region,
                        page=page,
                        since=query.since,
                        until=query.until,
                    )
                )
        return urls

    def search(self, query: SearchQuery) -> list[SearchResult]:
        planned = self.planned_urls(query)
        if query.dry_run:
            return [
                SearchResult(
                    platform=self.name,
                    title="[dry-run] Bing search page",
                    url=url,
                    snippet="No network request was made.",
                    metadata={"dry_run": True},
                )
                for url in planned
            ]
        collected: list[SearchResult] = []
        with open_fetcher(self.config, self._fetcher) as fetcher:
            for url in planned:
                html = fetcher.get(url)
                collected.extend(parse_bing_html(html))
                if len(collected) >= query.limit:
                    break
        unique: list[SearchResult] = []
        seen: set[str] = set()
        for item in collected:
            if item.url in seen:
                continue
            seen.add(item.url)
            unique.append(item)
            if len(unique) >= query.limit:
                break
        if query.follow_links or self.config.bing.follow_links:
            unique = self._attach_page_text(unique, fetcher=self._fetcher)
        return unique

    def _attach_page_text(
        self, results: list[SearchResult], fetcher: PageFetcher | None
    ) -> list[SearchResult]:
        with open_fetcher(self.config, fetcher or self._fetcher) as page_fetcher:
            for item in results:
                try:
                    page = self._fetch_with(page_fetcher, item.url)
                except FetchError:
                    continue
                if page:
                    item.snippet = page.text[:500]
                    item.metadata["page_title"] = page.title
        return results

    def _fetch_with(self, fetcher: PageFetcher, url: str) -> PageContent:
        html = fetcher.get(url)
        return PageContent(url=url, title="", text=html_to_text(html), metadata={})

    def fetch(self, url: str) -> PageContent | None:
        absolute = urljoin(url, url)
        with open_fetcher(self.config, self._fetcher) as fetcher:
            html = fetcher.get(absolute)
        return PageContent(url=absolute, title="", text=html_to_text(html))
