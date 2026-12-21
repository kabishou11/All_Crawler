from __future__ import annotations

import sys
import types

import pytest
from selenium.common.exceptions import TimeoutException, WebDriverException

from all_crawler import browser
from all_crawler.browser import (
    DISALLOWED_STEALTH_FLAGS,
    SeleniumFetcher,
    build_driver,
    chrome_options,
    css_any_present,
    open_fetcher,
)
from all_crawler.config import AppConfig, BrowserConfig, config_from_mapping
from all_crawler.exceptions import FetchError


def test_chrome_options_default_sandbox_on(app_config) -> None:
    options = chrome_options(app_config)
    args = options.arguments
    assert "--headless=new" in args
    assert "--no-sandbox" not in args
    assert "--disable-dev-shm-usage" not in args
    assert any(arg.startswith("--window-size=1280,720") for arg in args)
    assert any(arg.startswith("--user-agent=") for arg in args)
    blob = " ".join(args)
    for flag in DISALLOWED_STEALTH_FLAGS:
        assert flag not in blob


def test_chrome_options_no_sandbox_and_visible(app_config) -> None:
    cfg = AppConfig(
        user_agent="",
        browser=BrowserConfig(
            headless=False,
            no_sandbox=True,
            chrome_binary="/opt/chrome",
            window_width=800,
            window_height=600,
        ),
    )
    options = chrome_options(cfg)
    args = options.arguments
    assert "--no-sandbox" in args
    assert "--disable-dev-shm-usage" in args
    assert "--headless=new" not in args
    assert "--window-size=800,600" in args
    assert not any(arg.startswith("--user-agent=") for arg in args)
    assert options.binary_location == "/opt/chrome"


def test_css_any_present_predicate() -> None:
    class Driver:
        def __init__(self, found: bool):
            self.found = found

        def find_elements(self, by, selector):  # noqa: N802
            return [object()] if self.found else []

    predicate = css_any_present(("#a", ".b"))
    assert predicate(Driver(True)) is True
    assert predicate(Driver(False)) is False


def test_build_driver_with_configured_chromedriver(monkeypatch) -> None:
    captured = {}

    class FakeChrome:
        def __init__(self, **kwargs):
            captured.update(kwargs)

    class FakeService:
        def __init__(self, path):
            self.path = path

    monkeypatch.setattr(browser, "Chrome", FakeChrome)
    monkeypatch.setattr(browser, "Service", FakeService)
    cfg = config_from_mapping({"browser": {"chromedriver": "/usr/bin/chromedriver"}})
    driver = build_driver(cfg)
    assert isinstance(driver, FakeChrome)
    assert captured["service"].path == "/usr/bin/chromedriver"
    assert captured["options"] is not None


def test_build_driver_falls_back_when_webdriver_manager_fails(monkeypatch) -> None:
    captured = {}

    class FakeChrome:
        def __init__(self, **kwargs):
            captured.update(kwargs)

    broken = types.ModuleType("webdriver_manager")
    broken_chrome = types.ModuleType("webdriver_manager.chrome")

    class BrokenManager:
        def install(self):
            raise RuntimeError("offline")

    broken_chrome.ChromeDriverManager = BrokenManager
    monkeypatch.setitem(sys.modules, "webdriver_manager", broken)
    monkeypatch.setitem(sys.modules, "webdriver_manager.chrome", broken_chrome)
    monkeypatch.setattr(browser, "Chrome", FakeChrome)
    cfg = config_from_mapping({})
    driver = build_driver(cfg)
    assert isinstance(driver, FakeChrome)
    assert "service" not in captured


def test_build_driver_uses_webdriver_manager_when_available(monkeypatch) -> None:
    captured = {}

    class FakeChrome:
        def __init__(self, **kwargs):
            captured.update(kwargs)

    class FakeService:
        def __init__(self, path):
            self.path = path

    class Manager:
        def install(self):
            return "/cache/chromedriver"

    wm = types.ModuleType("webdriver_manager")
    wm_chrome = types.ModuleType("webdriver_manager.chrome")
    wm_chrome.ChromeDriverManager = Manager
    monkeypatch.setitem(sys.modules, "webdriver_manager", wm)
    monkeypatch.setitem(sys.modules, "webdriver_manager.chrome", wm_chrome)
    monkeypatch.setattr(browser, "Chrome", FakeChrome)
    monkeypatch.setattr(browser, "Service", FakeService)
    build_driver(config_from_mapping({}))
    assert captured["service"].path == "/cache/chromedriver"


class FakeWait:
    def __init__(self, driver, timeout):
        self.driver = driver
        self.timeout = timeout

    def until(self, condition):
        if condition(self.driver) is False:
            raise TimeoutException("not ready")
        return True


class FakeDriver:
    def __init__(self, html: str, title: str = "Search"):
        self.page_source = html
        self.title = title
        self.visited: list[str] = []
        self.quit_called = False
        self.body_ready = True
        self.elements: list[object] = [object()]

    def get(self, url: str) -> None:
        self.visited.append(url)

    def find_element(self, by, selector):  # noqa: N802
        if not self.body_ready:
            raise TimeoutException("no body")
        return object()

    def find_elements(self, by, selector):  # noqa: N802
        return self.elements

    def quit(self) -> None:
        self.quit_called = True


def _patch_driver(monkeypatch, fake: FakeDriver) -> None:
    monkeypatch.setattr(browser, "build_driver", lambda config: fake)
    monkeypatch.setattr(browser, "WebDriverWait", FakeWait)


def test_selenium_fetcher_returns_html_and_quits(monkeypatch, app_config) -> None:
    fake = FakeDriver("<html><body><ol id='b_results'><li class='b_algo'></li></ol></body></html>")
    _patch_driver(monkeypatch, fake)
    with SeleniumFetcher(app_config) as fetcher:
        html = fetcher.get("https://www.bing.com/search?q=x", ready_css=("#b_results li.b_algo",))
    assert "b_algo" in html
    assert fake.visited == ["https://www.bing.com/search?q=x"]
    assert fake.quit_called is True


def test_selenium_fetcher_ready_css_timeout(monkeypatch, app_config) -> None:
    fake = FakeDriver("<html></html>")
    fake.elements = []
    _patch_driver(monkeypatch, fake)
    with SeleniumFetcher(app_config) as fetcher:
        with pytest.raises(FetchError, match="Timed out waiting"):
            fetcher.get("https://www.bing.com/search?q=x", ready_css=("#missing",))
    assert fake.quit_called is True


def test_selenium_fetcher_challenge_page_raises(monkeypatch, app_config, fixtures_dir) -> None:
    html = (fixtures_dir / "challenge.html").read_text(encoding="utf-8")
    fake = FakeDriver(html, title="Verification")
    _patch_driver(monkeypatch, fake)
    with SeleniumFetcher(app_config) as fetcher:
        with pytest.raises(FetchError, match="human check"):
            fetcher.get("https://www.bing.com/search?q=x")


def test_selenium_fetcher_rejects_non_http_and_outside_context(app_config) -> None:
    fetcher = SeleniumFetcher(app_config)
    with pytest.raises(FetchError, match="context manager"):
        fetcher.get("https://example.com")
    fake = FakeDriver("<html></html>")
    fetcher._driver = fake  # type: ignore[assignment]
    with pytest.raises(FetchError, match="non-http"):
        fetcher.get("file:///etc/passwd")
    fetcher._driver = None


def test_selenium_fetcher_build_failure_wrapped(monkeypatch, app_config) -> None:
    def boom(config):
        raise WebDriverException("chrome missing")

    monkeypatch.setattr(browser, "build_driver", boom)
    with pytest.raises(FetchError, match="Could not start Chrome"):
        with SeleniumFetcher(app_config):
            pass


def test_selenium_fetcher_quit_error_still_clears_driver(monkeypatch, app_config) -> None:
    fake = FakeDriver("<html></html>")

    def bad_quit():
        raise RuntimeError("quit failed")

    fake.quit = bad_quit  # type: ignore[method-assign]
    _patch_driver(monkeypatch, fake)
    fetcher = SeleniumFetcher(app_config)
    with pytest.raises(RuntimeError, match="quit failed"):
        with fetcher:
            pass
    assert fetcher._driver is None


def test_open_fetcher_override_and_default(monkeypatch, app_config) -> None:
    class FakeFetcher:
        def __init__(self):
            self.entered = False
            self.exited = False

        def __enter__(self):
            self.entered = True
            return self

        def __exit__(self, *exc):
            self.exited = True

        def get(self, url, ready_css=None):
            return "ok"

    override = FakeFetcher()
    with open_fetcher(app_config, override) as fetcher:
        assert fetcher is override
    assert not override.entered  # override is yielded without a context protocol

    created = FakeFetcher()

    def fake_selenium(config):
        return created

    monkeypatch.setattr(browser, "SeleniumFetcher", fake_selenium)
    with open_fetcher(app_config) as fetcher:
        assert fetcher is created
    assert created.entered and created.exited
