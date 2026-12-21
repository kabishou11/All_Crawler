"""Exception hierarchy for All_Crawler.

Every error raised by library code derives from :class:`AllCrawlerError`, so a
caller can wrap a whole operation in a single ``except AllCrawlerError``.
"""


class AllCrawlerError(Exception):
    """Base error for the toolkit."""


class ConfigError(AllCrawlerError):
    """Invalid or missing configuration."""


class QueryError(AllCrawlerError):
    """Invalid user-supplied search query or argument."""


class AuthError(AllCrawlerError):
    """Missing or rejected user-supplied credentials."""


class FetchError(AllCrawlerError):
    """A remote page or API call failed without being retried as a bypass."""


class AdapterError(AllCrawlerError):
    """Adapter-specific failure."""


class PluginNotConfigured(AdapterError):
    """Optional plugin is not wired up."""
