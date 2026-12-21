"""Offline parser demo using bundled fixtures (no network, no Chrome)."""

from __future__ import annotations

import json
from pathlib import Path

from all_crawler.adapters.bing import parse_bing_html
from all_crawler.adapters.x_twitter import parse_api_search, parse_graphql_search
from all_crawler.adapters.yahoo import parse_yahoo_html
from all_crawler.exceptions import AdapterError
from all_crawler.models import SearchResult

DATA_DIR = Path(__file__).resolve().parent / "data"
DEMO_PLATFORMS = ("bing", "yahoo", "x")


def _read(name: str) -> str:
    return (DATA_DIR / name).read_text(encoding="utf-8")


def demo_results(platform: str) -> list[SearchResult]:
    """Parse the bundled sample SERP/JSON for ``platform`` without any network call."""
    key = (platform or "").strip().lower()
    if key == "bing":
        return parse_bing_html(_read("bing_results.html"))
    if key == "yahoo":
        return parse_yahoo_html(_read("yahoo_results.html"))
    if key in {"x", "twitter"}:
        api_results = parse_api_search(json.loads(_read("x_api_search.json")))
        cookie_results = parse_graphql_search(json.loads(_read("x_graphql_search.json")))
        return [*api_results, *cookie_results]
    raise AdapterError(f"Unknown demo platform {platform!r}. Choose one of: bing, yahoo, x, all.")


def all_demo_results() -> list[SearchResult]:
    results: list[SearchResult] = []
    for platform in DEMO_PLATFORMS:
        results.extend(demo_results(platform))
    return results
