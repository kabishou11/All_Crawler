class AllCrawlerError(Exception):
    """Base error for the toolkit."""


class ConfigError(AllCrawlerError):
    """Invalid or missing configuration."""


class AuthError(AllCrawlerError):
    """Missing or rejected user-supplied credentials."""


class FetchError(AllCrawlerError):
    """A remote page or API call failed without being retried as a bypass."""


class AdapterError(AllCrawlerError):
    """Adapter-specific failure."""


class PluginNotConfigured(AdapterError):
    """Optional plugin is not wired up."""
