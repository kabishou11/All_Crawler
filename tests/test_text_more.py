from __future__ import annotations

import json

from bs4 import BeautifulSoup

from all_crawler.models import SearchResult
from all_crawler.output import csv_text, ensure_output_dir, render_table
from all_crawler.text import (
    html_to_text,
    is_breadcrumb_text,
    looks_like_challenge,
    narrow_title_text,
    page_title,
    title_from_link,
)


def test_page_title_extraction() -> None:
    assert page_title("<html><head><title>  Hello\n  World </title></head></html>") == "Hello World"
    assert page_title("<html><head></head><body>no title</body></html>") == ""
    assert page_title("") == ""
    assert page_title("<title>" + "x" * 500 + "</title>", limit=10) == "x" * 10


def test_html_to_text_strips_noise_and_respects_limit() -> None:
    html = (
        "<html><head><style>.a{color:red}</style></head><body>"
        "<header>top</header><nav>menu</nav><iframe>frame</iframe>"
        "<p> Hello   world </p><footer>foot</footer><script>x()</script>"
        "</body></html>"
    )
    text = html_to_text(html)
    assert text == "Hello world"
    assert html_to_text(html, limit=5) == "Hello"
    assert html_to_text("") == ""


def test_breadcrumb_helpers() -> None:
    assert is_breadcrumb_text("https://example.com/x")
    assert is_breadcrumb_text("example.com › docs › page")
    assert not is_breadcrumb_text("Plain Title")
    assert not is_breadcrumb_text("")
    assert narrow_title_text("") == ""
    assert narrow_title_text("  Plain   Title ") == "Plain Title"
    assert narrow_title_text("https://example.com › only › crumbs") == "https://example.com › only › crumbs"


def test_challenge_detection_variants() -> None:
    assert looks_like_challenge("Anything", "") is False
    assert looks_like_challenge("Just a moment", "<body>Please complete the captcha to continue</body>") is True
    assert (
        looks_like_challenge(
            "Search",
            "<body><ol id='b_results'><li class='b_algo'><h2>Apache</h2></li></ol>captcha</body>",
        )
        is False
    )
    assert looks_like_challenge("Search", "<body>There are no results for x. access denied? no</body>") is False
    assert looks_like_challenge("Search", "<body>unusual traffic</body>") is True
    assert looks_like_challenge("", "<body>pardon our interruption</body>") is True


def test_title_from_link_fallbacks() -> None:
    soup = BeautifulSoup('<a href="https://example.com">  Simple   Title  </a>', "lxml")
    assert title_from_link(soup.find("a")) == "Simple Title"


def test_csv_text_and_output_helpers(tmp_path) -> None:
    results = [
        SearchResult(platform="bing", title="A, quoted", url="https://example.com/a", snippet="line"),
        SearchResult(platform="x", title="B", url="https://x.com/b", author="ada", published_at="2026-01-01"),
    ]
    text = csv_text(results)
    assert text.splitlines()[0] == "platform,title,url,snippet,author,published_at"
    assert '"A, quoted"' in text
    assert "ada" in text
    assert csv_text([]).strip() == "platform,title,url,snippet,author,published_at"
    target = ensure_output_dir(tmp_path / "out" / "nested")
    assert target.is_dir()
    assert render_table([]) == "(no results)"
    table = render_table(results, limit=1)
    assert "A, quoted" in table
    assert "x.com/b" not in table


def test_json_output_unicode(tmp_path) -> None:
    from all_crawler.output import write_json

    results = [SearchResult(platform="bing", title="中文标题", url="https://example.com")]
    path = write_json(tmp_path / "r.json", results)
    assert "中文标题" in path.read_text(encoding="utf-8")
    assert json.loads(path.read_text(encoding="utf-8"))[0]["title"] == "中文标题"
