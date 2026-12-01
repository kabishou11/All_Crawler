from __future__ import annotations

from dataclasses import dataclass, field, asdict
from typing import Any, Mapping


@dataclass(slots=True)
class SearchQuery:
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
        if self.limit < 1:
            raise ValueError("limit must be >= 1")
        self.text = (self.text or "").strip()
        if not self.text:
            raise ValueError("query text is required")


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
