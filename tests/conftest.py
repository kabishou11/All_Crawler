from __future__ import annotations

from pathlib import Path

import pytest

from all_crawler.config import AppConfig, config_from_mapping

FIXTURES = Path(__file__).parent / "fixtures"


@pytest.fixture
def fixtures_dir() -> Path:
    return FIXTURES


@pytest.fixture
def app_config() -> AppConfig:
    return config_from_mapping(
        {
            "request_delay_seconds": 0,
            "bing": {"max_pages": 1, "regions": ["US"]},
            "yahoo": {"max_pages": 1},
            "x": {"mode": "api", "bearer_token": "test-token"},
        }
    )


