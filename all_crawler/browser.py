"""Selenium Chrome session management.

One Chrome process is created per ``SeleniumFetcher`` context — there is no
process-global driver. The toolkit never sets flags that hide WebDriver or
spoof browser fingerprints; a normal user agent and polite delays are allowed.
"""

from __future__ import annotations

import time
from collections.abc import Iterator, Sequence
from contextlib import contextmanager
from typing import Protocol
from urllib.parse import urlparse

from selenium.common.exceptions import TimeoutException, WebDriverException
from selenium.webdriver import Chrome
from selenium.webdriver.chrome.options import Options
from selenium.webdriver.chrome.service import Service
from selenium.webdriver.common.by import By
from selenium.webdriver.support import expected_conditions as EC
from selenium.webdriver.support.ui import WebDriverWait

from all_crawler.config import AppConfig, BrowserConfig
from all_crawler.exceptions import FetchError
from all_crawler.text import looks_like_challenge

# Flags that hide WebDriver or spoof browser fingerprints. This toolkit does
# not set them. Polite delays and a normal user-agent string are allowed.
DISALLOWED_STEALTH_FLAGS = (
    "--disable-blink-features=AutomationControlled",
    "excludeSwitches",
    "useAutomationExtension",
)


class PageFetcher(Protocol):
    def get(self, url: str, ready_css: Sequence[str] | None = None) -> str:
        ...


def css_any_present(selectors: Sequence[str]):
    def _predicate(driver) -> bool:
        for css in selectors:
            if driver.find_elements(By.CSS_SELECTOR, css):
                return True
        return False

    return _predicate


def chrome_options(config: AppConfig) -> Options:
    browser: BrowserConfig = config.browser
    options = Options()
    if browser.headless:
        options.add_argument("--headless=new")
    options.add_argument("--disable-gpu")
    if browser.no_sandbox:
        # Opt-in only (mostly for disposable containers). Never enabled by default.
        options.add_argument("--no-sandbox")
        options.add_argument("--disable-dev-shm-usage")
    options.add_argument(f"--window-size={browser.window_width},{browser.window_height}")
    if config.user_agent:
        options.add_argument(f"--user-agent={config.user_agent}")
    if browser.chrome_binary:
        options.binary_location = browser.chrome_binary
    return options


def build_driver(config: AppConfig) -> Chrome:
    options = chrome_options(config)
    service = None
    driver_path = config.browser.chromedriver
    if driver_path:
        service = Service(driver_path)
    else:
        try:
            from webdriver_manager.chrome import ChromeDriverManager

            service = Service(ChromeDriverManager().install())
        except Exception:  # noqa: BLE001 - optional helper; Selenium Manager is the fallback
            service = None
    if service is not None:
        return Chrome(service=service, options=options)
    return Chrome(options=options)


class SeleniumFetcher:
    """Creates one Chrome session per context — no process-global driver."""

    def __init__(self, config: AppConfig):
        self.config = config
        self._driver: Chrome | None = None

    def __enter__(self) -> SeleniumFetcher:
        try:
            self._driver = build_driver(self.config)
        except (WebDriverException, OSError) as exc:
            raise FetchError(
                "Could not start Chrome. Install Chrome/Chromium and a matching "
                f"chromedriver (or set browser.chrome_binary / browser.chromedriver): {exc}"
            ) from exc
        return self

    def __exit__(self, *exc: object) -> None:
        if self._driver is not None:
            try:
                self._driver.quit()
            finally:
                self._driver = None

    def get(self, url: str, ready_css: Sequence[str] | None = None) -> str:
        if self._driver is None:
            raise FetchError("SeleniumFetcher must be used as a context manager")
        parsed = urlparse(url or "")
        if parsed.scheme not in {"http", "https"} or not parsed.netloc:
            raise FetchError(f"Refusing to open non-http(s) URL: {url!r}")
        wait = WebDriverWait(self._driver, self.config.browser.timeout_seconds)
        self._driver.get(url)
        wait.until(EC.presence_of_element_located((By.TAG_NAME, "body")))
        if ready_css:
            try:
                wait.until(css_any_present(ready_css))
            except TimeoutException as exc:
                raise FetchError(
                    "Timed out waiting for search results or a no-results marker "
                    f"({', '.join(ready_css)})."
                ) from exc
        if self.config.request_delay_seconds:
            time.sleep(self.config.request_delay_seconds)
        html = self._driver.page_source
        title = self._driver.title or ""
        if looks_like_challenge(title, html):
            raise FetchError(
                "The remote page asked for a human check. All_Crawler does not "
                "bypass that. Slow down, use fewer pages, run with browser.headless "
                "set to false and complete the check in the browser you control, "
                "or stop."
            )
        return html


@contextmanager
def open_fetcher(config: AppConfig, override: PageFetcher | None = None) -> Iterator[PageFetcher]:
    if override is not None:
        yield override
        return
    fetcher = SeleniumFetcher(config)
    with fetcher:
        yield fetcher
