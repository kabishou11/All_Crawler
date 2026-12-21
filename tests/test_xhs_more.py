from __future__ import annotations

import sys
import uuid

import pytest

from all_crawler.adapters.xhs import PLUGIN_HELP, XhsAdapter, load_xhs_plugin
from all_crawler.config import config_from_mapping
from all_crawler.exceptions import PluginNotConfigured
from all_crawler.models import PageContent, SearchQuery, SearchResult
from all_crawler.toolkit import Toolkit


def _write_plugin(tmp_path, source: str) -> tuple[str, str]:
    module_name = f"xhs_test_{uuid.uuid4().hex}"
    (tmp_path / f"{module_name}.py").write_text(source, encoding="utf-8")
    return module_name, str(tmp_path)


def _cleanup(module_name: str, path: str) -> None:
    sys.modules.pop(module_name, None)
    while path in sys.path:
        sys.path.remove(path)


def test_enabled_without_module_raises_help(app_config) -> None:
    cfg = config_from_mapping({"xhs": {"enabled": True}})
    with pytest.raises(PluginNotConfigured) as excinfo:
        load_xhs_plugin(cfg)
    assert "optional plugin" in str(excinfo.value)


def test_missing_module_is_wrapped() -> None:
    cfg = config_from_mapping({"xhs": {"enabled": True, "plugin_module": "definitely_not_a_real_module_xyz"}})
    with pytest.raises(PluginNotConfigured, match="Could not import"):
        load_xhs_plugin(cfg)


def test_module_without_factory_is_rejected(tmp_path) -> None:
    name, path = _write_plugin(tmp_path, "VALUE = 1\n")
    try:
        cfg = config_from_mapping({"xhs": {"plugin_module": name, "plugin_path": path}})
        with pytest.raises(PluginNotConfigured, match="create_adapter"):
            load_xhs_plugin(cfg)
    finally:
        _cleanup(name, path)


def test_factory_object_without_search_is_rejected(tmp_path) -> None:
    name, path = _write_plugin(tmp_path, "def create_adapter(config):\n    return object()\n")
    try:
        cfg = config_from_mapping({"xhs": {"plugin_module": name, "plugin_path": path}})
        with pytest.raises(PluginNotConfigured, match="no search"):
            load_xhs_plugin(cfg)
    finally:
        _cleanup(name, path)


def test_working_plugin_search_and_fetch(tmp_path) -> None:
    source = (
        "from all_crawler.models import SearchResult\n"
        "class Plugin:\n"
        "    def search(self, query):\n"
        "        return [SearchResult(platform='xhs', title='note', url='https://www.xiaohongshu.com/note/1')]\n"
        "    def fetch(self, url):\n"
        "        return None\n"
        "def create_adapter(config):\n"
        "    return Plugin()\n"
    )
    name, path = _write_plugin(tmp_path, source)
    try:
        cfg = config_from_mapping({"xhs": {"enabled": True, "plugin_module": name, "plugin_path": path}})
        results = XhsAdapter(cfg).search(SearchQuery(text="topic", limit=1))
        assert results[0].title == "note"
        assert XhsAdapter(cfg).fetch("https://www.xiaohongshu.com/note/1") is None
        assert path in sys.path  # plugin_path was added for the import
    finally:
        _cleanup(name, path)


def test_plugin_instance_injected(app_config) -> None:
    class Plugin:
        def search(self, query):
            return [SearchResult(platform="xhs", title="injected", url="https://example.com/1")]

        def fetch(self, url):
            return PageContent(url=url, title="t", text="body")

    adapter = XhsAdapter(app_config, plugin=Plugin())
    assert adapter.search(SearchQuery(text="q", limit=1))[0].title == "injected"
    assert adapter.fetch("https://example.com/1").text == "body"


def test_fetch_without_plugin_raises(app_config) -> None:
    with pytest.raises(PluginNotConfigured):
        XhsAdapter(app_config).fetch("https://www.xiaohongshu.com/explore/1")


@pytest.mark.parametrize(
    "marker",
    [
        ("static", "xhs_xray.js"),
        ("apis", "xhs_pc_apis.py"),
        ("xhs_utils", "xhs_util.py"),
    ],
)
def test_refuses_each_spider_xhs_marker(tmp_path, marker) -> None:
    folder, filename = marker
    (tmp_path / folder).mkdir()
    (tmp_path / folder / filename).write_text("// nope\n", encoding="utf-8")
    cfg = config_from_mapping({"xhs": {"plugin_module": "whatever", "plugin_path": str(tmp_path)}})
    with pytest.raises(PluginNotConfigured, match="Spider_XHS"):
        load_xhs_plugin(cfg)
    assert "plugin" in PLUGIN_HELP.lower()


def test_plugin_module_loaded_even_when_disabled_by_flag(tmp_path) -> None:
    source = (
        "from all_crawler.models import SearchResult\n"
        "class Plugin:\n"
        "    def search(self, query):\n"
        "        return [SearchResult(platform='xhs', title='x', url='https://example.com/x')]\n"
        "def create_adapter(config):\n"
        "    return Plugin()\n"
    )
    name, path = _write_plugin(tmp_path, source)
    try:
        cfg = config_from_mapping({"xhs": {"plugin_module": name, "plugin_path": path}})
        assert load_xhs_plugin(cfg) is not None
        results = Toolkit(cfg).search("xhs", "q", limit=1)
        assert results[0].title == "x"
    finally:
        _cleanup(name, path)
