//! X (Twitter) adapter.
//!
//! Two documented, user-supplied auth modes:
//!
//! * `api` — official X API v2 recent search with a bearer token from the
//!   developer portal. Supports `since` / `until` (mapped to `start_time` /
//!   `end_time`) and `next_token` pagination up to `limit`.
//! * `cookie` — cookies exported from the user's own logged-in browser session,
//!   plus a web bearer copied from that same session's DevTools. Single GraphQL
//!   page; GraphQL query ids rotate and must be refreshed from DevTools when a
//!   call fails.
//!
//! Cookie-session GraphQL parsing was adapted from caolvchong-top/twitter_download
//! (MIT). See NOTICE and licenses/twitter_download.MIT.txt. Bearer tokens are
//! never hard-coded.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use chrono::{DateTime, NaiveDate, NaiveDateTime, SecondsFormat, Utc};
use regex::Regex;
use serde_json::{json, Map, Value};
use url::Url;

use crate::adapters::base::Adapter;
use crate::browser::PageFetcher;
use crate::config::{AppConfig, XMode};
use crate::error::CrawlError;
use crate::models::{SearchQuery, SearchResult};

static CT0_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:^|;\s*)ct0=([^;]+)").unwrap());
static AUTH_TOKEN_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:^|;\s*)auth_token=([^;]+)").unwrap());
static COMPACT_DATE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d{8}$").unwrap());
static DATE_ONLY_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\d{4}-\d{2}-\d{2}$").unwrap());

/// Extract the `ct0` CSRF cookie value from a Cookie header string.
pub fn extract_ct0(cookie: &str) -> String {
    CT0_RE
        .captures(cookie)
        .and_then(|caps| caps.get(1))
        .map(|m| m.as_str().to_string())
        .unwrap_or_default()
}

/// True when the cookie string contains both `auth_token` and `ct0`.
pub fn cookie_has_session(cookie: &str) -> bool {
    AUTH_TOKEN_RE.is_match(cookie) && CT0_RE.is_match(cookie)
}

/// Normalize `YYYYMMDD` / `YYYY-MM-DD` / ISO-8601 into an X API timestamp.
pub fn format_time_bound(value: Option<&str>, name: &str) -> Result<Option<String>, CrawlError> {
    let Some(raw) = value else {
        return Ok(None);
    };
    let text = raw.trim();
    if text.is_empty() {
        return Ok(None);
    }
    if COMPACT_DATE_RE.is_match(text) {
        let candidate = format!("{}-{}-{}", &text[0..4], &text[4..6], &text[6..8]);
        if NaiveDate::parse_from_str(&candidate, "%Y-%m-%d").is_err() {
            return Err(CrawlError::query(format!(
                "{name} is not a valid date: {value:?}"
            )));
        }
        return Ok(Some(format!("{candidate}T00:00:00Z")));
    }
    if DATE_ONLY_RE.is_match(text) {
        if NaiveDate::parse_from_str(text, "%Y-%m-%d").is_err() {
            return Err(CrawlError::query(format!(
                "{name} is not a valid date: {value:?}"
            )));
        }
        return Ok(Some(format!("{text}T00:00:00Z")));
    }
    if let Ok(timestamp) = DateTime::parse_from_rfc3339(text) {
        return Ok(Some(
            timestamp
                .with_timezone(&Utc)
                .to_rfc3339_opts(SecondsFormat::AutoSi, true),
        ));
    }
    // X API timestamps require a timezone. Treat offset-less ISO datetimes as
    // UTC and normalize them to `...Z` instead of passing them through raw.
    for layout in [
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%dT%H:%M",
        "%Y-%m-%d %H:%M",
    ] {
        if let Ok(naive) = NaiveDateTime::parse_from_str(text, layout) {
            return Ok(Some(
                naive.and_utc().to_rfc3339_opts(SecondsFormat::AutoSi, true),
            ));
        }
    }
    Err(CrawlError::query(format!(
        "{name} must be YYYY-MM-DD, YYYYMMDD, or an ISO-8601 timestamp, got {value:?}"
    )))
}

fn json_text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::Bool(flag)) => flag.to_string(),
        _ => String::new(),
    }
}

fn json_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64().map(|n| n != 0.0).unwrap_or(false),
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => !map.is_empty(),
    }
}

fn short_title(text: &str) -> String {
    text.chars().take(80).collect()
}

/// Parse an X API v2 recent-search payload into results.
pub fn parse_api_search(payload: &Value) -> Vec<SearchResult> {
    let mut users: HashMap<String, &Value> = HashMap::new();
    if let Some(list) = payload
        .get("includes")
        .and_then(|includes| includes.get("users"))
        .and_then(Value::as_array)
    {
        for user in list {
            if let Some(id) = user.get("id") {
                let key = json_text(Some(id));
                if !key.is_empty() {
                    users.insert(key, user);
                }
            }
        }
    }
    let mut results = Vec::new();
    let Some(tweets) = payload.get("data").and_then(Value::as_array) else {
        return results;
    };
    for tweet in tweets {
        let author_id = json_text(tweet.get("author_id"));
        let user = users.get(&author_id).copied();
        let username = user
            .and_then(|user| user.get("username"))
            .map(|value| json_text(Some(value)))
            .unwrap_or_default();
        let tweet_id = json_text(tweet.get("id"));
        let url = if !username.is_empty() && !tweet_id.is_empty() {
            format!("https://x.com/{username}/status/{tweet_id}")
        } else {
            String::new()
        };
        let text = tweet.get("text").and_then(Value::as_str).unwrap_or("");
        let mut metadata = Map::new();
        metadata.insert("tweet_id".to_string(), Value::String(tweet_id));
        metadata.insert("source".to_string(), Value::String("api_v2".to_string()));
        results.push(
            SearchResult::new("x", short_title(text), url)
                .snippet(text)
                .author((!username.is_empty()).then_some(username))
                .published_at(
                    tweet
                        .get("created_at")
                        .and_then(Value::as_str)
                        .map(str::to_string),
                )
                .with_metadata(metadata),
        );
    }
    results
}

fn legacy_user(tweet: &Value) -> (String, String) {
    let legacy = tweet
        .get("core")
        .and_then(|core| core.get("user_results"))
        .and_then(|results| results.get("result"))
        .and_then(|result| result.get("legacy"));
    let display_name = legacy
        .and_then(|value| value.get("name"))
        .map(|value| json_text(Some(value)))
        .unwrap_or_default();
    let screen_name = legacy
        .and_then(|value| value.get("screen_name"))
        .map(|value| json_text(Some(value)))
        .unwrap_or_default();
    (display_name, screen_name)
}

fn unwrap_tweet(item: &Value) -> Option<&Value> {
    let mut node = item;
    for key in ["content", "item", "itemContent", "tweet_results", "result"] {
        if node.is_object() {
            if let Some(next) = node.get(key) {
                node = next;
            }
        }
    }
    if let Some(tweet) = node.get("tweet") {
        if tweet.is_object() && tweet.get("legacy").is_some() {
            node = tweet;
        }
    }
    if node.is_object() && node.get("legacy").is_some() {
        Some(node)
    } else {
        None
    }
}

fn result_from_legacy_tweet(tweet: &Value) -> Option<SearchResult> {
    let legacy = tweet.get("legacy").filter(|value| value.is_object());
    let legacy_get = |key: &str| legacy.and_then(|value| value.get(key));
    let (display_name, screen_name) = legacy_user(tweet);
    // Prefer the tweet's own id. `conversation_id_str` is the thread root and
    // would point replies at the wrong status, so never use it as a fallback.
    let status_id = [legacy_get("id_str"), tweet.get("rest_id")]
        .into_iter()
        .flatten()
        .map(|value| json_text(Some(value)))
        .find(|value| !value.is_empty())?;
    let handle = if screen_name.is_empty() {
        None
    } else {
        Some(format!("@{screen_name}"))
    };
    let url = if screen_name.is_empty() {
        String::new()
    } else {
        format!("https://x.com/{screen_name}/status/{status_id}")
    };
    let raw_text = legacy_get("full_text")
        .map(|value| json_text(Some(value)))
        .unwrap_or_default();
    let text = raw_text
        .split("https://t.co/")
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    let title = if text.is_empty() {
        status_id.clone()
    } else {
        short_title(&text)
    };
    let mut metadata = Map::new();
    metadata.insert("tweet_id".to_string(), Value::String(status_id));
    metadata.insert("display_name".to_string(), Value::String(display_name));
    metadata.insert(
        "favorite_count".to_string(),
        legacy_get("favorite_count").cloned().unwrap_or(Value::Null),
    );
    metadata.insert(
        "retweet_count".to_string(),
        legacy_get("retweet_count").cloned().unwrap_or(Value::Null),
    );
    metadata.insert(
        "source".to_string(),
        Value::String("cookie_graphql".to_string()),
    );
    Some(
        SearchResult::new("x", title, url)
            .snippet(text)
            .author(handle)
            .with_metadata(metadata),
    )
}

/// Parse X SearchTimeline GraphQL JSON. Adapted from twitter_download (MIT).
pub fn parse_graphql_search(payload: &Value) -> Vec<SearchResult> {
    let Some(instructions) = payload
        .pointer("/data/search_by_raw_query/search_timeline/timeline/instructions")
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    let mut items: Vec<&Value> = Vec::new();
    for block in instructions {
        let Some(object) = block.as_object() else {
            continue;
        };
        if object.contains_key("entries") {
            if let Some(entries) = object.get("entries").and_then(Value::as_array) {
                for entry in entries {
                    if entry.is_object() && entry.get("content").is_some() {
                        items.push(entry);
                    }
                }
            }
            continue;
        }
        if object.contains_key("moduleItems") {
            if let Some(module_items) = object.get("moduleItems").and_then(Value::as_array) {
                for item in module_items {
                    if item.is_object() {
                        items.push(item);
                    }
                }
            }
            continue;
        }
        if let Some(entry) = object.get("entry").filter(|entry| entry.is_object()) {
            if entry.get("content").map(json_truthy).unwrap_or(false) {
                items.push(entry);
            }
        }
    }
    let mut results = Vec::new();
    for item in items {
        let entry_id = json_text(item.get("entryId"));
        if entry_id.contains("promoted") {
            continue;
        }
        let Some(tweet) = unwrap_tweet(item) else {
            continue;
        };
        if let Some(parsed) = result_from_legacy_tweet(tweet) {
            results.push(parsed);
        }
    }
    results
}

/// Python `urllib.parse.quote(value)` with its default `safe='/'`.
fn quote_default(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~' | b'/') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Build the cookie-mode SearchTimeline GraphQL URL.
pub fn build_graphql_search_url(
    endpoint: &str,
    query_id: &str,
    raw_query: &str,
    count: u32,
    cursor: &str,
) -> String {
    let variables = json!({
        "rawQuery": raw_query,
        "count": count,
        "cursor": cursor,
        "querySource": "typed_query",
        "product": "Latest",
    });
    let features = json!({
        "rweb_tipjar_consumption_enabled": true,
        "responsive_web_graphql_exclude_directive_enabled": true,
        "verified_phone_label_enabled": false,
        "creator_subscriptions_tweet_preview_api_enabled": true,
        "responsive_web_graphql_timeline_navigation_enabled": true,
        "responsive_web_graphql_skip_user_profile_image_extensions_enabled": false,
        "communities_web_enable_tweet_community_results_fetch": true,
        "c9s_tweet_anatomy_moderator_badge_enabled": true,
        "articles_preview_enabled": true,
        "tweetypie_unmention_optimization_enabled": true,
        "responsive_web_edit_tweet_api_enabled": true,
        "graphql_is_translatable_rweb_tweet_is_translatable_enabled": true,
        "view_counts_everywhere_api_enabled": true,
        "longform_notetweets_consumption_enabled": true,
        "responsive_web_twitter_article_tweet_consumption_enabled": true,
        "tweet_awards_web_tipping_enabled": false,
        "creator_subscriptions_quote_tweet_preview_enabled": false,
        "freedom_of_speech_not_reach_fetch_enabled": true,
        "standardized_nudges_misinfo": true,
        "tweet_with_visibility_results_prefer_gql_limited_actions_policy_enabled": true,
        "rweb_video_timestamps_enabled": true,
        "longform_notetweets_rich_text_read_enabled": true,
        "longform_notetweets_inline_media_enabled": true,
        "responsive_web_enhance_cards_enabled": false,
    });
    let variables_text = serde_json::to_string(&variables).unwrap_or_default();
    let features_text = serde_json::to_string(&features).unwrap_or_default();
    let root = endpoint.trim_end_matches('/');
    format!(
        "{root}/{query_id}/SearchTimeline?variables={}&features={}",
        quote_default(&variables_text),
        quote_default(&features_text)
    )
}

/// Minimal HTTP response shape needed by the adapter.
#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status: u16,
    pub headers: HashMap<String, String>,
    pub body: String,
}

/// Blocking HTTP GET transport (injectable for offline tests).
pub trait HttpClient: Send + Sync {
    fn get(&self, url: &str, headers: &[(String, String)]) -> Result<HttpResponse, String>;
}

/// Real transport backed by `reqwest` (rustls).
pub struct ReqwestHttpClient {
    client: reqwest::blocking::Client,
}

impl ReqwestHttpClient {
    pub fn new() -> Result<Self, CrawlError> {
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(20))
            .build()
            .map_err(|err| CrawlError::fetch(format!("Could not build HTTP client: {err}")))?;
        Ok(Self { client })
    }
}

impl HttpClient for ReqwestHttpClient {
    fn get(&self, url: &str, headers: &[(String, String)]) -> Result<HttpResponse, String> {
        let mut request = self.client.get(url);
        for (name, value) in headers {
            request = request.header(name.as_str(), value.as_str());
        }
        let response = request.send().map_err(|err| err.to_string())?;
        let status = response.status().as_u16();
        let headers = response
            .headers()
            .iter()
            .filter_map(|(name, value)| {
                value
                    .to_str()
                    .ok()
                    .map(|text| (name.as_str().to_lowercase(), text.to_string()))
            })
            .collect();
        let body = response.text().map_err(|err| err.to_string())?;
        Ok(HttpResponse {
            status,
            headers,
            body,
        })
    }
}

fn truncate_chars(text: &str, limit: usize) -> String {
    text.chars().take(limit).collect()
}

fn rate_limit_message(label: &str, response: &HttpResponse) -> String {
    let reset = response
        .headers
        .get("x-rate-limit-reset")
        .map(|value| value.trim())
        .unwrap_or("");
    let hint = if !reset.is_empty() && reset.chars().all(|ch| ch.is_ascii_digit()) {
        reset
            .parse::<i64>()
            .ok()
            .and_then(|seconds| DateTime::<Utc>::from_timestamp(seconds, 0))
            .map(|moment| {
                format!(
                    " Rate limit resets at {}.",
                    moment.to_rfc3339_opts(SecondsFormat::Secs, false)
                )
            })
            .unwrap_or_default()
    } else {
        String::new()
    };
    format!(
        "{label} rate limit exceeded (HTTP 429).{hint} Wait for the reset window before retrying."
    )
}

/// X (Twitter) adapter.
pub struct XAdapter {
    config: AppConfig,
    client: Option<Arc<dyn HttpClient>>,
}

impl XAdapter {
    pub fn new(config: AppConfig) -> Self {
        Self {
            config,
            client: None,
        }
    }

    pub fn with_client(config: AppConfig, client: Arc<dyn HttpClient>) -> Self {
        Self {
            config,
            client: Some(client),
        }
    }

    fn http(&self) -> Result<Arc<dyn HttpClient>, CrawlError> {
        if let Some(client) = &self.client {
            return Ok(Arc::clone(client));
        }
        Ok(Arc::new(ReqwestHttpClient::new()?))
    }

    fn request(
        client: &dyn HttpClient,
        url: &str,
        label: &str,
        headers: &[(String, String)],
    ) -> Result<HttpResponse, CrawlError> {
        client
            .get(url, headers)
            .map_err(|err| CrawlError::fetch(format!("{label} request failed: {err}")))
    }

    fn json(response: &HttpResponse, label: &str) -> Result<Value, CrawlError> {
        let payload: Value = serde_json::from_str(&response.body)
            .map_err(|_| CrawlError::fetch(format!("{label} returned non-JSON")))?;
        if !payload.is_object() {
            return Err(CrawlError::fetch(format!(
                "{label} returned unexpected JSON (expected an object)"
            )));
        }
        Ok(payload)
    }

    fn search_api(&self, query: &SearchQuery) -> Result<Vec<SearchResult>, CrawlError> {
        let settings = &self.config.x;
        let token = &settings.bearer_token;
        let endpoint = format!(
            "{}/tweets/search/recent",
            settings.api_base.trim_end_matches('/')
        );
        let mut base_params: Vec<(String, String)> = vec![
            ("query".to_string(), query.text.clone()),
            (
                "tweet.fields".to_string(),
                "created_at,author_id,lang".to_string(),
            ),
            ("expansions".to_string(), "author_id".to_string()),
            ("user.fields".to_string(), "username,name".to_string()),
        ];
        let start_time = format_time_bound(query.since.as_deref(), "since")?;
        let end_time = format_time_bound(query.until.as_deref(), "until")?;
        if let Some(value) = &start_time {
            base_params.push(("start_time".to_string(), value.clone()));
        }
        if let Some(value) = &end_time {
            base_params.push(("end_time".to_string(), value.clone()));
        }
        if query.dry_run {
            let max_results = query.limit.clamp(10, 100);
            let mut params = base_params.clone();
            params.push(("max_results".to_string(), max_results.to_string()));
            let mut metadata = Map::new();
            metadata.insert("dry_run".to_string(), Value::Bool(true));
            let params_object: Map<String, Value> = params
                .into_iter()
                .map(|(key, value)| (key, Value::String(value)))
                .collect();
            metadata.insert("params".to_string(), Value::Object(params_object));
            metadata.insert("auth_present".to_string(), Value::Bool(!token.is_empty()));
            return Ok(vec![SearchResult::new(
                "x",
                "[dry-run] X API v2 recent search",
                endpoint,
            )
            .snippet(
                "No network request was made. Supply ALL_CRAWLER_X_BEARER_TOKEN for live calls.",
            )
            .with_metadata(metadata)]);
        }
        if token.is_empty() {
            return Err(CrawlError::auth(
                "X API mode needs ALL_CRAWLER_X_BEARER_TOKEN (developer portal bearer). \
                 This toolkit does not ship a token.",
            ));
        }
        let client = self.http()?;
        let headers = vec![
            ("user-agent".to_string(), self.config.user_agent.clone()),
            ("authorization".to_string(), format!("Bearer {token}")),
        ];
        let mut collected: Vec<SearchResult> = Vec::new();
        let mut next_token: Option<String> = None;
        while collected.len() < query.limit as usize {
            let remaining = query.limit - collected.len() as u32;
            let max_results = remaining.clamp(10, 100);
            let mut params = base_params.clone();
            params.push(("max_results".to_string(), max_results.to_string()));
            if let Some(token_value) = &next_token {
                params.push(("next_token".to_string(), token_value.clone()));
            }
            let url = api_url(&endpoint, &params)?;
            let response = Self::request(client.as_ref(), &url, "X API", &headers)?;
            match response.status {
                401 | 403 => {
                    return Err(CrawlError::auth(format!(
                        "X API rejected the bearer token (HTTP {})",
                        response.status
                    )));
                }
                429 => return Err(CrawlError::fetch(rate_limit_message("X API", &response))),
                status if status >= 400 => {
                    return Err(CrawlError::fetch(format!(
                        "X API returned HTTP {status}: {}",
                        truncate_chars(&response.body, 300)
                    )));
                }
                _ => {}
            }
            let payload = Self::json(&response, "X API")?;
            let batch = parse_api_search(&payload);
            collected.extend(batch.iter().cloned());
            next_token = payload
                .get("meta")
                .and_then(|meta| meta.get("next_token"))
                .and_then(Value::as_str)
                .filter(|value| !value.is_empty())
                .map(str::to_string);
            if next_token.is_none() || batch.is_empty() {
                break;
            }
        }
        collected.truncate(query.limit as usize);
        Ok(collected)
    }

    fn search_cookie(&self, query: &SearchQuery) -> Result<Vec<SearchResult>, CrawlError> {
        let settings = &self.config.x;
        let cookie = &settings.cookie;
        let web_bearer = &settings.web_bearer;
        let count = query.limit.clamp(10, 50);
        let graphql_url = build_graphql_search_url(
            &settings.graphql_endpoint,
            &settings.search_query_id,
            &query.text,
            count,
            "",
        );
        if query.dry_run {
            let mut metadata = Map::new();
            metadata.insert("dry_run".to_string(), Value::Bool(true));
            metadata.insert(
                "cookie_present".to_string(),
                Value::Bool(cookie_has_session(cookie)),
            );
            metadata.insert(
                "web_bearer_present".to_string(),
                Value::Bool(!web_bearer.is_empty()),
            );
            let dry_run_url = graphql_url
                .split('?')
                .next()
                .unwrap_or(&graphql_url)
                .to_string();
            return Ok(vec![SearchResult::new(
                "x",
                "[dry-run] X cookie-session search",
                dry_run_url,
            )
            .snippet(
                "No network request was made. Cookie mode needs ALL_CRAWLER_X_COOKIE \
                 (auth_token and ct0 from your own session) and ALL_CRAWLER_X_WEB_BEARER \
                 (Authorization bearer copied from your own DevTools).",
            )
            .with_metadata(metadata)]);
        }
        if !cookie_has_session(cookie) {
            return Err(CrawlError::auth(
                "Cookie mode needs ALL_CRAWLER_X_COOKIE from your own logged-in session, \
                 including auth_token and ct0. Do not use anyone else's cookies.",
            ));
        }
        if web_bearer.is_empty() {
            return Err(CrawlError::auth(
                "Cookie mode needs ALL_CRAWLER_X_WEB_BEARER copied from the Authorization \
                 header of your own browser session. This project does not embed a web token.",
            ));
        }
        let authorization = if web_bearer.to_lowercase().starts_with("bearer ") {
            web_bearer.clone()
        } else {
            format!("Bearer {web_bearer}")
        };
        let headers = vec![
            ("user-agent".to_string(), self.config.user_agent.clone()),
            ("authorization".to_string(), authorization),
            ("cookie".to_string(), cookie.clone()),
            ("x-csrf-token".to_string(), extract_ct0(cookie)),
            (
                "referer".to_string(),
                format!(
                    "https://x.com/search?q={}&src=typed_query",
                    quote_default(&query.text)
                ),
            ),
        ];
        let client = self.http()?;
        let response = Self::request(client.as_ref(), &graphql_url, "X GraphQL", &headers)?;
        match response.status {
            401 | 403 => {
                return Err(CrawlError::auth(format!(
                    "X cookie session was rejected (HTTP {}). Refresh cookies from your own \
                     browser. GraphQL query ids also rotate; set x.search_query_id from \
                     DevTools if needed.",
                    response.status
                )));
            }
            429 => {
                return Err(CrawlError::fetch(rate_limit_message(
                    "X GraphQL",
                    &response,
                )))
            }
            status if status >= 400 => {
                return Err(CrawlError::fetch(format!(
                    "X GraphQL returned HTTP {status}: {}",
                    truncate_chars(&response.body, 300)
                )));
            }
            _ => {}
        }
        let payload = Self::json(&response, "X GraphQL")?;
        let mut results = parse_graphql_search(&payload);
        results.truncate(query.limit as usize);
        Ok(results)
    }
}

fn api_url(endpoint: &str, params: &[(String, String)]) -> Result<String, CrawlError> {
    let mut url = Url::parse(endpoint)
        .map_err(|err| CrawlError::fetch(format!("Invalid X API URL: {err}")))?;
    {
        let mut pairs = url.query_pairs_mut();
        for (key, value) in params {
            pairs.append_pair(key, value);
        }
    }
    Ok(url.into())
}

impl Adapter for XAdapter {
    fn name(&self) -> &str {
        "x"
    }

    fn search(
        &self,
        query: &SearchQuery,
        _fetcher: Option<Arc<dyn PageFetcher>>,
    ) -> Result<Vec<SearchResult>, CrawlError> {
        match self.config.x.mode {
            XMode::Cookie => self.search_cookie(query),
            XMode::Api => self.search_api(query),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_bound_normalization() {
        assert_eq!(format_time_bound(None, "since").unwrap(), None);
        assert_eq!(format_time_bound(Some(""), "since").unwrap(), None);
        assert_eq!(
            format_time_bound(Some(" 20260102 "), "since")
                .unwrap()
                .as_deref(),
            Some("2026-01-02T00:00:00Z")
        );
        assert_eq!(
            format_time_bound(Some("2026-01-02"), "since")
                .unwrap()
                .as_deref(),
            Some("2026-01-02T00:00:00Z")
        );
        assert_eq!(
            format_time_bound(Some("2026-01-02T03:04:05Z"), "since")
                .unwrap()
                .as_deref(),
            Some("2026-01-02T03:04:05Z")
        );
        assert_eq!(
            format_time_bound(Some("2026-01-02T03:04:05"), "since")
                .unwrap()
                .as_deref(),
            Some("2026-01-02T03:04:05Z")
        );
        assert_eq!(
            format_time_bound(Some("2026-01-02 03:04"), "until")
                .unwrap()
                .as_deref(),
            Some("2026-01-02T03:04:00Z")
        );
        assert_eq!(
            format_time_bound(Some("2026-01-02T03:04:05.500"), "since")
                .unwrap()
                .as_deref(),
            Some("2026-01-02T03:04:05.500Z")
        );
        assert_eq!(
            format_time_bound(Some("2026-01-02T03:04:05+08:00"), "since")
                .unwrap()
                .as_deref(),
            Some("2026-01-01T19:04:05Z")
        );
        for (value, name) in [
            ("20261340", "since"),
            ("2026-13-40", "until"),
            ("2026-02-30T03:04:05", "since"),
            ("not-a-date", "until"),
        ] {
            let err = format_time_bound(Some(value), name).unwrap_err();
            assert_eq!(err.kind(), "query");
            assert!(err.to_string().contains(name));
        }
    }

    #[test]
    fn cookie_helpers() {
        let cookie = "auth_token=aaa; ct0=csrf-value;";
        assert!(cookie_has_session(cookie));
        assert_eq!(extract_ct0(cookie), "csrf-value");
        assert!(!cookie_has_session("auth_token=only"));
    }

    #[test]
    fn parses_incomplete_payloads() {
        assert!(parse_api_search(&json!({})).is_empty());
        assert!(parse_graphql_search(&json!({})).is_empty());
        let timeline = json!({
            "data": {"search_by_raw_query": {"search_timeline": {"timeline": {
                "instructions": [
                    {"entries": [{"entryId": "promoted-tweet", "content": {}}, "not-a-dict"]},
                    {"moduleItems": [{"entryId": "tweet-1", "content": {}}, "junk"]},
                    {"entry": {"content": {}}}
                ]
            }}}}
        });
        assert!(parse_graphql_search(&timeline).is_empty());
    }

    #[test]
    fn graphql_url_has_timeline_and_features() {
        let url = build_graphql_search_url(
            "https://twitter.com/i/api/graphql/",
            "abc",
            "from:ada",
            10,
            "",
        );
        assert!(url.starts_with("https://twitter.com/i/api/graphql/abc/SearchTimeline?variables="));
        assert!(url.contains("&features="));
        assert!(url.contains("rawQuery%22%3A%22from%3Aada"));
    }
}
