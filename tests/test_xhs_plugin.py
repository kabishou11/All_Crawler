from __future__ import annotations

from pathlib import Path

from all_crawler.adapters.xhs import XhsAdapter, looks_like_spider_xhs
from all_crawler.config import config_from_mapping
from all_crawler.exceptions import PluginNotConfigured
from all_crawler.models import SearchQuery
from all_crawler.toolkit import Toolkit


def test_xhs_dry_run_without_plugin(app_config) -> None:
    adapter = XhsAdapter(app_config)
    results = adapter.search(SearchQuery(text="notes", limit=1, dry_run=True))
    assert results[0].metadata["configured"] is False
    assert "plugin" in results[0].snippet.lower()


def test_xhs_live_without_plugin_raises(app_config) -> None:
    adapter = XhsAdapter(app_config)
    try:
        adapter.search(SearchQuery(text="notes", limit=1))
        assert False, "expected PluginNotConfigured"
    except PluginNotConfigured:
        pass


def test_refuses_spider_xhs_tree(tmp_path: Path) -> None:
    static = tmp_path / "static"
    static.mkdir()
    (static / "xhs_xray.js").write_text("/* not shipped */\n", encoding="utf-8")
    assert looks_like_spider_xhs(tmp_path)
    cfg = config_from_mapping(
        {"xhs": {"enabled": True, "plugin_path": str(tmp_path), "plugin_module": "ignored"}}
    )
    try:
        XhsAdapter(cfg).search(SearchQuery(text="q", limit=1))
        assert False, "expected PluginNotConfigured"
    except PluginNotConfigured as exc:
        assert "Spider_XHS" in str(exc)


def test_loads_example_wrapper() -> None:
    cfg = config_from_mapping(
        {
            "xhs": {
                "enabled": True,
                "plugin_module": "xhs_local_plugin",
                "plugin_path": str(Path("examples").resolve()),
            }
        }
    )
    results = Toolkit(cfg).search("xhs", "topic", dry_run=True)
    assert results[0].platform == "xhs"
    assert "wrapper" in results[0].title
