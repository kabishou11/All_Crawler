//! High-level facade used by the CLI and the MCP server.

use std::sync::Arc;

use serde_json::Value;

use crate::browser::{open_fetcher, PageFetcher};
use crate::config::{load_config, AppConfig};
use crate::error::CrawlError;
use crate::models::{PageContent, SearchQuery, SearchResult};
use crate::registry::AdapterRegistry;

/// Options shared by every query in a batch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchOptions {
    pub limit: i64,
    pub limit_total: Option<i64>,
    pub region: Option<String>,
    pub language: Option<String>,
    pub since: Option<String>,
    pub until: Option<String>,
    pub dry_run: bool,
    pub follow_links: bool,
}

impl Default for BatchOptions {
    fn default() -> Self {
        Self {
            limit: 10,
            limit_total: None,
            region: None,
            language: None,
            since: None,
            until: None,
            dry_run: false,
            follow_links: false,
        }
    }
}

/// Facade bundling configuration and adapters.
pub struct Toolkit {
    pub config: AppConfig,
    pub registry: AdapterRegistry,
    fetcher_override: Option<Arc<dyn PageFetcher>>,
}

impl Toolkit {
    pub fn new(config: AppConfig) -> Self {
        let registry = AdapterRegistry::new(config.clone());
        Self {
            config,
            registry,
            fetcher_override: None,
        }
    }

    /// Load configuration from `--config` / env / `./config.yaml` (including `.env`).
    pub fn from_path(path: Option<&str>) -> Result<Self, CrawlError> {
        let config = load_config(path, true)?;
        Ok(Self::new(config))
    }

    /// Inject a fetcher used by every adapter that needs a browser.
    pub fn with_fetcher(mut self, fetcher: Arc<dyn PageFetcher>) -> Self {
        self.fetcher_override = Some(fetcher);
        self
    }

    pub fn fetcher_override(&self) -> Option<Arc<dyn PageFetcher>> {
        self.fetcher_override.clone()
    }

    pub fn adapters(&self) -> Vec<Value> {
        self.registry.describe()
    }

    /// Run a validated query against an adapter.
    pub fn search(
        &self,
        platform: &str,
        query: &SearchQuery,
    ) -> Result<Vec<SearchResult>, CrawlError> {
        self.search_with_fetcher(platform, query, None)
    }

    /// Run a validated query, optionally reusing a shared browser session.
    pub fn search_with_fetcher(
        &self,
        platform: &str,
        query: &SearchQuery,
        fetcher: Option<Arc<dyn PageFetcher>>,
    ) -> Result<Vec<SearchResult>, CrawlError> {
        let adapter = self.registry.get(platform)?;
        let chosen = fetcher.or_else(|| self.fetcher_override.clone());
        adapter.search(query, chosen)
    }

    /// Fetch one page through the platform adapter's `fetch()`.
    pub fn fetch(&self, platform: &str, url: &str) -> Result<PageContent, CrawlError> {
        let adapter = self.registry.get(platform)?;
        let absolute = crate::url_util::ensure_http_url(url)?;
        match adapter.fetch(&absolute, self.fetcher_override.clone())? {
            Some(page) => Ok(page),
            None => Err(CrawlError::adapter(format!(
                "{platform} does not implement fetch()"
            ))),
        }
    }

    /// Run several queries against one platform, sharing one browser session.
    ///
    /// Each returned row gets `metadata.query` set to its source query.
    /// `limit_total` caps the combined number of rows across all queries.
    pub fn batch_search(
        &self,
        platform: &str,
        queries: &[String],
        options: &BatchOptions,
    ) -> Result<Vec<SearchResult>, CrawlError> {
        if queries.is_empty() {
            return Err(CrawlError::query("at least one query is required"));
        }
        if let Some(total) = options.limit_total {
            if total < 1 {
                return Err(CrawlError::query("limit_total must be >= 1"));
            }
        }
        // Validate every query and the adapter before any network/browser work.
        let mut prepared: Vec<SearchQuery> = Vec::with_capacity(queries.len());
        for text in queries {
            let query = SearchQuery::new(text.clone(), options.limit)?
                .region(options.region.clone().unwrap_or_default())
                .language(options.language.clone().unwrap_or_default())
                .since(options.since.clone().unwrap_or_default())
                .until(options.until.clone().unwrap_or_default())
                .dry_run(options.dry_run)
                .follow_links(options.follow_links);
            prepared.push(query);
        }
        let canonical = self.registry.resolve(platform)?;
        let _ = self.registry.get(platform)?;
        let needs_browser = matches!(canonical.as_str(), "bing" | "yahoo")
            && !options.dry_run
            && self.fetcher_override.is_none();
        let shared = if needs_browser {
            Some(open_fetcher(&self.config, None)?)
        } else {
            None
        };
        let mut output: Vec<SearchResult> = Vec::new();
        for query in &prepared {
            if let Some(total) = options.limit_total {
                let remaining = total - output.len() as i64;
                if remaining <= 0 {
                    break;
                }
                if query.limit as i64 > remaining {
                    let mut limited = query.clone();
                    limited.limit = remaining as u32;
                    let results = self.search_with_fetcher(platform, &limited, shared.clone())?;
                    append_batch_rows(&mut output, results, &limited.text);
                    continue;
                }
            }
            let results = self.search_with_fetcher(platform, query, shared.clone())?;
            append_batch_rows(&mut output, results, &query.text);
        }
        if let Some(total) = options.limit_total {
            output.truncate(total as usize);
        }
        Ok(output)
    }
}

fn append_batch_rows(output: &mut Vec<SearchResult>, results: Vec<SearchResult>, query_text: &str) {
    for mut item in results {
        item.metadata
            .insert("query".to_string(), Value::String(query_text.to_string()));
        output.push(item);
    }
}
