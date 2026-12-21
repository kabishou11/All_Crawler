"""Yahoo HTML adapter (Selenium-rendered results, sitelinks filtered out)."""

from __future__ import annotations

from urllib.parse import urlencode

from bs4 import BeautifulSoup, Tag

from all_crawler.adapters.base import PaginatedSearchAdapter
from all_crawler.browser import PageFetcher
from all_crawler.config import AppConfig
from all_crawler.models import SearchQuery, SearchResult
from all_crawler.text import title_from_link

YAHOO_RESULT_SELECTORS = (
    'a[data-matarget="algo"]',
    "li div.compTitle a",
    "div#web li h3 a",
    "ol.searchCenterMiddle li h3 a",
    "div#results h3 a",
)


def is_yahoo_sitelink(link: Tag) -> bool:
    """True when the anchor lives inside a Yahoo sitelink block."""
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
    """Extract main results from a Yahoo SERP snapshot (pure, no network)."""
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
            results.append(SearchResult(platform=platform, title=title or href, url=href, snippet=snippet))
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


class YahooAdapter(PaginatedSearchAdapter):
    name = "yahoo"
    dry_run_title = "[dry-run] Yahoo search page"

    def __init__(self, config: AppConfig, fetcher: PageFetcher | None = None):
        super().__init__(config, fetcher)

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

    def parse_html(self, html: str) -> list[SearchResult]:
        return parse_yahoo_html(html)

    def follow_links_enabled(self) -> bool:
        return self.config.yahoo.follow_links
