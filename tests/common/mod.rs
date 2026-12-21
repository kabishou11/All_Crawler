#![allow(dead_code)]
//! Shared helpers for the integration tests: fetcher fakes and a test config.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use all_crawler::browser::PageFetcher;
use all_crawler::config::{config_from_yaml, AppConfig};
use all_crawler::error::CrawlError;

/// Standard offline test config (no delays, one page, test bearer token).
pub fn app_config() -> AppConfig {
    config_from_yaml(
        r#"
request_delay_seconds: 0
bing:
  max_pages: 1
  regions: ["US"]
yahoo:
  max_pages: 1
x:
  mode: api
  bearer_token: test-token
"#,
    )
    .unwrap()
}

/// Build a config from YAML text, panicking on invalid input.
pub fn config_from(text: &str) -> AppConfig {
    config_from_yaml(text).unwrap()
}

/// Returns the same HTML for every URL and records every request.
#[derive(Clone)]
pub struct StaticFetcher {
    html: String,
    urls: Arc<Mutex<Vec<String>>>,
    ready_css: Arc<Mutex<Vec<Option<Vec<String>>>>>,
}

impl StaticFetcher {
    pub fn new(html: impl Into<String>) -> Self {
        Self {
            html: html.into(),
            urls: Arc::new(Mutex::new(Vec::new())),
            ready_css: Arc::new(Mutex::new(Vec::new())),
        }
    }

    pub fn urls(&self) -> Vec<String> {
        self.urls.lock().unwrap().clone()
    }

    pub fn ready_css(&self) -> Vec<Option<Vec<String>>> {
        self.ready_css.lock().unwrap().clone()
    }
}

impl PageFetcher for StaticFetcher {
    fn get(&self, url: &str, ready_css: Option<&[&str]>) -> Result<String, CrawlError> {
        self.urls.lock().unwrap().push(url.to_string());
        self.ready_css
            .lock()
            .unwrap()
            .push(ready_css.map(|selectors| selectors.iter().map(|css| css.to_string()).collect()));
        Ok(self.html.clone())
    }
}

/// Returns per-URL HTML; unknown URLs fail unless a fallback was configured.
#[derive(Clone)]
pub struct MappingFetcher {
    pages: HashMap<String, String>,
    fallback: Option<String>,
    urls: Arc<Mutex<Vec<String>>>,
}

impl MappingFetcher {
    pub fn new(pages: impl IntoIterator<Item = (String, String)>) -> Self {
        Self::with_fallback(pages, None)
    }

    pub fn with_fallback(
        pages: impl IntoIterator<Item = (String, String)>,
        fallback: Option<&str>,
    ) -> Self {
        Self {
            pages: pages.into_iter().collect(),
            fallback: fallback.map(str::to_string),
            urls: Arc::new(Mutex::new(Vec::new())),
        }
    }

    pub fn urls(&self) -> Vec<String> {
        self.urls.lock().unwrap().clone()
    }
}

impl PageFetcher for MappingFetcher {
    fn get(&self, url: &str, _ready_css: Option<&[&str]>) -> Result<String, CrawlError> {
        self.urls.lock().unwrap().push(url.to_string());
        if let Some(html) = self.pages.get(url) {
            return Ok(html.clone());
        }
        if let Some(fallback) = &self.fallback {
            return Ok(fallback.clone());
        }
        Err(CrawlError::fetch(format!("no fixture page for {url}")))
    }
}
