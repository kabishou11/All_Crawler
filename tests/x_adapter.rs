//! X (Twitter) adapter tests with an injected mock HTTP transport.

mod common;

use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use all_crawler::adapters::x_twitter::{
    cookie_has_session, parse_api_search, parse_graphql_search, HttpClient, HttpResponse, XAdapter,
};
use all_crawler::adapters::Adapter;
use all_crawler::config::XMode;
use all_crawler::models::SearchQuery;
use common::config_from;

const X_API_JSON: &str = include_str!("fixtures/x_api_search.json");
const X_GRAPHQL_JSON: &str = include_str!("fixtures/x_graphql_search.json");

type Handler = Arc<dyn Fn(&str, &[(String, String)]) -> Result<HttpResponse, String> + Send + Sync>;
type RecordedRequests = Vec<(String, Vec<(String, String)>)>;

#[derive(Clone)]
struct MockClient {
    handler: Handler,
    requests: Arc<Mutex<RecordedRequests>>,
}

impl MockClient {
    fn new(
        handler: impl Fn(&str, &[(String, String)]) -> Result<HttpResponse, String>
            + Send
            + Sync
            + 'static,
    ) -> Self {
        Self {
            handler: Arc::new(handler),
            requests: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn requests(&self) -> RecordedRequests {
        self.requests.lock().unwrap().clone()
    }

    fn header(&self, index: usize, name: &str) -> Option<String> {
        self.requests()[index]
            .1
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.clone())
    }
}

impl HttpClient for MockClient {
    fn get(&self, url: &str, headers: &[(String, String)]) -> Result<HttpResponse, String> {
        self.requests
            .lock()
            .unwrap()
            .push((url.to_string(), headers.to_vec()));
        (self.handler)(url, headers)
    }
}

fn response(status: u16, body: impl Into<String>) -> HttpResponse {
    HttpResponse {
        status,
        headers: Default::default(),
        body: body.into(),
    }
}

fn response_json(status: u16, payload: &Value) -> HttpResponse {
    response(status, serde_json::to_string(payload).unwrap())
}

fn response_with_reset(status: u16, reset: &str, body: impl Into<String>) -> HttpResponse {
    HttpResponse {
        status,
        headers: [("x-rate-limit-reset".to_string(), reset.to_string())].into(),
        body: body.into(),
    }
}

fn api_payload(ids: &[&str], next_token: Option<&str>) -> Value {
    let data: Vec<Value> = ids
        .iter()
        .map(|tweet_id| {
            json!({
                "id": tweet_id,
                "text": format!("tweet {tweet_id}"),
                "author_id": "7",
                "created_at": "2026-01-03T00:00:00.000Z",
            })
        })
        .collect();
    let mut payload = json!({
        "data": data,
        "includes": {"users": [{"id": "7", "username": "ada", "name": "Ada"}]},
    });
    if let Some(token) = next_token {
        payload["meta"] = json!({"next_token": token});
    }
    payload
}

fn api_cfg(token: &str) -> all_crawler::config::AppConfig {
    config_from(&format!(
        "x:\n  mode: api\n  bearer_token: \"{}\"\nrequest_delay_seconds: 0\n",
        token
    ))
}

fn cookie_cfg() -> all_crawler::config::AppConfig {
    config_from(
        "x:\n  mode: cookie\n  cookie: \"auth_token=aaa; ct0=csrf;\"\n  web_bearer: \"Bearer x\"\nrequest_delay_seconds: 0\n",
    )
}

fn search(
    adapter: &XAdapter,
    text: &str,
    limit: i64,
) -> Result<Vec<all_crawler::models::SearchResult>, all_crawler::error::CrawlError> {
    adapter.search(&SearchQuery::new(text, limit).unwrap(), None)
}

#[test]
fn parse_api_fixture() {
    let payload: Value = serde_json::from_str(X_API_JSON).unwrap();
    let results = parse_api_search(&payload);
    assert_eq!(results[0].url, "https://x.com/ada/status/123");
    assert_eq!(results[0].author.as_deref(), Some("ada"));
}

#[test]
fn parse_graphql_fixture() {
    let payload: Value = serde_json::from_str(X_GRAPHQL_JSON).unwrap();
    let results = parse_graphql_search(&payload);
    assert_eq!(results.len(), 1);
    assert!(results[0].url.ends_with("/status/999"));
    assert!(!results[0].snippet.contains("t.co"));
}

#[test]
fn graphql_prefers_tweet_id_and_rest_id_fallback() {
    let timeline = |tweet: Value| {
        json!({
            "data": {"search_by_raw_query": {"search_timeline": {"timeline": {
                "instructions": [{"entries": [{
                    "entryId": "tweet-1",
                    "content": {"itemContent": {"tweet_results": {"result": tweet}}},
                }]}]
            }}}}
        })
    };
    let user =
        json!({"user_results": {"result": {"legacy": {"name": "Ada", "screen_name": "ada"}}}});
    let reply = json!({
        "rest_id": "777",
        "core": user.clone(),
        "legacy": {"id_str": "555", "conversation_id_str": "999", "full_text": "a reply"},
    });
    let results = parse_graphql_search(&timeline(reply));
    assert_eq!(results[0].url, "https://x.com/ada/status/555");
    assert_eq!(results[0].metadata["tweet_id"], "555");

    let rest_only = json!({
        "rest_id": "777",
        "core": user.clone(),
        "legacy": {"conversation_id_str": "999", "full_text": "rest id only"},
    });
    let results = parse_graphql_search(&timeline(rest_only));
    assert_eq!(results[0].url, "https://x.com/ada/status/777");
    assert_eq!(results[0].metadata["tweet_id"], "777");

    let conversation_only = json!({
        "core": user,
        "legacy": {"conversation_id_str": "999", "full_text": "no own id"},
    });
    assert!(parse_graphql_search(&timeline(conversation_only)).is_empty());
}

#[test]
fn api_mode_live_call_mocked() {
    let payload: Value = serde_json::from_str(X_API_JSON).unwrap();
    let client = MockClient::new(move |url, headers| {
        assert!(url.contains("tweets/search/recent"));
        let auth = headers
            .iter()
            .find(|(key, _)| key == "authorization")
            .map(|(_, value)| value.clone())
            .unwrap_or_default();
        assert_eq!(auth, "Bearer test-token");
        Ok(response_json(200, &payload))
    });
    let adapter = XAdapter::with_client(api_cfg("test-token"), Arc::new(client));
    let results = search(&adapter, "hello", 10).unwrap();
    assert_eq!(results[0].author.as_deref(), Some("ada"));
}

#[test]
fn api_mode_requires_token() {
    let adapter = XAdapter::new(api_cfg(""));
    let err = search(&adapter, "hello", 5).unwrap_err();
    assert_eq!(err.kind(), "auth");
    assert!(err.to_string().contains("BEARER"));
}

#[test]
fn cookie_mode_requires_user_tokens() {
    let cfg = config_from("x:\n  mode: cookie\n");
    let adapter = XAdapter::new(cfg);
    let err = search(&adapter, "hello", 5).unwrap_err();
    assert_eq!(err.kind(), "auth");
}

#[test]
fn cookie_mode_mocked_graphql() {
    let payload: Value = serde_json::from_str(X_GRAPHQL_JSON).unwrap();
    let client = MockClient::new(move |url, headers| {
        assert!(url.contains("SearchTimeline"));
        let csrf = headers
            .iter()
            .find(|(key, _)| key == "x-csrf-token")
            .map(|(_, value)| value.clone())
            .unwrap_or_default();
        assert_eq!(csrf, "csrf");
        let cookie = headers
            .iter()
            .find(|(key, _)| key == "cookie")
            .map(|(_, value)| value.clone())
            .unwrap_or_default();
        assert!(cookie.contains("auth_token=aaa"));
        Ok(response_json(200, &payload))
    });
    let adapter = XAdapter::with_client(cookie_cfg(), Arc::new(client));
    let results = search(&adapter, "hello", 5).unwrap();
    assert_eq!(results[0].metadata["source"], "cookie_graphql");
}

#[test]
fn api_dry_run_includes_bounds_and_limit() {
    let adapter = XAdapter::new(api_cfg(""));
    let query = SearchQuery::new("python", 25)
        .unwrap()
        .since("2026-01-01")
        .until("20260131")
        .dry_run(true);
    let results = adapter.search(&query, None).unwrap();
    assert_eq!(results.len(), 1);
    let meta = &results[0].metadata;
    assert_eq!(meta["dry_run"], true);
    assert_eq!(meta["auth_present"], false);
    assert_eq!(meta["params"]["max_results"], "25");
    assert_eq!(meta["params"]["start_time"], "2026-01-01T00:00:00Z");
    assert_eq!(meta["params"]["end_time"], "2026-01-31T00:00:00Z");
    assert_eq!(meta["params"]["query"], "python");

    let naive = SearchQuery::new("python", 5)
        .unwrap()
        .since("2026-01-01 12:30")
        .dry_run(true);
    let results = adapter.search(&naive, None).unwrap();
    assert_eq!(
        results[0].metadata["params"]["start_time"],
        "2026-01-01T12:30:00Z"
    );
}

#[test]
fn api_dry_run_rejects_invalid_bound() {
    let adapter = XAdapter::new(api_cfg(""));
    let query = SearchQuery::new("python", 5)
        .unwrap()
        .since("garbage")
        .dry_run(true);
    let err = adapter.search(&query, None).unwrap_err();
    assert_eq!(err.kind(), "query");
}

#[test]
fn api_pagination_uses_next_token() {
    let client = MockClient::new(move |url, _| {
        if !url.contains("next_token") {
            return Ok(response_json(
                200,
                &api_payload(&["1", "2"], Some("page-2")),
            ));
        }
        Ok(response_json(200, &api_payload(&["3"], None)))
    });
    let adapter = XAdapter::with_client(api_cfg("token-123456"), Arc::new(client.clone()));
    let results = search(&adapter, "python", 3).unwrap();
    let ids: Vec<&str> = results
        .iter()
        .map(|item| item.metadata["tweet_id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, vec!["1", "2", "3"]);
    assert_eq!(client.requests().len(), 2);
    assert!(client.requests()[0].0.contains("max_results=10"));
    assert!(client.requests()[1].0.contains("next_token=page-2"));
    assert_eq!(
        client.header(0, "authorization").unwrap(),
        "Bearer token-123456"
    );
}

#[test]
fn api_pagination_stops_without_next_token() {
    let client = MockClient::new(|_, _| Ok(response_json(200, &api_payload(&["1"], None))));
    let adapter = XAdapter::with_client(api_cfg("token-123456"), Arc::new(client.clone()));
    let results = search(&adapter, "python", 5).unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(client.requests().len(), 1);
}

#[test]
fn api_pagination_stops_on_empty_batch() {
    let client = MockClient::new(|_, _| {
        Ok(response_json(
            200,
            &json!({"meta": {"next_token": "still"}}),
        ))
    });
    let adapter = XAdapter::with_client(api_cfg("token-123456"), Arc::new(client.clone()));
    let results = search(&adapter, "python", 5).unwrap();
    assert!(results.is_empty());
    assert_eq!(client.requests().len(), 1);
}

#[test]
fn api_auth_errors() {
    for status in [401, 403] {
        let client = MockClient::new(move |_, _| {
            Ok(response_json(status, &json!({"title": "Unauthorized"})))
        });
        let adapter = XAdapter::with_client(api_cfg("token-123456"), Arc::new(client));
        let err = search(&adapter, "python", 1).unwrap_err();
        assert_eq!(err.kind(), "auth");
        assert!(err.to_string().contains(&status.to_string()));
    }
}

#[test]
fn api_rate_limit_includes_reset_time() {
    let client = MockClient::new(|_, _| Ok(response_with_reset(429, "1767225600", "slow down")));
    let adapter = XAdapter::with_client(api_cfg("token-123456"), Arc::new(client));
    let err = search(&adapter, "python", 1).unwrap_err();
    assert_eq!(err.kind(), "fetch");
    assert!(err.to_string().contains("2026-01-01T00:00:00+00:00"));
}

#[test]
fn api_rate_limit_without_reset_header() {
    let client = MockClient::new(|_, _| Ok(response(429, "slow down")));
    let adapter = XAdapter::with_client(api_cfg("token-123456"), Arc::new(client));
    let err = search(&adapter, "python", 1).unwrap_err();
    assert!(err.to_string().contains("rate limit exceeded"));
}

#[test]
fn api_server_error_and_bad_json() {
    let cfg = api_cfg("token-123456");
    let client = MockClient::new(|_, _| Ok(response(500, "boom")));
    let adapter = XAdapter::with_client(cfg.clone(), Arc::new(client));
    let err = search(&adapter, "python", 1).unwrap_err();
    assert!(err.to_string().contains("HTTP 500"));

    let client = MockClient::new(|_, _| Ok(response(200, "not json")));
    let adapter = XAdapter::with_client(cfg.clone(), Arc::new(client));
    let err = search(&adapter, "python", 1).unwrap_err();
    assert!(err.to_string().contains("non-JSON"));

    let client = MockClient::new(|_, _| Ok(response_json(200, &json!(["a", "b"]))));
    let adapter = XAdapter::with_client(cfg, Arc::new(client));
    let err = search(&adapter, "python", 1).unwrap_err();
    assert!(err.to_string().contains("expected an object"));
}

#[test]
fn api_network_error_wrapped() {
    let client = MockClient::new(|_, _| Err("offline".to_string()));
    let adapter = XAdapter::with_client(api_cfg("token-123456"), Arc::new(client));
    let err = search(&adapter, "python", 1).unwrap_err();
    assert_eq!(err.kind(), "fetch");
    assert!(err.to_string().contains("request failed"));
}

#[test]
fn cookie_mode_dry_run_metadata() {
    let adapter = XAdapter::new(cookie_cfg());
    let query = SearchQuery::new("python", 5).unwrap().dry_run(true);
    let results = adapter.search(&query, None).unwrap();
    assert_eq!(results[0].metadata["cookie_present"], true);
    assert_eq!(results[0].metadata["web_bearer_present"], true);
    assert!(results[0].url.ends_with("/SearchTimeline"));
    assert!(!results[0].url.contains('?'));
}

#[test]
fn cookie_mode_requires_web_bearer() {
    let cfg = config_from("x:\n  mode: cookie\n  cookie: \"auth_token=aaa; ct0=csrf;\"\n");
    let adapter = XAdapter::new(cfg);
    let err = search(&adapter, "python", 5).unwrap_err();
    assert_eq!(err.kind(), "auth");
    assert!(err.to_string().contains("WEB_BEARER"));
}

#[test]
fn cookie_mode_auth_errors() {
    for status in [401, 403] {
        let client = MockClient::new(move |_, _| Ok(response(status, "denied")));
        let adapter = XAdapter::with_client(cookie_cfg(), Arc::new(client));
        let err = search(&adapter, "python", 2).unwrap_err();
        assert_eq!(err.kind(), "auth");
        assert!(err.to_string().contains(&status.to_string()));
    }
}

#[test]
fn cookie_mode_errors_and_payload() {
    let cfg = cookie_cfg();
    let client = MockClient::new(|_, _| Ok(response(429, "slow")));
    let adapter = XAdapter::with_client(cfg.clone(), Arc::new(client));
    let err = search(&adapter, "python", 2).unwrap_err();
    assert!(err.to_string().contains("rate limit"));

    let client = MockClient::new(|_, _| Ok(response(500, "boom")));
    let adapter = XAdapter::with_client(cfg.clone(), Arc::new(client));
    let err = search(&adapter, "python", 2).unwrap_err();
    assert!(err.to_string().contains("HTTP 500"));

    let client = MockClient::new(|_, _| Ok(response(200, "oops")));
    let adapter = XAdapter::with_client(cfg.clone(), Arc::new(client));
    let err = search(&adapter, "python", 2).unwrap_err();
    assert!(err.to_string().contains("non-JSON"));

    let client = MockClient::new(|_, _| {
        Ok(response_json(
            200,
            &json!({"data": {"search_by_raw_query": {}}}),
        ))
    });
    let adapter = XAdapter::with_client(cfg, Arc::new(client));
    assert!(search(&adapter, "python", 2).unwrap().is_empty());
}

#[test]
fn cookie_mode_network_error_and_fetch() {
    let client = MockClient::new(|_, _| Err("timeout".to_string()));
    let adapter = XAdapter::with_client(cookie_cfg(), Arc::new(client));
    let err = search(&adapter, "python", 2).unwrap_err();
    assert!(err.to_string().contains("request failed"));
    let page = adapter.fetch("https://x.com/ada/status/1", None).unwrap();
    assert!(page.is_none());
    assert!(cookie_has_session("auth_token=a; ct0=b"));
    assert!(!cookie_has_session("ct0=b"));
}

#[test]
fn parse_helpers_handle_incomplete_payloads() {
    assert!(parse_api_search(&json!({})).is_empty());
    assert!(parse_graphql_search(&json!({})).is_empty());
    let timeline = json!({
        "data": {"search_by_raw_query": {"search_timeline": {"timeline": {
            "instructions": [
                {"entries": [{"entryId": "promoted-tweet", "content": {}}, "not-a-dict"]},
                {"moduleItems": [{"entryId": "tweet-1", "content": {}}, "junk"]},
                {"entry": {"content": {}}},
            ]
        }}}}
    });
    assert!(parse_graphql_search(&timeline).is_empty());
    assert!(parse_graphql_search(
        &json!({"data": {"search_by_raw_query": {"search_timeline": {"timeline": {}}}}})
    )
    .is_empty());
}

#[test]
fn parse_graphql_tweet_without_screen_name_and_module_item() {
    let tweet = json!({
        "legacy": {"id_str": "55", "full_text": "module tweet text"},
        "core": {"user_results": {"result": {"legacy": {"name": "NoHandle", "screen_name": ""}}}},
    });
    let timeline = json!({
        "data": {"search_by_raw_query": {"search_timeline": {"timeline": {
            "instructions": [
                {"moduleItems": [
                    {"entryId": "tweet-55", "content": {"itemContent": {"tweet_results": {"result": tweet}}}},
                ]},
            ]
        }}}}
    });
    let results = parse_graphql_search(&timeline);
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].url, "");
    assert!(results[0].author.is_none());
    assert_eq!(results[0].snippet, "module tweet text");
}

#[test]
fn api_results_without_username_have_empty_url() {
    let payload = json!({"data": [{"id": "9", "text": "hi", "author_id": "404"}]});
    let results = parse_api_search(&payload);
    assert_eq!(results[0].url, "");
    assert!(results[0].author.is_none());
}

#[test]
fn json_object_with_entries_and_no_tweet_is_skipped() {
    let timeline = json!({
        "data": {"search_by_raw_query": {"search_timeline": {"timeline": {
            "instructions": [{"entry": {"content": {"x": 1}}}, "junk"],
        }}}}
    });
    assert!(parse_graphql_search(&timeline).is_empty());
    assert!(parse_graphql_search(&json!({"data": Value::Null})).is_empty());
}

#[test]
fn cookie_web_bearer_without_prefix_is_normalized() {
    let cfg = config_from(
        "x:\n  mode: cookie\n  cookie: \"auth_token=aaa; ct0=csrf;\"\n  web_bearer: \"user-supplied\"\n",
    );
    assert_eq!(cfg.x.mode, XMode::Cookie);
    let client = MockClient::new(|_, headers| {
        let auth = headers
            .iter()
            .find(|(key, _)| key == "authorization")
            .map(|(_, value)| value.clone())
            .unwrap_or_default();
        assert_eq!(auth, "Bearer user-supplied");
        Ok(response_json(
            200,
            &json!({"data": {"search_by_raw_query": {}}}),
        ))
    });
    let adapter = XAdapter::with_client(cfg, Arc::new(client));
    assert!(search(&adapter, "python", 2).unwrap().is_empty());
}
