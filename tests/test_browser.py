from all_crawler.browser import DISALLOWED_STEALTH_FLAGS, chrome_options


def test_chrome_options_have_no_stealth(app_config) -> None:
    options = chrome_options(app_config)
    blob = " ".join(options.arguments)
    for flag in DISALLOWED_STEALTH_FLAGS:
        assert flag not in blob
    experimental = getattr(options, "experimental_options", {}) or {}
    assert "excludeSwitches" not in experimental
    assert "useAutomationExtension" not in experimental
