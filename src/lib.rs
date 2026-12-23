//! # all_crawler
//!
//! Rust-native toolkit for Bing and Yahoo HTML search (Chrome via
//! chromedriver's W3C WebDriver protocol), authenticated X lookup (official
//! API v2 or a user-supplied cookie session), and an optional executable
//! Xiaohongshu plugin slot. It ships a CLI (`all-crawler`), a library API
//! ([`Toolkit`]), and a stdio MCP server.
//!
//! This is a learning-oriented toolkit: it never bypasses CAPTCHAs or anti-bot
//! systems, never ships signature scripts, and masks every secret in
//! configuration output.
//!
//! # Example
//!
//! Validate a query and preview planned Bing requests without touching the
//! network:
//!
//! ```
//! use all_crawler::{AppConfig, SearchQuery, Toolkit};
//!
//! fn main() -> Result<(), all_crawler::CrawlError> {
//!     let toolkit = Toolkit::new(AppConfig::default());
//!     let query = SearchQuery::new("apache license", 3)?.dry_run(true);
//!     let results = toolkit.search("bing", &query)?;
//!     assert!(!results.is_empty());
//!     assert_eq!(results[0].metadata["dry_run"], true);
//!     Ok(())
//! }
//! ```

pub mod adapters;
pub mod browser;
pub mod cli;
pub mod config;
pub mod demo;
pub mod doctor;
pub mod error;
pub mod mcp;
pub mod models;
pub mod output;
pub mod registry;
pub mod text;
pub mod toolkit;
pub mod url_util;

/// Crate version (`0.2.0`). The CLI `--version` flag prints exactly this value.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub use adapters::{Adapter, BingAdapter, XAdapter, XhsAdapter, YahooAdapter};
pub use browser::{ChromePageFetcher, PageFetcher};
pub use config::{load_config, AppConfig};
pub use error::CrawlError;
pub use models::{PageContent, SearchQuery, SearchResult};
pub use registry::AdapterRegistry;
pub use toolkit::{BatchOptions, Toolkit};
