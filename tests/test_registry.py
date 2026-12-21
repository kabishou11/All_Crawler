import pytest

from all_crawler.exceptions import AdapterError
from all_crawler.registry import AdapterRegistry
from all_crawler.toolkit import Toolkit


def test_aliases(app_config) -> None:
    registry = AdapterRegistry(app_config)
    assert registry.resolve("twitter") == "x"
    assert registry.resolve("xiaohongshu") == "xhs"
    assert registry.get("bing").name == "bing"
    assert registry.names() == ["bing", "x", "xhs", "yahoo"]


def test_unknown_adapter(app_config) -> None:
    registry = AdapterRegistry(app_config)
    with pytest.raises(AdapterError, match="google"):
        registry.get("google")


def test_toolkit_lists_four_rows(app_config) -> None:
    rows = Toolkit(app_config).adapters()
    names = {row["name"] for row in rows}
    assert names == {"bing", "yahoo", "x", "xhs"}
