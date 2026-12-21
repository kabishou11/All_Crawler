"""HTML cleaning and title heuristics shared by the Selenium adapters."""

from __future__ import annotations

import re

from bs4 import BeautifulSoup, NavigableString, Tag

_WHITESPACE = re.compile(r"\s+")
_CHALLENGE_MARKERS = (
    "verification",
    "captcha",
    "unusual traffic",
    "access denied",
    "pardon our interruption",
)
_NO_RESULTS_HINTS = (
    "there are no results",
    "no results for",
    "did not match any documents",
)
_URL_WITH_CRUMBS = re.compile(
    r"https?://[^\s›>]+(?:\s*[›>]\s*[^\s›>]+)*",
    re.IGNORECASE,
)
_DOMAIN_CRUMBS = re.compile(
    r"(?:www\.)?[a-z0-9.-]+\.[a-z]{2,}(?:\s*[›>]\s*[^\s›>]+)+",
    re.IGNORECASE,
)
_SITE_NAME = re.compile(
    r"\b(foundation|incorporated|inc\.?|ltd\.?|corp\.?|software foundation)\b",
    re.IGNORECASE,
)


def page_title(html: str, limit: int = 300) -> str:
    """Return the normalized text of the first ``<title>`` element."""
    soup = BeautifulSoup(html or "", "lxml")
    node = soup.find("title")
    if node is None:
        return ""
    return _WHITESPACE.sub(" ", node.get_text(" ", strip=True))[:limit]


def html_to_text(html: str, limit: int = 8000) -> str:
    soup = BeautifulSoup(html or "", "lxml")
    for tag in soup(["script", "style", "nav", "footer", "header", "iframe", "noscript"]):
        tag.decompose()
    text = soup.get_text(separator=" ", strip=True)
    text = _WHITESPACE.sub(" ", text)
    return text[:limit]


def _visible_text(html: str, limit: int = 4000) -> str:
    soup = BeautifulSoup(html or "", "lxml")
    for tag in soup(["script", "style", "noscript", "svg"]):
        tag.decompose()
    return _WHITESPACE.sub(" ", soup.get_text(separator=" ", strip=True))[:limit]


def is_breadcrumb_text(text: str) -> bool:
    value = (text or "").strip()
    if not value:
        return False
    if "›" in value or value.startswith(("http://", "https://")):
        return True
    return bool(_DOMAIN_CRUMBS.fullmatch(value) or _URL_WITH_CRUMBS.fullmatch(value))


def narrow_title_text(text: str) -> str:
    """Drop site names and URL breadcrumbs that are glued onto a result title."""
    raw = (text or "").strip()
    if not raw:
        return ""
    split = _URL_WITH_CRUMBS.sub("\n", raw)
    split = _DOMAIN_CRUMBS.sub("\n", split)
    parts = [part.strip() for part in split.split("\n") if part.strip() and not is_breadcrumb_text(part)]
    if not parts:
        return _WHITESPACE.sub(" ", raw)
    if len(parts) >= 2 and _looks_like_site_name(parts[0]) and len(parts[-1].split()) >= 2:
        return _WHITESPACE.sub(" ", parts[-1])
    return _WHITESPACE.sub(" ", " ".join(parts))


def _is_title_fragment(chunk: str) -> bool:
    value = (chunk or "").strip()
    if not value:
        return True
    if len(value) <= 2:
        return True
    return bool(re.fullmatch(r"[\s,.;:|–·•/-]+", value))


def _looks_like_site_name(chunk: str) -> bool:
    value = (chunk or "").strip()
    if not value:
        return False
    if is_breadcrumb_text(value):
        return True
    return bool(_SITE_NAME.search(value))


def title_from_link(link: Tag) -> str:
    """Best-effort title for the *main* Yahoo link.

    Yahoo sometimes glues sitelinks or URL breadcrumbs into the same anchor.
    This keeps the main title and discards breadcrumb children.
    """
    clone = BeautifulSoup(str(link), "lxml").find("a")
    node: Tag | None = clone if isinstance(clone, Tag) else None
    if node is not None:
        for child in list(node.find_all(True)):
            if is_breadcrumb_text(child.get_text(" ", strip=True)):
                child.decompose()
        chunks: list[str] = []
        for item in node.descendants:
            if isinstance(item, NavigableString):
                piece = _WHITESPACE.sub(" ", str(item)).strip()
                if piece and not is_breadcrumb_text(piece):
                    chunks.append(piece)
        if chunks:
            joined = _WHITESPACE.sub(" ", " ".join(chunks))
            last = chunks[-1]
            if (
                len(chunks) >= 2
                and not any(_is_title_fragment(piece) for piece in chunks)
                and _looks_like_site_name(chunks[0])
                and len(last.split()) >= 2
            ):
                return last
            return narrow_title_text(joined)
    return narrow_title_text(link.get_text(" ", strip=True))


def looks_like_challenge(title: str, html: str = "") -> bool:
    """True only for an obvious human-check page, never for an ordinary empty SERP."""
    soup = BeautifulSoup(html or "", "lxml") if html else None
    if soup is not None:
        if soup.select_one("#b_results li.b_no"):
            return False
        if soup.select_one("#b_results li.b_algo"):
            return False
    visible = f"{title or ''} {_visible_text(html)}".lower()
    if any(hint in visible for hint in _NO_RESULTS_HINTS):
        return False
    return any(marker in visible for marker in _CHALLENGE_MARKERS)
