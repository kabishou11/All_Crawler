"""All_Crawler: modular search adapters for Bing, Yahoo, and authenticated X."""

from all_crawler.exceptions import (
    AdapterError,
    AllCrawlerError,
    AuthError,
    ConfigError,
    FetchError,
    PluginNotConfigured,
    QueryError,
)
from all_crawler.models import PageContent, SearchQuery, SearchResult
from all_crawler.toolkit import Toolkit

__version__ = "0.2.0"
__all__ = [
    "AdapterError",
    "AllCrawlerError",
    "AuthError",
    "ConfigError",
    "FetchError",
    "PageContent",
    "PluginNotConfigured",
    "QueryError",
    "SearchQuery",
    "SearchResult",
    "Toolkit",
    "__version__",
]
