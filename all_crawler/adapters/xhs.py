"""Optional Xiaohongshu adapter.

This module does not scrape Xiaohongshu, crack signatures, or ship
Spider_XHS source. It only loads a user-supplied plugin module.
"""

from __future__ import annotations

import importlib
import sys
from pathlib import Path

from all_crawler.adapters.base import Adapter, BaseAdapter
from all_crawler.config import AppConfig
from all_crawler.exceptions import PluginNotConfigured
from all_crawler.models import PageContent, SearchQuery, SearchResult

PLUGIN_HELP = (
    "Xiaohongshu is an optional plugin. All_Crawler does not ship Spider_XHS "
    "source, signature scripts, or login bypass. To enable it: (1) keep a local "
    "checkout you are allowed to run, (2) write a thin wrapper that exposes "
    "create_adapter(config) -> Adapter, (3) set ALL_CRAWLER_XHS_PLUGIN_MODULE "
    "and optionally ALL_CRAWLER_XHS_PLUGIN_PATH. Cookies must come from your "
    "own account via ALL_CRAWLER_XHS_COOKIE. See docs/xhs-plugin.md."
)


def looks_like_spider_xhs(path: Path) -> bool:
    markers = [
        path / "static" / "xhs_xray.js",
        path / "apis" / "xhs_pc_apis.py",
        path / "xhs_utils" / "xhs_util.py",
    ]
    return any(marker.is_file() for marker in markers)


class XhsAdapter(BaseAdapter):
    name = "xhs"

    def __init__(self, config: AppConfig, plugin: Adapter | None = None):
        self.config = config
        self._plugin = plugin

    def search(self, query: SearchQuery) -> list[SearchResult]:
        plugin = self._plugin if self._plugin is not None else load_xhs_plugin(self.config)
        if plugin is None:
            if query.dry_run:
                return [
                    SearchResult(
                        platform=self.name,
                        title="[dry-run] Xiaohongshu plugin is not configured",
                        url="https://www.xiaohongshu.com/",
                        snippet=PLUGIN_HELP,
                        metadata={"dry_run": True, "configured": False},
                    )
                ]
            raise PluginNotConfigured(PLUGIN_HELP)
        return plugin.search(query)

    def fetch(self, url: str) -> PageContent | None:
        plugin = self._plugin if self._plugin is not None else load_xhs_plugin(self.config)
        if plugin is None:
            raise PluginNotConfigured(PLUGIN_HELP)
        return plugin.fetch(url)


def load_xhs_plugin(config: AppConfig) -> Adapter | None:
    settings = config.xhs
    if not settings.enabled and not settings.plugin_module and not settings.plugin_path:
        return None
    plugin_path = Path(settings.plugin_path).expanduser() if settings.plugin_path else None
    if plugin_path and plugin_path.exists() and looks_like_spider_xhs(plugin_path):
        raise PluginNotConfigured(
            "The path looks like a Spider_XHS checkout. All_Crawler will not import "
            "that tree (it is unlicensed here and includes signature scripts). "
            "Write your own wrapper module and set ALL_CRAWLER_XHS_PLUGIN_MODULE "
            "to that wrapper. " + PLUGIN_HELP
        )
    module_name = settings.plugin_module
    if not module_name:
        if settings.enabled:
            raise PluginNotConfigured(PLUGIN_HELP)
        return None
    if plugin_path:
        path_str = str(plugin_path)
        if path_str not in sys.path:
            sys.path.insert(0, path_str)
    try:
        module = importlib.import_module(module_name)
    except Exception as exc:
        raise PluginNotConfigured(f"Could not import XHS plugin {module_name!r}: {exc}") from exc
    factory = getattr(module, "create_adapter", None)
    if not callable(factory):
        raise PluginNotConfigured(
            f"Plugin {module_name!r} must expose create_adapter(config) -> Adapter."
        )
    plugin = factory(config)
    if not isinstance(plugin, Adapter):
        search = getattr(plugin, "search", None)
        if not callable(search):
            raise PluginNotConfigured("XHS plugin object has no search() method.")
    return plugin
