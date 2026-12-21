"""Environment diagnostics for ``all-crawler doctor``.

Every check reports a boolean or a path/boolean pair — never a secret value.
"""

from __future__ import annotations

import importlib.util
import platform
import shutil
import sys
from pathlib import Path
from typing import Any

from all_crawler.adapters.x_twitter import cookie_has_session
from all_crawler.config import AppConfig, load_config

CHROME_NAMES = (
    "google-chrome",
    "google-chrome-stable",
    "chromium",
    "chromium-browser",
    "chrome",
)
CHROME_MAC_PATHS = (
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/Applications/Chromium.app/Contents/MacOS/Chromium",
)


def _find_chrome(config: AppConfig) -> str | None:
    if config.browser.chrome_binary:
        configured = Path(config.browser.chrome_binary).expanduser()
        return str(configured) if configured.is_file() else None
    for name in CHROME_NAMES:
        found = shutil.which(name)
        if found:
            return found
    for candidate in CHROME_MAC_PATHS:
        if Path(candidate).is_file():
            return candidate
    return None


def _find_chromedriver(config: AppConfig) -> str | None:
    if config.browser.chromedriver:
        configured = Path(config.browser.chromedriver).expanduser()
        return str(configured) if configured.is_file() else None
    return shutil.which("chromedriver")


def _has_module(name: str) -> bool:
    try:
        return importlib.util.find_spec(name) is not None
    except (ImportError, ValueError):
        return False


def _x_status(config: AppConfig) -> dict[str, Any]:
    if config.x.mode == "cookie":
        cookie_ok = cookie_has_session(config.x.cookie)
        bearer_ok = bool(config.x.web_bearer)
        return {
            "ready": cookie_ok and bearer_ok,
            "detail": (
                "cookie mode: auth_token+ct0 cookies "
                f"{'present' if cookie_ok else 'missing'}, web bearer {'present' if bearer_ok else 'missing'}"
            ),
        }
    return {
        "ready": bool(config.x.bearer_token),
        "detail": f"api mode: bearer token {'present' if config.x.bearer_token else 'missing'}",
    }


def _xhs_status(config: AppConfig) -> dict[str, Any]:
    configured = bool(config.xhs.plugin_module)
    return {
        "ready": configured,
        "detail": (
            f"optional plugin module configured: {config.xhs.plugin_module or '(none)'}"
            if configured
            else "optional plugin not configured (Xiaohongshu is not bundled)"
        ),
    }


def collect_doctor(config: AppConfig | None = None) -> dict[str, Any]:
    """Return a JSON-serializable readiness report. Never includes secret values."""
    cfg = config or load_config()
    chrome = _find_chrome(cfg)
    chromedriver = _find_chromedriver(cfg)
    browser_ready = bool(chrome)
    return {
        "python": {
            "version": platform.python_version(),
            "executable": sys.executable,
            "ok": sys.version_info >= (3, 10),
        },
        "config": {
            "source": cfg.source_path or "(built-in defaults)",
            "ok": True,
        },
        "selenium": {"installed": _has_module("selenium"), "ok": _has_module("selenium")},
        "chrome": {"path": chrome, "found": bool(chrome)},
        "chromedriver": {"path": chromedriver, "found": bool(chromedriver)},
        "webdriver_manager": {"installed": _has_module("webdriver_manager")},
        "adapters": {
            "bing": {
                "ready": browser_ready,
                "detail": "needs Chrome + a matching chromedriver for live calls" if not browser_ready else "Chrome found",
            },
            "yahoo": {
                "ready": browser_ready,
                "detail": "needs Chrome + a matching chromedriver for live calls" if not browser_ready else "Chrome found",
            },
            "x": _x_status(cfg),
            "xhs": _xhs_status(cfg),
        },
    }


def _mark(ok: bool) -> str:
    return "OK" if ok else "!!"


def format_doctor(report: dict[str, Any]) -> str:
    lines = ["All_Crawler doctor", ""]
    py = report["python"]
    lines.append(f"[{_mark(py['ok'])}] python            {py['version']} ({py['executable']})")
    cfg = report["config"]
    lines.append(f"[{_mark(cfg['ok'])}] config            {cfg['source']}")
    sel = report["selenium"]
    lines.append(f"[{_mark(sel['ok'])}] selenium          {'installed' if sel['installed'] else 'missing'}")
    chrome = report["chrome"]
    lines.append(f"[{_mark(chrome['found'])}] chrome            {chrome['path'] or 'not found'}")
    driver = report["chromedriver"]
    driver_note = driver["path"] or (
        "not on PATH (webdriver-manager / Selenium Manager may fetch one)"
    )
    lines.append(f"[{_mark(driver['found'])}] chromedriver      {driver_note}")
    lines.append(
        f"[{'OK' if report['webdriver_manager']['installed'] else '--'}] webdriver_manager "
        f"{'installed' if report['webdriver_manager']['installed'] else 'not installed (optional)'}"
    )
    lines.append("")
    lines.append("adapters:")
    for name, info in report["adapters"].items():
        lines.append(f"  [{_mark(bool(info['ready']))}] {name:<6} {info['detail']}")
    return "\n".join(lines)
