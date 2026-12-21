from collections.abc import Sequence

from all_crawler.exceptions import FetchError


class StaticFetcher:
    def __init__(self, html: str):
        self.html = html
        self.urls: list[str] = []
        self.ready_css: list[Sequence[str] | None] = []

    def get(self, url: str, ready_css: Sequence[str] | None = None) -> str:
        self.urls.append(url)
        self.ready_css.append(ready_css)
        return self.html


class MappingFetcher:
    """Returns per-URL HTML; missing URLs raise FetchError."""

    def __init__(self, pages: dict[str, str]):
        self.pages = pages
        self.urls: list[str] = []
        self.ready_css: list[Sequence[str] | None] = []

    def get(self, url: str, ready_css: Sequence[str] | None = None) -> str:
        self.urls.append(url)
        self.ready_css.append(ready_css)
        if url not in self.pages:
            raise FetchError(f"no fixture page for {url}")
        return self.pages[url]
