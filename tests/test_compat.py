from all_crawler.compat import run_legacy


def test_legacy_bing_requires_query() -> None:
    assert run_legacy("bing", []) == 2


def test_legacy_bing_dry_run() -> None:
    assert run_legacy("bing", ["--query", "example", "--dry-run"]) == 0
