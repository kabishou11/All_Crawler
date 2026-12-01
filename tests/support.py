from collections.abc import Sequence


class StaticFetcher:
    def __init__(self, html: str):
        self.html = html
        self.urls: list[str] = []
        self.ready_css: list[Sequence[str] | None] = []

    def get(self, url: str, ready_css: Sequence[str] | None = None) -> str:
        self.urls.append(url)
        self.ready_css.append(ready_css)
        return self.html
