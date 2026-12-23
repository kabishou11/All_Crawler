//! Data models shared by adapters, the CLI, and the MCP server.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::error::CrawlError;

/// Hard upper bound for `SearchQuery::limit`.
pub const MAX_LIMIT: u32 = 1000;

/// A validated search request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchQuery {
    /// Trimmed, non-empty search text.
    pub text: String,
    /// Maximum results to return (`1..=1000`).
    pub limit: u32,
    pub region: Option<String>,
    pub language: Option<String>,
    pub since: Option<String>,
    pub until: Option<String>,
    /// Ask adapters to describe planned requests without any network call.
    pub dry_run: bool,
    /// Fetch each result page and attach `metadata.page_title` + snippet.
    pub follow_links: bool,
}

impl SearchQuery {
    /// Build a validated query with the default options.
    pub fn new(text: impl Into<String>, limit: i64) -> Result<Self, CrawlError> {
        let text = text.into().trim().to_string();
        if text.is_empty() {
            return Err(CrawlError::query("query text is required"));
        }
        if limit < 1 {
            return Err(CrawlError::query("limit must be >= 1"));
        }
        if limit > i64::from(MAX_LIMIT) {
            return Err(CrawlError::query(format!("limit must be <= {MAX_LIMIT}")));
        }
        Ok(Self {
            text,
            limit: limit as u32,
            region: None,
            language: None,
            since: None,
            until: None,
            dry_run: false,
            follow_links: false,
        })
    }

    pub fn region(mut self, value: impl Into<String>) -> Self {
        self.region = non_empty(value.into());
        self
    }

    pub fn language(mut self, value: impl Into<String>) -> Self {
        self.language = non_empty(value.into());
        self
    }

    pub fn since(mut self, value: impl Into<String>) -> Self {
        self.since = non_empty(value.into());
        self
    }

    pub fn until(mut self, value: impl Into<String>) -> Self {
        self.until = non_empty(value.into());
        self
    }

    pub fn dry_run(mut self, value: bool) -> Self {
        self.dry_run = value;
        self
    }

    pub fn follow_links(mut self, value: bool) -> Self {
        self.follow_links = value;
        self
    }
}

fn non_empty(value: String) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// One search result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchResult {
    #[serde(default = "default_platform")]
    pub platform: String,
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub snippet: String,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub published_at: Option<String>,
    #[serde(default)]
    pub metadata: Map<String, Value>,
}

fn default_platform() -> String {
    "xhs".to_string()
}

impl SearchResult {
    /// Create a result with empty optional fields.
    pub fn new(
        platform: impl Into<String>,
        title: impl Into<String>,
        url: impl Into<String>,
    ) -> Self {
        Self {
            platform: platform.into(),
            title: title.into(),
            url: url.into(),
            snippet: String::new(),
            author: None,
            published_at: None,
            metadata: Map::new(),
        }
    }

    pub fn snippet(mut self, value: impl Into<String>) -> Self {
        self.snippet = value.into();
        self
    }

    pub fn author(mut self, value: Option<String>) -> Self {
        self.author = value;
        self
    }

    pub fn published_at(mut self, value: Option<String>) -> Self {
        self.published_at = value;
        self
    }

    pub fn meta(mut self, key: impl Into<String>, value: Value) -> Self {
        self.metadata.insert(key.into(), value);
        self
    }

    pub fn with_metadata(mut self, metadata: Map<String, Value>) -> Self {
        self.metadata = metadata;
        self
    }

    /// Serialize to a JSON object (the same shape as `serde_json::to_value`).
    pub fn to_json(&self) -> Value {
        serde_json::to_value(self).expect("SearchResult always serializes")
    }
}

/// Fetched page content returned by `fetch()` helpers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageContent {
    pub url: String,
    pub title: String,
    pub text: String,
    #[serde(default)]
    pub metadata: Map<String, Value>,
}

impl PageContent {
    pub fn new(url: impl Into<String>, title: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            title: title.into(),
            text: text.into(),
            metadata: Map::new(),
        }
    }

    pub fn to_json(&self) -> Value {
        serde_json::to_value(self).expect("PageContent always serializes")
    }
}

/// Convert a list of results into JSON objects.
pub fn results_to_json(results: &[SearchResult]) -> Vec<Value> {
    results.iter().map(SearchResult::to_json).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_validation() {
        let query = SearchQuery::new("  cats  ", 5).unwrap();
        assert_eq!(query.text, "cats");
        assert_eq!(query.limit, 5);
        assert_eq!(query.clone().region("").region, None);
        assert_eq!(
            query
                .clone()
                .region("  US  ")
                .language(" en ")
                .region
                .as_deref(),
            Some("US")
        );
        assert_eq!(
            query
                .clone()
                .since(" 2026-01-01 ")
                .until("  ")
                .since
                .as_deref(),
            Some("2026-01-01")
        );
        assert_eq!(query.clone().language("   ").language, None);
        assert_eq!(query.clone().since("2026-01-01").until("").until, None);
        assert!(SearchQuery::new("   ", 5)
            .unwrap_err()
            .to_string()
            .contains("required"));
        assert!(SearchQuery::new("x", 0)
            .unwrap_err()
            .to_string()
            .contains(">= 1"));
        assert!(SearchQuery::new("x", 1001)
            .unwrap_err()
            .to_string()
            .contains("<= 1000"));
        assert_eq!(SearchQuery::new("x", 1000).unwrap().limit, 1000);
    }

    #[test]
    fn result_serialization_and_builders() {
        let result = SearchResult::new("bing", "Apache", "https://example.com")
            .snippet("text")
            .author(Some("ada".into()))
            .published_at(Some("2026-01-01".into()))
            .meta("k", Value::Bool(true));
        let value = result.to_json();
        assert_eq!(value["platform"], "bing");
        assert_eq!(value["author"], "ada");
        assert_eq!(value["metadata"]["k"], true);
        let round: SearchResult = serde_json::from_value(value).unwrap();
        assert_eq!(round, result);
        let page = PageContent::new("https://example.com", "T", "body");
        assert_eq!(page.to_json()["title"], "T");
        let bare: SearchResult = serde_json::from_str(r#"{"title":"t","url":"u"}"#).unwrap();
        assert_eq!(bare.platform, "xhs");
        assert!(results_to_json(&[bare]).len() == 1);
    }
}
