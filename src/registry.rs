//! Adapter registry: name resolution, aliases, and metadata.

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::{json, Value};

use crate::adapters::{Adapter, BingAdapter, XAdapter, XhsAdapter, YahooAdapter};
use crate::config::AppConfig;
use crate::error::CrawlError;

/// Case-insensitive aliases accepted by the CLI and MCP tools.
pub const ALIASES: &[(&str, &str)] = &[
    ("bing", "bing"),
    ("yahoo", "yahoo"),
    ("x", "x"),
    ("twitter", "x"),
    ("xhs", "xhs"),
    ("xiaohongshu", "xhs"),
];

/// Metadata rows printed by `all-crawler adapters` and `list_adapters`.
pub fn describe_adapters() -> Vec<Value> {
    vec![
        json!({
            "name": "bing",
            "status": "built-in",
            "notes": "Chrome via chromedriver W3C WebDriver. No anti-bot bypass."
        }),
        json!({
            "name": "yahoo",
            "status": "built-in",
            "notes": "Chrome via chromedriver W3C WebDriver. Stops on human-check pages."
        }),
        json!({
            "name": "x",
            "status": "built-in",
            "notes": "Official API v2 (bearer) or user-supplied cookie session."
        }),
        json!({
            "name": "xhs",
            "status": "optional-plugin",
            "notes": "Not bundled. Configure an external xhs.plugin_command."
        }),
    ]
}

/// Holds one adapter instance per canonical name.
pub struct AdapterRegistry {
    config: AppConfig,
    adapters: HashMap<String, Arc<dyn Adapter>>,
}

impl AdapterRegistry {
    pub fn new(config: AppConfig) -> Self {
        let mut adapters: HashMap<String, Arc<dyn Adapter>> = HashMap::new();
        adapters.insert(
            "bing".to_string(),
            Arc::new(BingAdapter::new(config.clone())),
        );
        adapters.insert(
            "yahoo".to_string(),
            Arc::new(YahooAdapter::new(config.clone())),
        );
        adapters.insert("x".to_string(), Arc::new(XAdapter::new(config.clone())));
        adapters.insert("xhs".to_string(), Arc::new(XhsAdapter::new(config.clone())));
        Self { config, adapters }
    }

    /// Build a registry with caller-supplied adapters (for library tests and
    /// custom integrations).
    pub fn with_adapters(config: AppConfig, adapters: HashMap<String, Arc<dyn Adapter>>) -> Self {
        Self { config, adapters }
    }

    pub fn config(&self) -> &AppConfig {
        &self.config
    }

    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.adapters.keys().cloned().collect();
        names.sort();
        names
    }

    /// Resolve an alias like `twitter` or `xiaohongshu` to its canonical name.
    pub fn resolve(&self, name: &str) -> Result<String, CrawlError> {
        let key = name.trim().to_lowercase();
        ALIASES
            .iter()
            .find(|(alias, _)| *alias == key)
            .map(|(_, canonical)| canonical.to_string())
            .ok_or_else(|| {
                CrawlError::adapter(format!(
                    "Unknown adapter {name:?}. Built-in: bing, yahoo, x. Optional: xhs."
                ))
            })
    }

    /// Get the adapter for a name or alias.
    pub fn get(&self, name: &str) -> Result<Arc<dyn Adapter>, CrawlError> {
        let canonical = self.resolve(name)?;
        self.adapters.get(&canonical).cloned().ok_or_else(|| {
            CrawlError::adapter(format!(
                "Unknown adapter {name:?}. Built-in: bing, yahoo, x. Optional: xhs."
            ))
        })
    }

    pub fn describe(&self) -> Vec<Value> {
        describe_adapters()
    }
}
