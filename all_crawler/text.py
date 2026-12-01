from __future__ import annotations

import re

from bs4 import BeautifulSoup

_WHITESPACE = re.compile(r"\s+")


def html_to_text(html: str, limit: int = 8000) -> str:
    soup = BeautifulSoup(html or "", "lxml")
    for tag in soup(["script", "style", "nav", "footer", "header", "iframe", "noscript"]):
        tag.decompose()
    text = soup.get_text(separator=" ", strip=True)
    text = _WHITESPACE.sub(" ", text)
    return text[:limit]


def looks_like_challenge(title: str, html: str = "") -> bool:
    blob = f"{title} {html[:2000]}".lower()
    markers = (
        "verification",
        "captcha",
        "unusual traffic",
        "access denied",
        "pardon our interruption",
    )
    return any(marker in blob for marker in markers)
