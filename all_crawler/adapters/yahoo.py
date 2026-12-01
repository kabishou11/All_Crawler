from __future__ import annotations

from urllib.parse import urlencode, urljoin

from bs4 import BeautifulSoup, Tag

from all_crawler.adapters.base import BaseAdapter
from all_crawler.browser import PageFetcher, open_fetcher
from all_crawler.config import AppConfig
from all_crawler.exceptions import FetchError
from all_crawler.models import PageContent, SearchQuery, SearchResult
from all_crawler.text import html_to_text, title_from_link

YAHOO_RESULT_SELECTORS = (
    'a[data-matarget="algo"]',
    "li div.compTitle a",
    "div#web li h3 a",
    "ol.searchCenterMiddle li h3 a",
    "div#results h3 a",
)


def is_yahoo_sitelink(link: Tag) -> bool:
    target = (link.get("data-matarget") or "").strip().lower()
    if target.startswith("algo-ql") or "sitelink" in target:
        return True
    classes = " ".join(link.get("class") or []).lower()
    if "sitelink" in classes:
        return True
    for parent in link.parents:
        if not isinstance(parent, Tag):
            continue
        parent_classes = " ".join(parent.get("class") or []).lower()
        parent_id = (parent.get("id") or "").lower()
        if "sitelink" in parent_classes or "sitelink" in parent_id:
            return True
    return False


def parse_yahoo_html(html: str, *, platform: str = "yahoo") -> list[SearchResult]:
    soup = BeautifulSoup(html or "", "lxml")
    seen: set[str] = set()
    results: list[SearchResult] = []
    for selector in YAHOO_RESULT_SELECTORS:
        for link in soup.select(selector):
            if is_yahoo_sitelink(link):
                continue
            href = (link.get("href") or "").strip()
            title = title_from_link(link)
            if not href.startswith("http") or href in seen:
                continue
            if "yahoo.com" in href and "/search" in href:
                continue
            seen.add(href)
            snippet = ""
            parent = link.find_parent("li")
            if parent is not None:
                text_node = parent.select_one("span") or parent.select_one("p")
                if text_node is not None:
                    snippet = text_node.get_text(" ", strip=True)
            results.append(
                SearchResult(platform=platform, title=title or href, url=href, snippet=snippet)
            )
        if results:
            break
    return results


def yahoo_search_url(
    base_url: str,
    query: str,
    *,
    page: int,
    language: str,
    region: str,
) -> str:
    params = {
        "p": query,
        "b": page * 10 + 1,
        "vl": f"lang_{language}",
    }
    if region:
        params["ei"] = "UTF-8"
        params["fr2"] = "sa"
    return f"{base_url}?{urlencode(params)}"


class YahooAdapter(BaseAdapter):
    name = "yahoo"

    def __init__(self, config: AppConfig, fetcher: PageFetcher | None = None):
        self.config = config
        self._fetcher = fetcher

    def planned_urls(self, query: SearchQuery) -> list[str]:
        pages = min(self.config.yahoo.max_pages, max(1, (query.limit + 9) // 10))
        language = query.language or self.config.yahoo.language
        region = query.region or self.config.yahoo.region
        return [
            yahoo_search_url(
                self.config.yahoo.base_url,
                query.text,
                page=page,
                language=language,
                region=region,
            )
            for page in range(pages)
        ]

    def search(self, query: SearchQuery) -> list[SearchResult]:
        planned = self.planned_urls(query)
        if query.dry_run:
            return [
                SearchResult(
                    platform=self.name,
                    title="[dry-run] Yahoo search page",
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
                collected.extend(parse_yahoo_html(html))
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
        if query.follow_links or self.config.yahoo.follow_links:
            unique = self._attach_page_text(unique)
        return unique

    def _attach_page_text(self, results: list[SearchResult]) -> list[SearchResult]:
        with open_fetcher(self.config, self._fetcher) as fetcher:
            for item in results:
                try:
                    html = fetcher.get(item.url)
                except FetchError:
                    continue
                item.snippet = html_to_text(html, limit=500)
        return results

    def fetch(self, url: str) -> PageContent | None:
        absolute = urljoin(url, url)
        with open_fetcher(self.config, self._fetcher) as fetcher:
            html = fetcher.get(absolute)
        return PageContent(url=absolute, title="", text=html_to_text(html))
