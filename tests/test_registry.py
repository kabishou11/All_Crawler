from all_crawler.exceptions import AdapterError
from all_crawler.registry import AdapterRegistry
from all_crawler.toolkit import Toolkit


def test_aliases(app_config) -> None:
    registry = AdapterRegistry(app_config)
    assert registry.resolve("twitter") == "x"
    assert registry.resolve("xiaohongshu") == "xhs"
    assert registry.get("bing").name == "bing"


def test_unknown_adapter(app_config) -> None:
    registry = AdapterRegistry(app_config)
    try:
        registry.get("google")
        assert False, "expected AdapterError"
    except AdapterError as exc:
        assert "google" in str(exc)


def test_toolkit_lists_four_rows(app_config) -> None:
    rows = Toolkit(app_config).adapters()
    names = {row["name"] for row in rows}
    assert names == {"bing", "yahoo", "x", "xhs"}
