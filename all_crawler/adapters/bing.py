from __future__ import annotations

import base64
from urllib.parse import parse_qs, unquote, urlencode, urljoin, urlparse

from bs4 import BeautifulSoup, Tag

from all_crawler.adapters.base import BaseAdapter
from all_crawler.browser import PageFetcher, open_fetcher
from all_crawler.config import AppConfig
from all_crawler.exceptions import FetchError
from all_crawler.models import PageContent, SearchQuery, SearchResult
from all_crawler.text import html_to_text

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
    payload = unquote(raw)
    if payload.startswith("a1"):
        payload = payload[2:]
    padded = payload + "=" * ((4 - len(payload) % 4) % 4)
    try:
        decoded = base64.urlsafe_b64decode(padded.encode("ascii")).decode("utf-8")
    except (ValueError, UnicodeDecodeError):
        return None
    if decoded.startswith("http://") or decoded.startswith("https://"):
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
    if text.startswith("http://") or text.startswith("https://"):
        return text
    host = text.split("/", 1)[0]
    if "." in host and not text.startswith("/"):
        return f"https://{text}"
    return None


def unwrap_bing_href(href: str, link: Tag | None = None) -> str:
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
    heading = " ".join(
        node.get_text(" ", strip=True)
        for node in item.find_all(["h2", "h1", "span"])[:6]
    )
    combined = f"{blob[:200]} {heading}".lower()
    if "recommended for you" in combined or combined.strip().startswith("sponsored"):
        return False
    return True


def parse_bing_html(html: str, *, platform: str = "bing") -> list[SearchResult]:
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
        results.append(
            SearchResult(platform=platform, title=title or href, url=href, snippet=snippet)
        )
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
                html = fetcher.get(url, ready_css=BING_READY_SELECTORS)
                collected.extend(parse_bing_html(html))
                if is_bing_no_results(html):
                    break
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
