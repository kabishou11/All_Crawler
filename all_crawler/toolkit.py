"""High-level facade used by the CLI and the MCP server."""

from __future__ import annotations

from all_crawler.config import AppConfig, load_config
from all_crawler.exceptions import AdapterError
from all_crawler.models import PageContent, SearchQuery, SearchResult
from all_crawler.registry import AdapterRegistry


class Toolkit:
    def __init__(self, config: AppConfig | None = None, registry: AdapterRegistry | None = None):
        self.config = config or load_config()
        self.registry = registry or AdapterRegistry(self.config)

    @classmethod
    def from_path(cls, path: str | None) -> Toolkit:
        return cls(load_config(path))

    def adapters(self) -> list[dict[str, str]]:
        return self.registry.describe()

    def search(
        self,
        platform: str,
        text: str,
        *,
        limit: int = 10,
        region: str | None = None,
        language: str | None = None,
        since: str | None = None,
        until: str | None = None,
        dry_run: bool = False,
        follow_links: bool = False,
    ) -> list[SearchResult]:
        adapter = self.registry.get(platform)
        query = SearchQuery(
            text=text,
            limit=limit,
            region=region,
            language=language,
            since=since,
            until=until,
            dry_run=dry_run,
            follow_links=follow_links,
        )
        return adapter.search(query)

    def fetch(self, platform: str, url: str) -> PageContent:
        adapter = self.registry.get(platform)
        page = adapter.fetch(url)
        if page is None:
            raise AdapterError(f"{platform} does not implement fetch()")
        return page
