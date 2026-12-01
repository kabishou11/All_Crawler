from __future__ import annotations

from all_crawler.adapters.base import Adapter
from all_crawler.adapters.bing import BingAdapter
from all_crawler.adapters.x_twitter import XAdapter
from all_crawler.adapters.xhs import XhsAdapter
from all_crawler.adapters.yahoo import YahooAdapter
from all_crawler.config import AppConfig
from all_crawler.exceptions import AdapterError

ALIASES = {
    "bing": "bing",
    "yahoo": "yahoo",
    "x": "x",
    "twitter": "x",
    "xhs": "xhs",
    "xiaohongshu": "xhs",
}


class AdapterRegistry:
    def __init__(self, config: AppConfig, adapters: dict[str, Adapter] | None = None):
        self.config = config
        self._adapters = adapters or {
            "bing": BingAdapter(config),
            "yahoo": YahooAdapter(config),
            "x": XAdapter(config),
            "xhs": XhsAdapter(config),
        }

    def names(self) -> list[str]:
        return sorted(self._adapters)

    def resolve(self, name: str) -> str:
        key = ALIASES.get((name or "").strip().lower())
        if key is None:
            raise AdapterError(
                f"Unknown adapter {name!r}. Built-in: bing, yahoo, x. Optional: xhs."
            )
        return key

    def get(self, name: str) -> Adapter:
        return self._adapters[self.resolve(name)]

    def describe(self) -> list[dict[str, str]]:
        return [
            {
                "name": "bing",
                "status": "built-in",
                "notes": "Selenium Bing HTML search. No anti-bot bypass.",
            },
            {
                "name": "yahoo",
                "status": "built-in",
                "notes": "Selenium Yahoo HTML search. Stops on human-check pages.",
            },
            {
                "name": "x",
                "status": "built-in",
                "notes": "Official API v2 (bearer) or user-supplied cookie session.",
            },
            {
                "name": "xhs",
                "status": "optional-plugin",
                "notes": "Not bundled. Point a local wrapper at plugin_module.",
            },
        ]
