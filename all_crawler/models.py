"""Data models shared by every adapter, the CLI, and the MCP server."""

from __future__ import annotations

from collections.abc import Mapping
from dataclasses import asdict, dataclass, field
from typing import Any

from all_crawler.exceptions import QueryError

MAX_LIMIT = 1000


@dataclass(slots=True)
class SearchQuery:
    """A validated search request.

    ``dry_run`` asks adapters to describe the planned requests without touching
    the network. ``follow_links`` asks Selenium adapters to also fetch each
    result page and fill in a page title and snippet.
    """

    text: str
    limit: int = 10
    region: str | None = None
    language: str | None = None
    since: str | None = None
    until: str | None = None
    dry_run: bool = False
    follow_links: bool = False
    extra: dict[str, Any] = field(default_factory=dict)

    def __post_init__(self) -> None:
        if not isinstance(self.limit, int) or isinstance(self.limit, bool):
            raise QueryError("limit must be an integer")
        if self.limit < 1:
            raise QueryError("limit must be >= 1")
        if self.limit > MAX_LIMIT:
            raise QueryError(f"limit must be <= {MAX_LIMIT}")
        if isinstance(self.text, str):
            self.text = self.text.strip()
        if not self.text:
            raise QueryError("query text is required")


@dataclass(slots=True)
class SearchResult:
    platform: str
    title: str
    url: str
    snippet: str = ""
    author: str | None = None
    published_at: str | None = None
    metadata: dict[str, Any] = field(default_factory=dict)

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


@dataclass(slots=True)
class PageContent:
    url: str
    title: str
    text: str
    metadata: dict[str, Any] = field(default_factory=dict)

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


def results_to_dicts(results: list[SearchResult]) -> list[Mapping[str, Any]]:
    return [item.to_dict() for item in results]
