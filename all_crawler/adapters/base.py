from __future__ import annotations

from typing import Protocol, runtime_checkable

from all_crawler.models import PageContent, SearchQuery, SearchResult


@runtime_checkable
class Adapter(Protocol):
    name: str

    def search(self, query: SearchQuery) -> list[SearchResult]:
        ...

    def fetch(self, url: str) -> PageContent | None:
        ...


class BaseAdapter:
    name = "base"

    def fetch(self, url: str) -> PageContent | None:
        return None
