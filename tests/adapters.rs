//! Shared adapter helpers, pagination, toolkit fetch, and batch search.

mod common;

use std::sync::Arc;

use all_crawler::adapters::base::{dedupe_and_limit, fetch_page};
use all_crawler::adapters::bing::BingAdapter;
use all_crawler::adapters::yahoo::YahooAdapter;
use all_crawler::adapters::Adapter;
use all_crawler::models::{SearchQuery, SearchResult};
use all_crawler::toolkit::Toolkit;
use common::{app_config, config_from, MappingFetcher, StaticFetcher};

const BING_RESULTS: &str = include_str!("fixtures/bing_results.html");
const YAHOO_RESULTS: &str = include_str!("fixtures/yahoo_results.html");

#[test]
fn dedupe_and_limit_filters_and_truncates() {
    let items = vec![
        SearchResult::new("bing", "a", "https://a"),
        SearchResult::new("bing", "a2", "https://a"),
        SearchResult::new("bing", "", ""),
        SearchResult::new("bing", "b", "https://b"),
        SearchResult::new("bing", "c", "https://c"),
    ];
    let unique = dedupe_and_limit(items, 2);
    let urls: Vec<&str> = unique.iter().map(|item| item.url.as_str()).collect();
    assert_eq!(urls, vec!["https://a", "https://b"]);
    assert!(dedupe_and_limit(Vec::new(), 5).is_empty());
}

#[test]
fn fetch_page_extracts_title_and_text() {
    let html = "<html><head><title>  Apache   License </title><style>.x{}</style></head>\
<body><nav>skip</nav><p>Hello world</p><script>bad()</script></body></html>";
    let page = fetch_page(&StaticFetcher::new(html), "https://example.com/apache").unwrap();
    assert_eq!(page.url, "https://example.com/apache");
    assert_eq!(page.title, "Apache License");
    assert!(page.text.contains("Hello world"));
    assert!(!page.text.contains("bad()"));
}

#[test]
fn toolkit_fetch_with_injected_fetcher() {
    let toolkit =
        Toolkit::new(app_config()).with_fetcher(Arc::new(StaticFetcher::new(BING_RESULTS)));
    let page = toolkit.fetch("bing", "https://example.com/apache").unwrap();
    assert_eq!(page.title, "example - Bing");
    let err = toolkit.fetch("x", "https://example.com").unwrap_err();
    assert!(err.to_string().contains("does not implement fetch"));
}

#[test]
fn toolkit_search_with_injected_fetcher() {
    let toolkit =
        Toolkit::new(app_config()).with_fetcher(Arc::new(StaticFetcher::new(BING_RESULTS)));
    let results = toolkit
        .search("bing", &SearchQuery::new("apache", 5).unwrap())
        .unwrap();
    assert_eq!(results.len(), 2);
    let results = toolkit
        .search("bing", &SearchQuery::new("cats", 5).unwrap())
        .unwrap();
    assert_eq!(results.len(), 2);
}

#[test]
fn registry_resolves_aliases() {
    let toolkit = Toolkit::new(app_config());
    assert!(toolkit.registry.resolve("twitter").unwrap() == "x");
    assert!(toolkit.registry.resolve("xiaohongshu").unwrap() == "xhs");
    assert_eq!(toolkit.registry.get("bing").unwrap().name(), "bing");
    assert_eq!(
        toolkit.registry.names(),
        vec![
            "bing".to_string(),
            "x".to_string(),
            "xhs".to_string(),
            "yahoo".to_string()
        ]
    );
    assert!(toolkit.registry.get("google").is_err());
    let rows = toolkit.adapters();
    assert_eq!(rows.len(), 4);
}

#[test]
fn batch_search_shares_one_fetcher_and_tags_queries() {
    let cfg = config_from("bing:\n  max_pages: 1\nrequest_delay_seconds: 0\n");
    let fetcher = MappingFetcher::with_fallback(Vec::new(), Some(BING_RESULTS));
    let toolkit = Toolkit::new(cfg).with_fetcher(Arc::new(fetcher.clone()));
    let options = all_crawler::toolkit::BatchOptions {
        limit: 5,
        ..Default::default()
    };
    let results = toolkit
        .batch_search("bing", &["cats".to_string(), "dogs".to_string()], &options)
        .unwrap();
    assert_eq!(results.len(), 4);
    assert_eq!(results[0].metadata["query"], "cats");
    assert_eq!(results[2].metadata["query"], "dogs");
    // One shared fetcher: every SERP request went through the same object.
    assert_eq!(fetcher.urls().len(), 2);
}

#[test]
fn batch_search_limit_total_caps_combined_results() {
    let cfg = config_from("bing:\n  max_pages: 1\nrequest_delay_seconds: 0\n");
    let fetcher = MappingFetcher::with_fallback(Vec::new(), Some(BING_RESULTS));
    let toolkit = Toolkit::new(cfg).with_fetcher(Arc::new(fetcher));
    let options = all_crawler::toolkit::BatchOptions {
        limit: 5,
        limit_total: Some(3),
        ..Default::default()
    };
    let results = toolkit
        .batch_search("bing", &["cats".to_string(), "dogs".to_string()], &options)
        .unwrap();
    assert_eq!(results.len(), 3);
    assert_eq!(results[0].metadata["query"], "cats");
    assert_eq!(results[2].metadata["query"], "dogs");
}

#[test]
fn batch_search_validates_queries_up_front() {
    let toolkit = Toolkit::new(app_config());
    let err = toolkit
        .batch_search("bing", &[], &Default::default())
        .unwrap_err();
    assert_eq!(err.kind(), "query");
    let err = toolkit
        .batch_search("bing", &["   ".to_string()], &Default::default())
        .unwrap_err();
    assert!(err.to_string().contains("query text is required"));
    let err = toolkit
        .batch_search(
            "bing",
            &["q".to_string()],
            &all_crawler::toolkit::BatchOptions {
                limit_total: Some(0),
                ..Default::default()
            },
        )
        .unwrap_err();
    assert!(err.to_string().contains("limit_total must be >= 1"));
    let err = toolkit
        .batch_search("google", &["q".to_string()], &Default::default())
        .unwrap_err();
    assert_eq!(err.kind(), "adapter");
}

#[test]
fn batch_search_dry_run_reports_all_planned_urls() {
    let toolkit = Toolkit::new(app_config());
    let options = all_crawler::toolkit::BatchOptions {
        dry_run: true,
        ..Default::default()
    };
    let results = toolkit
        .batch_search("yahoo", &["cats".to_string(), "dogs".to_string()], &options)
        .unwrap();
    assert_eq!(results.len(), 2);
    assert_eq!(results[0].metadata["query"], "cats");
    assert_eq!(results[1].metadata["query"], "dogs");
    assert_eq!(results[0].metadata["dry_run"], true);
}

#[test]
fn bing_and_yahoo_adapters_fetch_via_injected_fetcher() {
    let bing = BingAdapter::new(app_config());
    let page = bing
        .fetch(
            "https://example.com/a",
            Some(Arc::new(StaticFetcher::new(BING_RESULTS))),
        )
        .unwrap()
        .unwrap();
    assert_eq!(page.title, "example - Bing");
    let yahoo = YahooAdapter::new(app_config());
    let page = yahoo
        .fetch(
            "https://example.com/y",
            Some(Arc::new(StaticFetcher::new(YAHOO_RESULTS))),
        )
        .unwrap()
        .unwrap();
    assert_eq!(page.title, "example - Yahoo Search");
}
