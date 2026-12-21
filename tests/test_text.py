from bs4 import BeautifulSoup

from all_crawler.text import looks_like_challenge, narrow_title_text, title_from_link


def test_no_results_page_is_not_a_challenge(fixtures_dir) -> None:
    html = (fixtures_dir / "bing_no_results.html").read_text(encoding="utf-8")
    assert looks_like_challenge("Apache License 2.0 - Search", html) is False


def test_captcha_in_script_on_empty_serp_is_not_a_challenge() -> None:
    html = """
    <html><head><title>Query - Search</title>
    <script>window.captcha = true;</script></head>
    <body><ol id="b_results"><li class="b_no">There are no results for Query</li></ol></body></html>
    """
    assert looks_like_challenge("Query - Search", html) is False


def test_visible_captcha_page_is_a_challenge(fixtures_dir) -> None:
    html = (fixtures_dir / "challenge.html").read_text(encoding="utf-8")
    assert looks_like_challenge("Verification", html) is True


def test_narrow_title_strips_url_breadcrumb() -> None:
    smeared = (
        "The Apache Software Foundation https://www.apache.org › licenses › LICENSE-2 Apache Licens"
    )
    assert narrow_title_text(smeared) == "Apache Licens"


def test_title_from_link_does_not_collapse_version_to_zero() -> None:
    soup = BeautifulSoup(
        '<a href="https://httpd.apache.org/docs/current/license.html">'
        "The Apache License <span>, Version 2</span> <span>.</span> <span>0</span></a>",
        "lxml",
    )
    title = title_from_link(soup.find("a"))
    assert title != "0"
    assert "License" in title
    assert "2" in title


def test_title_from_link_keeps_project_license() -> None:
    soup = BeautifulSoup(
        '<a href="https://portals.apache.org/applications/license.html">'
        "<span>Project</span> License</a>",
        "lxml",
    )
    assert title_from_link(soup.find("a")) == "Project License"


def test_title_from_link_uses_last_non_breadcrumb_chunk() -> None:
    soup = BeautifulSoup(
        '<a href="https://example.com/x">'
        "The Apache Software Foundation"
        "<span>https://www.apache.org › licenses › LICENSE-2</span>"
        "Apache License 2.0</a>",
        "lxml",
    )
    link = soup.find("a")
    assert title_from_link(link) == "Apache License 2.0"
