"""Bing HTML adapter (Selenium-rendered results, organic results only)."""

from __future__ import annotations

import base64
from urllib.parse import parse_qs, unquote, urlencode, urlparse

from bs4 import BeautifulSoup, Tag

from all_crawler.adapters.base import PaginatedSearchAdapter
from all_crawler.browser import PageFetcher
from all_crawler.config import AppConfig
from all_crawler.models import SearchQuery, SearchResult

BING_READY_SELECTORS = (
    "#b_results li.b_algo",
    "#b_results li.b_no",
)
_SKIP_CLASSES = frozenset({"b_ad", "b_adLastChild", "b_ans", "b_no"})


def is_bing_no_results(html: str) -> bool:
    soup = BeautifulSoup(html or "", "lxml")
    if soup.select("#b_results li.b_algo"):
        return False
    return soup.select_one("#b_results li.b_no") is not None


def _decode_bing_u_param(href: str) -> str | None:
    parsed = urlparse(href)
    if "/ck/a" not in (parsed.path or href):
        return None
    raw = (parse_qs(parsed.query).get("u") or [""])[0]
    if not raw:
        return None
    payload = unquote(raw).removeprefix("a1")
    padded = payload + "=" * ((4 - len(payload) % 4) % 4)
    try:
        decoded = base64.urlsafe_b64decode(padded.encode("ascii")).decode("utf-8")
    except (ValueError, UnicodeDecodeError):
        return None
    if decoded.startswith(("http://", "https://")):
        return decoded
    return None


def _cite_destination(link: Tag) -> str | None:
    parent = link.find_parent("li")
    if parent is None:
        return None
    cite = parent.select_one("cite")
    if cite is None:
        return None
    text = cite.get_text(" ", strip=True)
    text = text.replace(" › ", "/").replace("›", "/").replace(" > ", "/")
    text = text.split()[0] if text else ""
    if text.startswith(("http://", "https://")):
        return text
    host = text.split("/", 1)[0]
    if "." in host and not text.startswith("/"):
        return f"https://{text}"
    return None


def unwrap_bing_href(href: str, link: Tag | None = None) -> str:
    """Decode Bing ``/ck/a`` redirect URLs back to the destination URL."""
    href = (href or "").strip()
    recovered = _decode_bing_u_param(href)
    if recovered:
        return recovered
    if "/ck/a" in href and link is not None:
        cited = _cite_destination(link)
        if cited:
            return cited
    return href


def _is_organic_algo(item: Tag) -> bool:
    classes = set(item.get("class") or [])
    if "b_algo" not in classes:
        return False
    if classes & _SKIP_CLASSES:
        return False
    blob = " ".join(item.stripped_strings)
    heading = " ".join(node.get_text(" ", strip=True) for node in item.find_all(["h2", "h1", "span"])[:6])
    combined = f"{blob[:200]} {heading}".lower()
    return not ("recommended for you" in combined or combined.strip().startswith("sponsored"))


def parse_bing_html(html: str, *, platform: str = "bing") -> list[SearchResult]:
    """Extract organic results from a Bing SERP snapshot (pure, no network)."""
    soup = BeautifulSoup(html or "", "lxml")
    if is_bing_no_results(html):
        return []
    seen: set[str] = set()
    results: list[SearchResult] = []
    for item in soup.select("#b_results li.b_algo"):
        if not _is_organic_algo(item):
            continue
        link = item.select_one("h2 a[href]") or item.select_one("a[href]")
        if link is None:
            continue
        href = unwrap_bing_href((link.get("href") or "").strip(), link)
        title = link.get_text(" ", strip=True)
        if not href.startswith("http") or href in seen:
            continue
        if "bing.com/ck/a" in href:
            continue
        seen.add(href)
        snippet = ""
        caption = item.select_one("p") or item.select_one(".b_caption")
        if caption is not None:
            snippet = caption.get_text(" ", strip=True)
        results.append(SearchResult(platform=platform, title=title or href, url=href, snippet=snippet))
    return results


def bing_search_url(base_url: str, query: str, *, region: str, page: int, since: str | None, until: str | None) -> str:
    text = query
    if since and until:
        text = f"{query} daterange:{since}-{until}"
    params = {"q": text, "first": page * 10 + 1, "cc": region}
    return f"{base_url}?{urlencode(params)}"


class BingAdapter(PaginatedSearchAdapter):
    name = "bing"
    dry_run_title = "[dry-run] Bing search page"
    ready_css = BING_READY_SELECTORS

    def __init__(self, config: AppConfig, fetcher: PageFetcher | None = None):
        super().__init__(config, fetcher)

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

    def parse_html(self, html: str) -> list[SearchResult]:
        return parse_bing_html(html)

    def should_stop(self, html: str) -> bool:
        return is_bing_no_results(html)

    def follow_links_enabled(self) -> bool:
        return self.config.bing.follow_links
