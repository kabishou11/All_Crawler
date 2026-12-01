from __future__ import annotations

import json

from all_crawler.cli import run
from all_crawler import __version__


def test_help_exits_zero(capsys) -> None:
    assert run(["--help"]) == 0
    assert "search" in capsys.readouterr().out


def test_version(capsys) -> None:
    assert run(["--version"]) == 0
    assert capsys.readouterr().out.strip() == __version__


def test_no_command_prints_help(capsys) -> None:
    assert run([]) == 0
    out = capsys.readouterr().out
    assert "all-crawler" in out
    assert "search" in out


def test_adapters_lists_builtin(capsys) -> None:
    assert run(["adapters"]) == 0
    out = capsys.readouterr().out
    assert "bing" in out
    assert "yahoo" in out
    assert "x" in out
    assert "xhs" in out


def test_search_bing_dry_run_json(capsys) -> None:
    assert run(["search", "bing", "apache license", "--dry-run", "--limit", "2", "--format", "json"]) == 0
    payload = json.loads(capsys.readouterr().out)
    assert payload
    assert payload[0]["metadata"]["dry_run"] is True
    assert "bing.com/search" in payload[0]["url"]
    assert "apache+license" in payload[0]["url"] or "apache" in payload[0]["url"]


def test_search_x_dry_run_without_live_network(capsys) -> None:
    assert run(["search", "x", "from:ada", "--dry-run", "--format", "json"]) == 0
    payload = json.loads(capsys.readouterr().out)
    assert payload[0]["metadata"]["dry_run"] is True


def test_unknown_platform_fails() -> None:
    assert run(["search", "google", "q", "--dry-run"]) == 1
