from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SKIP_DIRS = {".git", ".venv", "venv", "__pycache__", ".pytest_cache", "build", "dist"}


def _iter_text_files():
    for path in ROOT.rglob("*"):
        if any(part in SKIP_DIRS for part in path.parts):
            continue
        if path.suffix.lower() in {".png", ".jpg", ".jpeg", ".gif", ".webp", ".pyc"}:
            continue
        if not path.is_file():
            continue
        yield path


def test_no_xhs_signature_assets() -> None:
    names = {path.name for path in ROOT.rglob("*") if path.is_file()}
    forbidden = {"xhs_xray.js", "xhs_xray_pack1.js", "xhs_creator_sign.js", "xhs_creator_sign_other.js"}
    assert names.isdisjoint(forbidden)


def test_no_stealth_scripts_in_package() -> None:
    from all_crawler.browser import chrome_options
    from all_crawler.config import AppConfig

    blob = " ".join(chrome_options(AppConfig()).arguments)
    assert "--disable-blink-features=AutomationControlled" not in blob
    for path in (ROOT / "all_crawler").rglob("*.py"):
        text = path.read_text(encoding="utf-8")
        assert "Object.defineProperty(navigator, 'webdriver'" not in text
        assert "execute_cdp_cmd" not in text


def test_live_marker_file_exists() -> None:
    assert (ROOT / "tests" / "test_live.py").is_file()
