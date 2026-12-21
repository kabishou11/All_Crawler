"""Adapter protocol and shared search/fetch helpers.

``PaginatedSearchAdapter`` owns the pagination → parse → dedupe → limit →
optional follow-links loop so each site adapter only implements:

* ``planned_urls(query)`` — deterministic list of pages to visit (also used by
  ``--dry-run``, which must never open a socket)
* ``parse_html(html)`` — pure function turning one page into ``SearchResult``s
* ``should_stop(html)`` — optional early stop (e.g. a "no results" marker)

Keeping that loop in one place means behaviour stays identical across sites
and is exercised once by the shared tests.
"""

from __future__ import annotations

from collections.abc import Sequence
from typing import Protocol, runtime_checkable
from urllib.parse import urlparse

from all_crawler.browser import PageFetcher, open_fetcher
from all_crawler.config import AppConfig
from all_crawler.exceptions import AdapterError, FetchError
from all_crawler.models import PageContent, SearchQuery, SearchResult
from all_crawler.text import html_to_text, page_title


@runtime_checkable
class Adapter(Protocol):
    name: str

    def search(self, query: SearchQuery) -> list[SearchResult]:
        ...

    def fetch(self, url: str) -> PageContent | None:
        ...


def is_http_url(url: str) -> bool:
    parsed = urlparse((url or "").strip())
    return parsed.scheme in {"http", "https"} and bool(parsed.netloc)


def ensure_http_url(url: str) -> str:
    candidate = (url or "").strip()
    if not is_http_url(candidate):
        raise AdapterError(f"Refusing to fetch non-http(s) URL: {url!r}")
    return candidate


def dedupe_and_limit(results: Sequence[SearchResult], limit: int) -> list[SearchResult]:
    unique: list[SearchResult] = []
    seen: set[str] = set()
    for item in results:
        if not item.url or item.url in seen:
            continue
        seen.add(item.url)
        unique.append(item)
        if len(unique) >= limit:
            break
    return unique


def fetch_page(fetcher: PageFetcher, url: str) -> PageContent:
    absolute = ensure_http_url(url)
    html = fetcher.get(absolute)
    return PageContent(url=absolute, title=page_title(html), text=html_to_text(html))


def attach_page_text(
    results: list[SearchResult],
    config: AppConfig,
    fetcher: PageFetcher | None,
) -> list[SearchResult]:
    """Fetch each result page and attach its title (metadata) and snippet.

    Pages that fail to load are left untouched; a single dead link must not
    abort the whole search.
    """
    with open_fetcher(config, fetcher) as page_fetcher:
        for item in results:
            if not is_http_url(item.url):
                continue
            try:
                page = fetch_page(page_fetcher, item.url)
            except FetchError:
                continue
            if page.text:
                item.snippet = page.text[:500]
            if page.title:
                item.metadata["page_title"] = page.title
    return results


class BaseAdapter:
    name = "base"

    def fetch(self, url: str) -> PageContent | None:
        return None


class PaginatedSearchAdapter(BaseAdapter):
    """Generic multi-page HTML search adapter."""

    name = "base"
    dry_run_title = "[dry-run] search page"
    ready_css: Sequence[str] | None = None

    def __init__(self, config: AppConfig, fetcher: PageFetcher | None = None):
        self.config = config
        self._fetcher = fetcher

    # --- hooks -----------------------------------------------------------
    def planned_urls(self, query: SearchQuery) -> list[str]:
        raise NotImplementedError

    def parse_html(self, html: str) -> list[SearchResult]:
        raise NotImplementedError

    def should_stop(self, html: str) -> bool:
        return False

    def follow_links_enabled(self) -> bool:
        return False

    # --- orchestration ---------------------------------------------------
    def dry_run_results(self, planned: Sequence[str]) -> list[SearchResult]:
        return [
            SearchResult(
                platform=self.name,
                title=self.dry_run_title,
                url=url,
                snippet="No network request was made.",
                metadata={"dry_run": True},
            )
            for url in planned
        ]

    def search(self, query: SearchQuery) -> list[SearchResult]:
        planned = self.planned_urls(query)
        if query.dry_run:
            return self.dry_run_results(planned)
        collected: list[SearchResult] = []
        with open_fetcher(self.config, self._fetcher) as fetcher:
            for url in planned:
                html = fetcher.get(url, ready_css=self.ready_css)
                collected.extend(self.parse_html(html))
                if self.should_stop(html):
                    break
                if len(collected) >= query.limit:
                    break
        unique = dedupe_and_limit(collected, query.limit)
        if query.follow_links or self.follow_links_enabled():
            unique = attach_page_text(unique, self.config, self._fetcher)
        return unique

    def fetch(self, url: str) -> PageContent | None:
        with open_fetcher(self.config, self._fetcher) as fetcher:
            return fetch_page(fetcher, url)
