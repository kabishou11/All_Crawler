//! Adapter protocol and shared pagination / fetch helpers.
//!
//! [`execute_paginated`] owns the pagination → parse → dedupe → limit →
//! optional follow-links loop so each site adapter only supplies planned URLs,
//! a pure HTML parser, and an optional stop predicate.

use std::sync::Arc;

use serde_json::Value;

use crate::browser::{open_fetcher, PageFetcher};
use crate::config::AppConfig;
use crate::error::CrawlError;
use crate::models::{PageContent, SearchQuery, SearchResult};
use crate::text::{html_to_text, page_title};
#[allow(unused_imports)]
pub use crate::url_util::{ensure_http_url, is_http_url};

/// One search / fetch backend.
pub trait Adapter: Send + Sync {
    /// Canonical adapter name.
    fn name(&self) -> &str;

    /// Run a validated search. An injected fetcher is reused when supplied.
    fn search(
        &self,
        query: &SearchQuery,
        fetcher: Option<Arc<dyn PageFetcher>>,
    ) -> Result<Vec<SearchResult>, CrawlError>;

    /// Fetch a single page. Adapters that do not implement it return `Ok(None)`.
    fn fetch(
        &self,
        url: &str,
        fetcher: Option<Arc<dyn PageFetcher>>,
    ) -> Result<Option<PageContent>, CrawlError> {
        let _ = (url, fetcher);
        Ok(None)
    }
}

/// Drop empty/duplicate URLs and keep at most `limit` results.
pub fn dedupe_and_limit(results: Vec<SearchResult>, limit: u32) -> Vec<SearchResult> {
    let mut unique = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for item in results {
        if item.url.is_empty() || !seen.insert(item.url.clone()) {
            continue;
        }
        unique.push(item);
        if unique.len() >= limit as usize {
            break;
        }
    }
    unique
}

/// Fetch one HTTP(S) page and extract its title and visible text.
pub fn fetch_page(fetcher: &dyn PageFetcher, url: &str) -> Result<PageContent, CrawlError> {
    let absolute = ensure_http_url(url)?;
    let html = fetcher.get(&absolute, None)?;
    Ok(PageContent::new(
        absolute,
        page_title(&html, 300),
        html_to_text(&html, 8000),
    ))
}

/// Fetch each result page and attach its title (`metadata.page_title`) and a
/// text snippet. A single dead link never aborts the whole search.
pub fn attach_page_text(
    results: &mut [SearchResult],
    config: &AppConfig,
    fetcher: Option<Arc<dyn PageFetcher>>,
) -> Result<(), CrawlError> {
    if results.is_empty() {
        return Ok(());
    }
    let page_fetcher = open_fetcher(config, fetcher)?;
    for item in results.iter_mut() {
        if !is_http_url(&item.url) {
            continue;
        }
        let page = match fetch_page(page_fetcher.as_ref(), &item.url) {
            Ok(page) => page,
            Err(err) if err.kind() == "fetch" => continue,
            Err(err) => return Err(err),
        };
        if !page.text.is_empty() {
            item.snippet = page.text.chars().take(500).collect();
        }
        if !page.title.is_empty() {
            item.metadata
                .insert("page_title".to_string(), Value::String(page.title));
        }
    }
    Ok(())
}

/// Results shown by `--dry-run` for a list of planned URLs.
pub fn dry_run_results(name: &str, title: &str, planned: &[String]) -> Vec<SearchResult> {
    planned
        .iter()
        .map(|url| {
            SearchResult::new(name, title, url)
                .snippet("No network request was made.")
                .meta("dry_run", Value::Bool(true))
        })
        .collect()
}

/// Shared pagination loop for HTML search adapters.
#[allow(clippy::too_many_arguments)]
pub fn execute_paginated(
    name: &str,
    dry_run_title: &str,
    config: &AppConfig,
    query: &SearchQuery,
    planned: Vec<String>,
    parse_html: fn(&str) -> Vec<SearchResult>,
    should_stop: fn(&str) -> bool,
    ready_css: &[&str],
    follow_links_enabled: bool,
    fetcher: Option<Arc<dyn PageFetcher>>,
) -> Result<Vec<SearchResult>, CrawlError> {
    if query.dry_run {
        return Ok(dry_run_results(name, dry_run_title, &planned));
    }
    let page_fetcher = open_fetcher(config, fetcher.clone())?;
    let mut collected: Vec<SearchResult> = Vec::new();
    let ready = (!ready_css.is_empty()).then_some(ready_css);
    for url in &planned {
        let html = page_fetcher.get(url, ready)?;
        collected.extend(parse_html(&html));
        if should_stop(&html) {
            break;
        }
        if collected.len() >= query.limit as usize {
            break;
        }
    }
    let mut unique = dedupe_and_limit(collected, query.limit);
    if query.follow_links || follow_links_enabled {
        attach_page_text(&mut unique, config, Some(page_fetcher))?;
    }
    Ok(unique)
}
