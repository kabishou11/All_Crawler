//! Offline parser demo using embedded fixtures (no network, no Chrome).

use serde_json::Value;

use crate::adapters::bing::parse_bing_html;
use crate::adapters::x_twitter::{parse_api_search, parse_graphql_search};
use crate::adapters::yahoo::parse_yahoo_html;
use crate::error::CrawlError;
use crate::models::SearchResult;

const BING_HTML: &str = include_str!("../fixtures/demo/bing_results.html");
const YAHOO_HTML: &str = include_str!("../fixtures/demo/yahoo_results.html");
const X_API_JSON: &str = include_str!("../fixtures/demo/x_api_search.json");
const X_GRAPHQL_JSON: &str = include_str!("../fixtures/demo/x_graphql_search.json");

/// Platforms shown by `all-crawler demo --platform all`.
pub const DEMO_PLATFORMS: [&str; 3] = ["bing", "yahoo", "x"];

fn parse_json(source: &str) -> Result<Value, CrawlError> {
    serde_json::from_str(source)
        .map_err(|err| CrawlError::adapter(format!("Bundled demo fixture is invalid: {err}")))
}

/// Parse the bundled sample SERP/JSON for `platform` without any network call.
pub fn demo_results(platform: &str) -> Result<Vec<SearchResult>, CrawlError> {
    let key = platform.trim().to_lowercase();
    match key.as_str() {
        "bing" => Ok(parse_bing_html(BING_HTML)),
        "yahoo" => Ok(parse_yahoo_html(YAHOO_HTML)),
        "x" | "twitter" => {
            let api = parse_api_search(&parse_json(X_API_JSON)?);
            let graphql = parse_graphql_search(&parse_json(X_GRAPHQL_JSON)?);
            Ok(api.into_iter().chain(graphql).collect())
        }
        _ => Err(CrawlError::adapter(format!(
            "Unknown demo platform {platform:?}. Choose one of: bing, yahoo, x, all."
        ))),
    }
}

/// All bundled demo results in `bing`, `yahoo`, `x` order.
pub fn all_demo_results() -> Result<Vec<SearchResult>, CrawlError> {
    let mut results = Vec::new();
    for platform in DEMO_PLATFORMS {
        results.extend(demo_results(platform)?);
    }
    Ok(results)
}
