"""Template wrapper for a user-owned Xiaohongshu client.

Copy this file somewhere outside All_Crawler, implement search() using only
code and cookies you are allowed to use, then:

    export ALL_CRAWLER_XHS_PLUGIN_MODULE=xhs_local_plugin
    export ALL_CRAWLER_XHS_PLUGIN_PATH=/path/to/the/folder/containing/this/file

Do not import Spider_XHS signature scripts from this wrapper. All_Crawler
will refuse to import a tree that looks like Spider_XHS.
"""

from __future__ import annotations

from all_crawler.exceptions import PluginNotConfigured
from all_crawler.models import PageContent, SearchQuery, SearchResult


class UserXhsAdapter:
    name = "xhs"

    def __init__(self, config):
        self.config = config

    def search(self, query: SearchQuery) -> list[SearchResult]:
        cookie = self.config.xhs.cookie
        if query.dry_run:
            return [
                SearchResult(
                    platform="xhs",
                    title="[dry-run] user XHS wrapper",
                    url="https://www.xiaohongshu.com/",
                    snippet="Replace search() with your own authorized client.",
                    metadata={"cookie_present": bool(cookie)},
                )
            ]
        raise PluginNotConfigured(
            "This example wrapper does not call Xiaohongshu. "
            "Implement search() with your own authorized code and cookies."
        )

    def fetch(self, url: str) -> PageContent | None:
        return None


def create_adapter(config):
    return UserXhsAdapter(config)
