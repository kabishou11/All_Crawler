from __future__ import annotations

from all_crawler.compat import run_legacy


def test_legacy_no_query_prints_help(capsys) -> None:
    assert run_legacy("yahoo", []) == 2
    captured = capsys.readouterr()
    assert "Deprecated entry point" in captured.out
    assert "all-crawler search yahoo" in captured.err


def test_legacy_positional_and_flags(capsys) -> None:
    argv = [
        "apache license",
        "--dry-run",
        "--limit",
        "1",
        "--region",
        "US",
        "--language",
        "en",
        "--follow-links",
        "--config",
        "config.example.yaml",
    ]
    assert run_legacy("yahoo", argv) == 0
    out = capsys.readouterr().out
    assert "search.yahoo.com/search" in out
    assert "lang_en" in out


def test_legacy_bad_limit(capsys) -> None:
    assert run_legacy("bing", ["--query", "example", "--limit", "0", "--dry-run"]) == 2
    assert "limit" in capsys.readouterr().err
