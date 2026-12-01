"""Live site checks. These do not run unless ALL_CRAWLER_LIVE=1.

They are skipped in CI and local default runs so results are never faked.
"""

from __future__ import annotations

import os

import pytest

pytestmark = pytest.mark.live


def _enabled() -> bool:
    return os.environ.get("ALL_CRAWLER_LIVE") == "1"


@pytest.mark.skipif(not _enabled(), reason="Live site fetches are not run (set ALL_CRAWLER_LIVE=1).")
def test_bing_live_search() -> None:
    from all_crawler.toolkit import Toolkit

    results = Toolkit.from_path(None).search("bing", "Open Source Initiative", limit=3)
    assert results
    assert results[0].url.startswith("http")


@pytest.mark.skipif(not _enabled(), reason="Live site fetches are not run (set ALL_CRAWLER_LIVE=1).")
def test_x_live_search() -> None:
    from all_crawler.toolkit import Toolkit

    results = Toolkit.from_path(None).search("x", "python", limit=3)
    assert results
