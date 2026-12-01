from __future__ import annotations

import os
from pathlib import Path

from all_crawler.config import config_from_mapping, load_config, load_env_file, mask_secret, public_view


def test_env_expansion(monkeypatch) -> None:
    monkeypatch.setenv("ALL_CRAWLER_X_BEARER_TOKEN", "secret-token-value")
    cfg = config_from_mapping({"x": {"bearer_token": "${ALL_CRAWLER_X_BEARER_TOKEN}"}})
    assert cfg.x.bearer_token == "secret-token-value"
    view = public_view(cfg)
    assert "secret-token-value" not in view["x"]["bearer_token"]
    assert mask_secret("secret-token-value").startswith("se")


def test_default_env_placeholder(monkeypatch) -> None:
    monkeypatch.delenv("ALL_CRAWLER_X_BEARER_TOKEN", raising=False)
    cfg = config_from_mapping({"x": {"bearer_token": "${ALL_CRAWLER_X_BEARER_TOKEN:-}"}})
    assert cfg.x.bearer_token == ""


def test_example_yaml_loads() -> None:
    example = Path("config.example.yaml")
    assert example.is_file()
    cfg = load_config(str(example))
    assert cfg.bing.max_pages == 3
    assert cfg.x.mode == "api"
    assert cfg.xhs.enabled is False


def test_env_file_does_not_override(tmp_path, monkeypatch) -> None:
    monkeypatch.setenv("ALL_CRAWLER_X_BEARER_TOKEN", "from-process")
    env_file = tmp_path / ".env"
    env_file.write_text("ALL_CRAWLER_X_BEARER_TOKEN=from-file\n", encoding="utf-8")
    load_env_file(env_file)
    assert os.environ["ALL_CRAWLER_X_BEARER_TOKEN"] == "from-process"
