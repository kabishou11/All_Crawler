from all_crawler.adapters.bing import BING_READY_SELECTORS
from all_crawler.browser import DISALLOWED_STEALTH_FLAGS, chrome_options, css_any_present


def test_chrome_options_have_no_stealth(app_config) -> None:
    options = chrome_options(app_config)
    blob = " ".join(options.arguments)
    for flag in DISALLOWED_STEALTH_FLAGS:
        assert flag not in blob
    experimental = getattr(options, "experimental_options", {}) or {}
    assert "excludeSwitches" not in experimental
    assert "useAutomationExtension" not in experimental


def test_bing_ready_selectors_cover_algo_and_no_results() -> None:
    assert "#b_results li.b_algo" in BING_READY_SELECTORS
    assert "#b_results li.b_no" in BING_READY_SELECTORS
    assert callable(css_any_present(BING_READY_SELECTORS))
