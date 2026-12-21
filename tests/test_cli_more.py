from __future__ import annotations

import json

import pytest

from all_crawler.cli import run


def _write_secret_config(tmp_path):
    cfg = tmp_path / "cfg.yaml"
    cfg.write_text('x:\n  bearer_token: "${ALL_CRAWLER_X_BEARER_TOKEN}"\n', encoding="utf-8")
    return cfg


def test_config_table_is_human_readable(tmp_path, monkeypatch, capsys) -> None:
    monkeypatch.setenv("ALL_CRAWLER_X_BEARER_TOKEN", "super-secret-token-value")
    cfg = _write_secret_config(tmp_path)
    assert run(["config", "--config", str(cfg)]) == 0
    out = capsys.readouterr().out
    assert "x.mode" in out
    assert "browser.headless" in out
    assert "super-secret-token-value" not in out
    assert "su***ue" in out
    assert not out.lstrip().startswith("{")


def test_config_json_flag(tmp_path, monkeypatch, capsys) -> None:
    monkeypatch.setenv("ALL_CRAWLER_X_BEARER_TOKEN", "super-secret-token-value")
    cfg = _write_secret_config(tmp_path)
    assert run(["config", "--json", "--config", str(cfg)]) == 0
    view = json.loads(capsys.readouterr().out)
    assert view["x"]["mode"] == "api"
    assert view["x"]["bearer_token"] == "su***ue"
    assert view["source_path"] == str(cfg)
    assert run(["config", "--json"]) == 0
    assert json.loads(capsys.readouterr().out)["source_path"] is None
    assert "browser" in view and "xhs" in view


def test_config_option_before_and_after_subcommand(tmp_path, capsys) -> None:
    cfg = tmp_path / "custom.yaml"
    cfg.write_text("bing:\n  max_pages: 7\n", encoding="utf-8")
    assert run(["--config", str(cfg), "config"]) == 0
    before = capsys.readouterr().out
    assert "bing.max_pages" in before
    assert "7" in before
    assert run(["config", "--config", str(cfg)]) == 0
    after = capsys.readouterr().out
    assert before == after
    assert run(["search", "bing", "q", "--dry-run", "--config", str(cfg)]) == 0
    assert "bing.com/search" in capsys.readouterr().out
    assert run(["adapters", "--config", str(cfg)]) == 0
    assert "bing" in capsys.readouterr().out


def test_adapters_json(capsys) -> None:
    assert run(["adapters", "--json"]) == 0
    rows = json.loads(capsys.readouterr().out)
    assert [row["name"] for row in rows] == ["bing", "yahoo", "x", "xhs"]
    assert rows[3]["status"] == "optional-plugin"


def test_missing_config_exits_two(tmp_path, capsys) -> None:
    assert run(["--config", str(tmp_path / "missing.yaml"), "adapters"]) == 2
    assert "config file not found" in capsys.readouterr().err


def test_invalid_yaml_config_exits_two(tmp_path, capsys) -> None:
    cfg = tmp_path / "bad.yaml"
    cfg.write_text("bing: [unclosed\n", encoding="utf-8")
    assert run(["adapters", "--config", str(cfg)]) == 2
    assert "error:" in capsys.readouterr().err


def test_search_dry_run_csv_stdout(capsys) -> None:
    assert run(["search", "bing", "apache license", "--dry-run", "--limit", "1", "--format", "csv"]) == 0
    out = capsys.readouterr().out
    assert out.startswith("platform,title,url,snippet,author,published_at")
    assert "bing" in out
    assert "dry-run" in out


def test_search_out_json_file(tmp_path, capsys) -> None:
    target = tmp_path / "nested" / "results.json"
    assert run(["search", "yahoo", "cats", "--dry-run", "--out", str(target)]) == 0
    assert str(target) in capsys.readouterr().out
    payload = json.loads(target.read_text(encoding="utf-8"))
    assert payload[0]["platform"] == "yahoo"


def test_search_out_csv_file_detected_by_extension(tmp_path, capsys) -> None:
    target = tmp_path / "results.csv"
    assert run(["search", "bing", "cats", "--dry-run", "--out", str(target)]) == 0
    assert capsys.readouterr().out.strip() == str(target)
    text = target.read_text(encoding="utf-8-sig")
    assert text.startswith("platform,title,url")
    assert "https://www.bing.com/search" in text


def test_search_format_csv_with_json_extension(tmp_path, capsys) -> None:
    target = tmp_path / "results.json"
    assert run(["search", "bing", "cats", "--dry-run", "--format", "csv", "--out", str(target)]) == 0
    assert target.read_text(encoding="utf-8-sig").startswith("platform,title,url")


@pytest.mark.parametrize("limit", ["0", "-3"])
def test_search_bad_limit_exits_two(limit, capsys) -> None:
    assert run(["search", "bing", "cats", "--dry-run", "--limit", limit]) == 2
    assert "limit" in capsys.readouterr().err


def test_search_empty_query_exits_two(capsys) -> None:
    assert run(["search", "bing", "   ", "--dry-run"]) == 2
    assert "query text is required" in capsys.readouterr().err


def test_search_x_dry_run_since_until(capsys) -> None:
    args = ["search", "x", "python", "--dry-run", "--since", "2026-01-02", "--until", "20260103", "--format", "json"]
    assert run(args) == 0
    payload = json.loads(capsys.readouterr().out)
    params = payload[0]["metadata"]["params"]
    assert params["start_time"] == "2026-01-02T00:00:00Z"
    assert params["end_time"] == "2026-01-03T00:00:00Z"


def test_demo_json_and_csv(capsys) -> None:
    assert run(["demo", "--platform", "bing", "--limit", "2", "--format", "json"]) == 0
    payload = json.loads(capsys.readouterr().out)
    assert len(payload) == 2
    assert all(item["platform"] == "bing" for item in payload)
    assert run(["demo", "--platform", "x", "--format", "csv"]) == 0
    out = capsys.readouterr().out
    assert out.startswith("platform,title,url")
    assert "x" in out
    assert run(["demo", "--platform", "all", "--limit", "5"]) == 0
    assert "bing" in capsys.readouterr().out


def test_demo_bad_limit_and_bad_platform(capsys) -> None:
    assert run(["demo", "--limit", "0"]) == 2
    assert "limit" in capsys.readouterr().err
    assert run(["demo", "--platform", "nope"]) == 2
    capsys.readouterr()


def test_demo_empty_results_after_limit(monkeypatch, capsys) -> None:
    monkeypatch.setattr("all_crawler.cli.demo_results", lambda platform: [])
    assert run(["demo", "--platform", "bing"]) == 0
    assert "(no results)" in capsys.readouterr().out


def test_doctor_human_and_json(capsys) -> None:
    assert run(["doctor"]) == 0
    out = capsys.readouterr().out
    assert "All_Crawler doctor" in out
    assert "adapters:" in out
    assert "x " in out
    assert run(["doctor", "--json"]) == 0
    report = json.loads(capsys.readouterr().out)
    assert report["python"]["ok"] is True
    assert "xhs" in report["adapters"]


def test_mcp_command_delegates(monkeypatch) -> None:
    calls = {}

    def fake_stdio(config_path=None):
        calls["config"] = config_path

    monkeypatch.setattr("all_crawler.mcp_server.run_stdio", fake_stdio)
    assert run(["mcp", "--config", "my.yaml"]) == 0
    assert calls["config"] == "my.yaml"


def test_mcp_command_bad_config_exits_two(tmp_path, capsys) -> None:
    assert run(["mcp", "--config", str(tmp_path / "missing.yaml")]) == 2
    assert "config file not found" in capsys.readouterr().err


def test_subcommand_help_exits_zero(capsys) -> None:
    for command in ("search", "config", "adapters", "doctor", "demo", "mcp"):
        assert run([command, "--help"]) == 0
    assert "--dry-run" in capsys.readouterr().out


def test_main_entrypoint() -> None:
    from all_crawler.cli import main

    assert main(["--version"]) == 0


def test_demo_results_sequence_is_sliceable(monkeypatch, capsys) -> None:
    # 4 demo results overall; limit 3 must trim without hitting the parser again.
    assert run(["demo", "--platform", "all", "--limit", "3", "--format", "json"]) == 0
    payload = json.loads(capsys.readouterr().out)
    assert len(payload) == 3
