from __future__ import annotations

import json
import shutil
from pathlib import Path

import pytest

from all_crawler import doctor as doctor_module
from all_crawler.config import config_from_mapping
from all_crawler.demo import DEMO_PLATFORMS, all_demo_results, demo_results
from all_crawler.doctor import collect_doctor, format_doctor
from all_crawler.exceptions import AdapterError


def test_demo_results_for_each_platform() -> None:
    bing = demo_results("bing")
    yahoo = demo_results("yahoo")
    x = demo_results("x")
    assert [item.url for item in bing] == ["https://example.com/apache", "https://example.org/notice"]
    assert len(yahoo) == 2
    assert {item.metadata["source"] for item in x} == {"api_v2", "cookie_graphql"}
    assert len(demo_results("twitter")) == len(x)
    assert all_demo_results() == bing + yahoo + x
    assert DEMO_PLATFORMS == ("bing", "yahoo", "x")
    with pytest.raises(AdapterError, match="Unknown demo platform"):
        demo_results("google")


def test_doctor_report_never_leaks_secrets(monkeypatch) -> None:
    cfg = config_from_mapping(
        {
            "x": {
                "mode": "cookie",
                "cookie": "auth_token=secret-cookie-value; ct0=csrf-secret-value",
                "web_bearer": "Bearer super-secret-web-token",
            },
            "xhs": {"plugin_module": "my_wrapper"},
        }
    )
    report = collect_doctor(cfg)
    blob = json.dumps(report)
    for secret in ("secret-cookie-value", "csrf-secret-value", "super-secret-web-token"):
        assert secret not in blob
    assert report["adapters"]["x"]["ready"] is True
    assert "auth_token+ct0 cookies present" in report["adapters"]["x"]["detail"]
    assert report["adapters"]["xhs"]["ready"] is True
    assert "my_wrapper" in report["adapters"]["xhs"]["detail"]
    assert report["config"]["source"] == "(built-in defaults)"


def test_doctor_states(monkeypatch, tmp_path) -> None:
    monkeypatch.setattr(shutil, "which", lambda name: None)
    monkeypatch.setattr(doctor_module, "_has_module", lambda name: False)
    cfg = config_from_mapping(
        {
            "browser": {"chrome_binary": str(tmp_path / "no-chrome")},
            "x": {"mode": "api", "bearer_token": ""},
        }
    )
    report = collect_doctor(cfg)
    assert report["chrome"]["found"] is False
    assert report["chromedriver"]["found"] is False
    assert report["adapters"]["bing"]["ready"] is False
    assert report["adapters"]["x"] == {"ready": False, "detail": "api mode: bearer token missing"}
    assert report["adapters"]["xhs"]["ready"] is False
    text = format_doctor(report)
    assert "[!!] chrome" in text
    assert "not found" in text
    assert "not installed (optional)" in text
    assert "optional plugin not configured" in text

    chrome = tmp_path / "chrome"
    chrome.write_text("#!/bin/sh\n", encoding="utf-8")
    driver = tmp_path / "chromedriver"
    driver.write_text("#!/bin/sh\n", encoding="utf-8")
    monkeypatch.setattr(doctor_module, "_has_module", lambda name: True)
    cfg = config_from_mapping(
        {
            "browser": {"chrome_binary": str(chrome), "chromedriver": str(driver)},
            "x": {"mode": "cookie", "cookie": "auth_token=a; ct0=b", "web_bearer": ""},
        }
    )
    report = collect_doctor(cfg)
    assert report["chrome"]["path"] == str(chrome)
    assert report["chromedriver"]["path"] == str(driver)
    assert report["selenium"]["ok"] is True
    assert report["webdriver_manager"]["installed"] is True
    assert report["adapters"]["bing"]["ready"] is True
    assert report["adapters"]["x"]["ready"] is False
    assert "web bearer missing" in report["adapters"]["x"]["detail"]
    text = format_doctor(report)
    assert "[OK] chrome" in text
    assert "[OK] chromedriver" in text
    assert "installed" in text


def test_doctor_detects_chrome_on_path(monkeypatch) -> None:
    monkeypatch.setattr(shutil, "which", lambda name: "/usr/bin/google-chrome" if name == "google-chrome" else None)
    cfg = config_from_mapping({})
    assert doctor_module._find_chrome(cfg) == "/usr/bin/google-chrome"
    assert doctor_module._find_chromedriver(cfg) is None
    monkeypatch.setattr(shutil, "which", lambda name: "/usr/bin/chromedriver" if name == "chromedriver" else None)
    assert doctor_module._find_chromedriver(cfg) == "/usr/bin/chromedriver"


def test_doctor_detects_mac_chrome_path(monkeypatch) -> None:
    app = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
    monkeypatch.setattr(shutil, "which", lambda name: None)
    monkeypatch.setattr(Path, "is_file", lambda self: str(self) == app)
    cfg = config_from_mapping({})
    assert doctor_module._find_chrome(cfg) == app


def test_doctor_real_environment_smoke(app_config) -> None:
    report = collect_doctor(app_config)
    assert report["python"]["ok"] is True
    assert report["selenium"]["installed"] is True
    assert report["adapters"]["x"]["ready"] is True
    assert "[OK] selenium" in format_doctor(report)
