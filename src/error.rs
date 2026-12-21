//! Error types shared by the library, CLI, and MCP server.

use std::fmt;

/// Every error returned by library code is a [`CrawlError`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CrawlError {
    /// Invalid or missing configuration.
    Config(String),
    /// Invalid user-supplied query or argument.
    Query(String),
    /// Missing or rejected user-supplied credentials.
    Auth(String),
    /// A remote page or API call failed.
    Fetch(String),
    /// Adapter-specific failure.
    Adapter(String),
    /// Optional plugin is not configured or failed.
    Plugin(String),
}

impl CrawlError {
    /// CLI exit code: `2` for usage/config errors, `1` for runtime failures.
    pub fn exit_code(&self) -> i32 {
        match self {
            CrawlError::Config(_) | CrawlError::Query(_) => 2,
            CrawlError::Auth(_)
            | CrawlError::Fetch(_)
            | CrawlError::Adapter(_)
            | CrawlError::Plugin(_) => 1,
        }
    }

    /// Short machine-friendly category name.
    pub fn kind(&self) -> &'static str {
        match self {
            CrawlError::Config(_) => "config",
            CrawlError::Query(_) => "query",
            CrawlError::Auth(_) => "auth",
            CrawlError::Fetch(_) => "fetch",
            CrawlError::Adapter(_) => "adapter",
            CrawlError::Plugin(_) => "plugin",
        }
    }

    pub fn message(&self) -> &str {
        match self {
            CrawlError::Config(message)
            | CrawlError::Query(message)
            | CrawlError::Auth(message)
            | CrawlError::Fetch(message)
            | CrawlError::Adapter(message)
            | CrawlError::Plugin(message) => message,
        }
    }

    pub fn config(message: impl Into<String>) -> Self {
        CrawlError::Config(message.into())
    }

    pub fn query(message: impl Into<String>) -> Self {
        CrawlError::Query(message.into())
    }

    pub fn auth(message: impl Into<String>) -> Self {
        CrawlError::Auth(message.into())
    }

    pub fn fetch(message: impl Into<String>) -> Self {
        CrawlError::Fetch(message.into())
    }

    pub fn adapter(message: impl Into<String>) -> Self {
        CrawlError::Adapter(message.into())
    }

    pub fn plugin(message: impl Into<String>) -> Self {
        CrawlError::Plugin(message.into())
    }
}

impl fmt::Display for CrawlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

impl std::error::Error for CrawlError {}
