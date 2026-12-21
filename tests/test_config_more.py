from __future__ import annotations

import json
import os

import pytest

from all_crawler.config import (
    AppConfig,
    config_from_mapping,
    discover_config_path,
    load_config,
    load_env_file,
    load_yaml_file,
    mask_secret,
    public_view,
)
from all_crawler.exceptions import ConfigError


def test_invalid_sections_and_types_raise_config_error() -> None:
    with pytest.raises(ConfigError, match="root"):
        config_from_mapping([])  # type: ignore[arg-type]
    with pytest.raises(ConfigError, match="bing must be a mapping"):
        config_from_mapping({"bing": []})
    with pytest.raises(ConfigError, match="browser.timeout_seconds"):
        config_from_mapping({"browser": {"timeout_seconds": "abc"}})
    with pytest.raises(ConfigError, match="browser.timeout_seconds"):
        config_from_mapping({"browser": {"timeout_seconds": True}})
    with pytest.raises(ConfigError, match="request_delay_seconds"):
        config_from_mapping({"request_delay_seconds": "fast"})
    with pytest.raises(ConfigError, match="request_delay_seconds"):
        config_from_mapping({"request_delay_seconds": "nan"})
    with pytest.raises(ConfigError, match="browser.headless"):
        config_from_mapping({"browser": {"headless": "maybe"}})
    with pytest.raises(ConfigError, match="x.mode"):
        config_from_mapping({"x": {"mode": "scrape"}})
    with pytest.raises(ConfigError, match="bing.max_pages"):
        config_from_mapping({"bing": {"max_pages": 0}})
    with pytest.raises(ConfigError, match="bing.max_pages"):
        config_from_mapping({"bing": {"max_pages": 999}})
    with pytest.raises(ConfigError, match="request_delay_seconds"):
        config_from_mapping({"request_delay_seconds": -1})
    with pytest.raises(ConfigError, match="browser.window_width"):
        config_from_mapping({"browser": {"window_width": 10}})
    with pytest.raises(ConfigError, match="xhs.enabled"):
        config_from_mapping({"xhs": {"enabled": "sometimes"}})
    with pytest.raises(ConfigError, match="bing.regions"):
        config_from_mapping({"bing": {"regions": 5}})
    with pytest.raises(ConfigError, match="at least one region"):
        config_from_mapping({"bing": {"regions": ["", " "]}})


@pytest.mark.parametrize("value", [3.5, 3.0, True, "2.5"])
def test_integer_fields_reject_floats_booleans_and_fraction_strings(value) -> None:
    with pytest.raises(ConfigError, match="bing.max_pages"):
        config_from_mapping({"bing": {"max_pages": value}})


def test_string_fields_reject_collections() -> None:
    with pytest.raises(ConfigError, match="bing.base_url must be a string"):
        config_from_mapping({"bing": {"base_url": ["https://example.com"]}})
    with pytest.raises(ConfigError, match="user_agent must be a string"):
        config_from_mapping({"user_agent": {"ua": "x"}})
    with pytest.raises(ConfigError, match="browser.chrome_binary must be a string"):
        config_from_mapping({"browser": {"chrome_binary": {"path": "/bin/chrome"}}})


def test_coercion_and_defaults() -> None:
    cfg = config_from_mapping(
        {
            "request_delay_seconds": "0.25",
            "browser": {
                "headless": "off",
                "timeout_seconds": "30",
                "no_sandbox": "yes",
                "chrome_binary": " /bin/chrome ",
            },
            "bing": {"regions": "US, DE", "max_pages": "5", "follow_links": "true"},
            "yahoo": {"max_pages": 2, "follow_links": 1},
            "x": {"mode": "COOKIE", "cookie": "null"},
            "xhs": {"enabled": "on"},
        }
    )
    assert cfg.request_delay_seconds == 0.25
    assert cfg.browser.headless is False
    assert cfg.browser.timeout_seconds == 30
    assert cfg.browser.no_sandbox is True
    assert cfg.browser.chrome_binary == "/bin/chrome"
    assert cfg.bing.regions == ["US", "DE"]
    assert cfg.bing.max_pages == 5
    assert cfg.bing.follow_links is True
    assert cfg.yahoo.max_pages == 2
    assert cfg.yahoo.follow_links is True
    assert cfg.x.mode == "cookie"
    assert cfg.x.cookie == ""
    assert cfg.xhs.enabled is True

    defaults = config_from_mapping({"bing": {"regions": []}, "user_agent": "", "output_dir": "null"})
    assert defaults.bing.regions == ["US"]
    assert defaults.user_agent.startswith("Mozilla/5.0")
    assert defaults.output_dir == "./output"
    assert defaults.browser.no_sandbox is False


def test_public_view_masks_all_secrets_and_includes_fields() -> None:
    cfg = config_from_mapping(
        {
            "x": {
                "mode": "cookie",
                "bearer_token": "bearer-secret-value",
                "cookie": "auth_token=aaaaaaaa; ct0=bbbbbbbb",
                "web_bearer": "short",
            },
            "xhs": {"cookie": "xhs-secret-cookie-value", "plugin_module": "my_plugin"},
        }
    )
    view = public_view(cfg)
    blob = json.dumps(view)
    for secret in ("bearer-secret-value", "auth_token=aaaaaaaa", "xhs-secret-cookie-value"):
        assert secret not in blob
    assert view["x"]["bearer_token"] == "be***ue"
    assert view["x"]["web_bearer"] == "***"
    assert view["xhs"]["cookie"] == "xh***ue"
    assert view["x"]["graphql_endpoint"].startswith("https://twitter.com")
    assert view["browser"]["no_sandbox"] is False
    assert view["bing"]["follow_links"] is False
    assert view["yahoo"]["language"] == "en"
    assert mask_secret("") == ""


def test_dotenv_parser_features(tmp_path, monkeypatch) -> None:
    env_file = tmp_path / ".env"
    env_file.write_text(
        "\ufeff# comment\n"
        "PLAIN_KEY=plain-value  # inline comment\n"
        "export EXPORTED_KEY='quoted # not comment'\n"
        'DOUBLE_KEY="line\\nbreak"\n'
        "SPACED_KEY = spaced value \n"
        "EXISTING_KEY=from-file\n"
        "BAD_LINE_WITHOUT_EQUALS\n"
        "=nameless\n",
        encoding="utf-8",
    )
    for key in ("PLAIN_KEY", "EXPORTED_KEY", "DOUBLE_KEY", "SPACED_KEY", "EXISTING_KEY"):
        monkeypatch.delenv(key, raising=False)
    monkeypatch.setenv("EXISTING_KEY", "from-process")
    load_env_file(env_file)
    assert os.environ["PLAIN_KEY"] == "plain-value"
    assert os.environ["EXPORTED_KEY"] == "quoted # not comment"
    assert os.environ["DOUBLE_KEY"] == "line\nbreak"
    assert os.environ["SPACED_KEY"] == "spaced value"
    assert os.environ["EXISTING_KEY"] == "from-process"
    load_env_file(tmp_path / "missing.env")  # no-op


def test_env_expansion_defaults_and_neighbors(monkeypatch) -> None:
    monkeypatch.setenv("ALL_CRAWLER_X_BEARER_TOKEN", "tok-123456789")
    monkeypatch.delenv("ALL_CRAWLER_X_WEB_BEARER", raising=False)
    cfg = config_from_mapping(
        {
            "bing": {"regions": ["${ALL_CRAWLER_REGION:-DE}"]},
            "x": {
                "bearer_token": "${ALL_CRAWLER_X_BEARER_TOKEN}",
                "web_bearer": "${ALL_CRAWLER_X_WEB_BEARER:-fallback}",
                "cookie": "${ALL_CRAWLER_X_WEB_BEARER}",
            },
        }
    )
    assert cfg.bing.regions == ["DE"]
    assert cfg.x.bearer_token == "tok-123456789"
    assert cfg.x.web_bearer == "fallback"
    assert cfg.x.cookie == ""


def test_load_config_defaults_without_config_file(tmp_path, monkeypatch) -> None:
    monkeypatch.chdir(tmp_path)
    monkeypatch.delenv("ALL_CRAWLER_CONFIG", raising=False)
    cfg = load_config()
    assert cfg.source_path is None
    assert cfg.bing.max_pages == 3


def test_load_config_reads_cwd_yaml_and_dotenv(tmp_path, monkeypatch) -> None:
    monkeypatch.chdir(tmp_path)
    monkeypatch.delenv("ALL_CRAWLER_CONFIG", raising=False)
    monkeypatch.delenv("ALL_CRAWLER_X_BEARER_TOKEN", raising=False)
    (tmp_path / ".env").write_text("ALL_CRAWLER_X_BEARER_TOKEN=from-dotenv-token\n", encoding="utf-8")
    (tmp_path / "config.yaml").write_text(
        'x:\n  bearer_token: "${ALL_CRAWLER_X_BEARER_TOKEN}"\n', encoding="utf-8"
    )
    cfg = load_config()
    assert cfg.x.bearer_token == "from-dotenv-token"
    assert cfg.source_path == str(tmp_path / "config.yaml")


def test_explicit_and_env_config_discovery(tmp_path, monkeypatch) -> None:
    cfg = tmp_path / "cfg.yaml"
    cfg.write_text("yahoo:\n  max_pages: 2\n", encoding="utf-8")
    assert discover_config_path(str(cfg)) == cfg
    with pytest.raises(ConfigError, match="config file not found"):
        discover_config_path(str(tmp_path / "nope.yaml"))
    monkeypatch.setenv("ALL_CRAWLER_CONFIG", str(cfg))
    assert discover_config_path() == cfg
    monkeypatch.setenv("ALL_CRAWLER_CONFIG", str(tmp_path / "missing-env.yaml"))
    with pytest.raises(ConfigError, match="ALL_CRAWLER_CONFIG not found"):
        discover_config_path()


def test_yaml_errors_are_config_errors(tmp_path) -> None:
    bad = tmp_path / "bad.yaml"
    bad.write_text("bing: [unclosed\n", encoding="utf-8")
    with pytest.raises(ConfigError, match="could not parse YAML"):
        load_yaml_file(bad)
    scalar = tmp_path / "scalar.yaml"
    scalar.write_text("just-a-string\n", encoding="utf-8")
    with pytest.raises(ConfigError, match="YAML mapping"):
        load_yaml_file(scalar)
    with pytest.raises(ConfigError, match="could not read"):
        load_yaml_file(tmp_path / "missing.yaml")
    empty = tmp_path / "empty.yaml"
    empty.write_text("", encoding="utf-8")
    assert load_yaml_file(empty) == {}


def test_example_files_parse() -> None:
    yaml_text = __import__("pathlib").Path("config.example.yaml").read_text(encoding="utf-8")
    assert "no_sandbox" in yaml_text
    cfg: AppConfig = load_config("config.example.yaml", load_dotenv=False)
    assert cfg.x.mode == "api"
    assert cfg.browser.no_sandbox is False
