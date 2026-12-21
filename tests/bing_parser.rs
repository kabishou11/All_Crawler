//! Bing HTML parser and adapter tests (offline fixtures only).

mod common;

use std::sync::Arc;

use all_crawler::adapters::bing::{
    bing_search_url, is_bing_no_results, parse_bing_html, unwrap_bing_href, BingAdapter,
    BING_READY_SELECTORS,
};
use all_crawler::adapters::Adapter;
use all_crawler::models::SearchQuery;
use all_crawler::text::looks_like_challenge;
use common::{app_config, config_from, MappingFetcher, StaticFetcher};

const BING_RESULTS: &str = include_str!("fixtures/bing_results.html");
const BING_NO_RESULTS: &str = include_str!("fixtures/bing_no_results.html");
const BING_CK_REDIRECT: &str = include_str!("fixtures/bing_ck_redirect.html");

fn query(text: &str) -> SearchQuery {
    SearchQuery::new(text, 10).unwrap()
}

#[test]
fn parse_bing_fixture() {
    let results = parse_bing_html(BING_RESULTS);
    let urls: Vec<&str> = results.iter().map(|item| item.url.as_str()).collect();
    assert_eq!(
        urls,
        vec!["https://example.com/apache", "https://example.org/notice"]
    );
    assert!(results[0].snippet.contains("permissive"));
}

#[test]
fn bing_adapter_uses_injected_fetcher() {
    let fetcher = StaticFetcher::new(BING_RESULTS);
    let adapter = BingAdapter::new(app_config());
    let results = adapter
        .search(&query("apache"), Some(Arc::new(fetcher.clone())))
        .unwrap();
    assert_eq!(results.len(), 2);
    assert!(!fetcher.urls().is_empty());
    assert!(fetcher.urls()[0].contains("q=apache"));
}

#[test]
fn bing_dry_run_does_not_fetch() {
    let fetcher = StaticFetcher::new("should-not-be-read");
    let adapter = BingAdapter::new(app_config());
    let dry = SearchQuery::new("apache", 5).unwrap().dry_run(true);
    let results = adapter
        .search(&dry, Some(Arc::new(fetcher.clone())))
        .unwrap();
    assert_eq!(results[0].metadata["dry_run"], true);
    assert!(fetcher.urls().is_empty());
}

#[test]
fn bing_no_results_ignores_recommended_and_sponsored() {
    assert!(is_bing_no_results(BING_NO_RESULTS));
    let results = parse_bing_html(BING_NO_RESULTS);
    assert!(results.is_empty());
    let blob: String = results
        .iter()
        .map(|item| item.title.clone())
        .collect::<Vec<_>>()
        .join(" ");
    assert!(!blob.contains("Marine"));
    assert!(!blob.contains("waitress"));
    assert!(!looks_like_challenge(
        "Apache License 2.0 - Search",
        BING_NO_RESULTS
    ));
}

#[test]
fn bing_adapter_empty_on_no_results_page() {
    let fetcher = StaticFetcher::new(BING_NO_RESULTS);
    let adapter = BingAdapter::new(app_config());
    let results = adapter
        .search(
            &query("Apache License 2.0"),
            Some(Arc::new(fetcher.clone())),
        )
        .unwrap();
    assert!(results.is_empty());
    let ready = fetcher.ready_css();
    assert!(!ready.is_empty());
    let first = ready[0].as_ref().unwrap();
    assert!(first
        .iter()
        .map(String::as_str)
        .eq(BING_READY_SELECTORS.iter().copied()));
}

#[test]
fn bing_unwraps_ck_redirect_and_skips_ads() {
    let results = parse_bing_html(BING_CK_REDIRECT);
    let urls: Vec<&str> = results.iter().map(|item| item.url.as_str()).collect();
    assert_eq!(
        urls,
        vec![
            "https://www.apache.org/licenses/LICENSE-2.0",
            "https://example.org/notice"
        ]
    );
    assert!(results
        .iter()
        .all(|item| !item.url.contains("bing.com/ck/a")));
    assert!(results.iter().all(|item| !item.url.contains("ads.example")));
}

#[test]
fn unwrap_bing_href_from_u_param() {
    let href = "https://www.bing.com/ck/a?!&&p=abc\
&u=a1aHR0cHM6Ly93d3cuYXBhY2hlLm9yZy9saWNlbnNlcy9MSUNFTlNFLTIuMA&ntb=1";
    assert_eq!(
        unwrap_bing_href(href),
        "https://www.apache.org/licenses/LICENSE-2.0"
    );
}

#[test]
fn bing_href_decoding_edge_cases() {
    assert_eq!(
        unwrap_bing_href("https://example.com/direct"),
        "https://example.com/direct"
    );
    let bad = "https://www.bing.com/ck/a?u=a1!!!not-base64!!!";
    assert_eq!(unwrap_bing_href(bad), bad);
    let no_u = "https://www.bing.com/ck/a?p=1";
    assert_eq!(unwrap_bing_href(no_u), no_u);
}

#[test]
fn bing_cite_fallback_for_ck_redirect() {
    let html = r#"
    <ol id="b_results">
      <li class="b_algo">
        <h2><a href="https://www.bing.com/ck/a?p=abc">Cited Title</a></h2>
        <cite>https://docs.example.com › guide › intro</cite>
        <p>snippet</p>
      </li>
    </ol>
    "#;
    let results = parse_bing_html(html);
    assert!(!results.is_empty());
    assert_eq!(results[0].url, "https://docs.example.com/guide/intro");
}

#[test]
fn bing_cite_without_protocol_and_relative_skips() {
    let html = r#"
    <ol id="b_results">
      <li class="b_algo">
        <h2><a href="https://www.bing.com/ck/a?p=abc">Bare Cite</a></h2>
        <cite>www.example.com/path</cite>
      </li>
      <li class="b_algo">
        <h2><a href="/relative">Relative</a></h2>
      </li>
      <li class="b_algo"><h2>No link</h2></li>
    </ol>
    "#;
    let results = parse_bing_html(html);
    let urls: Vec<&str> = results.iter().map(|item| item.url.as_str()).collect();
    assert_eq!(urls, vec!["https://www.example.com/path"]);
}

#[test]
fn bing_cite_with_blank_or_relative_is_ignored() {
    let html = r#"
    <ol id="b_results">
      <li class="b_algo">
        <h2><a href="https://www.bing.com/ck/a?p=abc">Broken Cite</a></h2>
        <cite> /no/domain </cite>
      </li>
    </ol>
    "#;
    assert!(parse_bing_html(html).is_empty());
}

#[test]
fn bing_planned_urls_pagination_regions_and_dates() {
    let cfg = config_from("bing:\n  max_pages: 3\n  regions: [\"US\", \"DE\"]\n");
    let adapter = BingAdapter::new(cfg);
    let query = SearchQuery::new("apache license", 15)
        .unwrap()
        .since("20250101")
        .until("20251231");
    let urls = adapter.planned_urls(&query);
    assert_eq!(urls.len(), 4);
    assert!(urls[0].contains("first=1"));
    assert!(urls[1].contains("first=11"));
    assert!(urls[0].contains("cc=US"));
    assert!(urls[2].contains("cc=DE"));
    assert!(urls[0].contains("daterange%3A20250101-20251231"));
    assert!(!urls[2].contains("first=21"));
    let regional = adapter.planned_urls(&SearchQuery::new("q", 5).unwrap().region("FR"));
    assert_eq!(regional.len(), 1);
    assert!(regional[0].contains("cc=FR"));
}

#[test]
fn bing_search_url_without_dates() {
    let url = bing_search_url("https://www.bing.com/search", "cats", "US", 1, None, None);
    assert!(url.contains("q=cats"));
    assert!(url.contains("first=11"));
    assert!(!url.contains("daterange"));
    let partial = bing_search_url(
        "https://www.bing.com/search",
        "cats",
        "US",
        0,
        Some("20250101"),
        None,
    );
    assert!(!partial.contains("daterange"));
}

#[test]
fn bing_pagination_stops_when_limit_reached() {
    let cfg = config_from("bing:\n  max_pages: 3\nrequest_delay_seconds: 0\n");
    let fetcher = StaticFetcher::new(BING_RESULTS);
    let adapter = BingAdapter::new(cfg);
    let results = adapter
        .search(
            &SearchQuery::new("apache", 2).unwrap(),
            Some(Arc::new(fetcher.clone())),
        )
        .unwrap();
    assert_eq!(results.len(), 2);
    assert_eq!(fetcher.urls().len(), 1);
}

#[test]
fn bing_pagination_walks_pages_until_limit() {
    let cfg = config_from("bing:\n  max_pages: 3\nrequest_delay_seconds: 0\n");
    let fetcher = StaticFetcher::new(BING_RESULTS);
    let adapter = BingAdapter::new(cfg);
    let results = adapter
        .search(
            &SearchQuery::new("apache", 25).unwrap(),
            Some(Arc::new(fetcher.clone())),
        )
        .unwrap();
    assert_eq!(results.len(), 2);
    assert_eq!(fetcher.urls().len(), 3);
}

#[test]
fn bing_no_results_marker_stops_pagination() {
    let cfg = config_from("bing:\n  max_pages: 5\nrequest_delay_seconds: 0\n");
    let fetcher = StaticFetcher::new(BING_NO_RESULTS);
    let adapter = BingAdapter::new(cfg);
    let results = adapter
        .search(
            &SearchQuery::new("apache", 50).unwrap(),
            Some(Arc::new(fetcher.clone())),
        )
        .unwrap();
    assert!(results.is_empty());
    assert_eq!(fetcher.urls().len(), 1);
}

#[test]
fn bing_follow_links_attaches_page_title_and_snippet() {
    let cfg = config_from("bing:\n  max_pages: 1\nrequest_delay_seconds: 0\n");
    let adapter = BingAdapter::new(cfg.clone());
    let planned = adapter.planned_urls(&SearchQuery::new("apache", 2).unwrap());
    let pages = vec![
        (planned[0].clone(), BING_RESULTS.to_string()),
        (
            "https://example.com/apache".to_string(),
            "<html><head><title>Apache License Page</title></head><body><p>Full page text here.</p></body></html>"
                .to_string(),
        ),
    ];
    let fetcher = MappingFetcher::new(pages);
    let adapter = BingAdapter::new(cfg);
    let query = SearchQuery::new("apache", 2).unwrap().follow_links(true);
    let results = adapter.search(&query, Some(Arc::new(fetcher))).unwrap();
    assert_eq!(results.len(), 2);
    assert_eq!(results[0].metadata["page_title"], "Apache License Page");
    assert!(results[0].snippet.contains("Full page text here."));
    assert!(!results[1].metadata.contains_key("page_title"));
    assert!(!results[1].snippet.is_empty());
}

#[test]
fn bing_fetch_and_invalid_url() {
    let adapter = BingAdapter::new(app_config());
    let fetcher = Arc::new(StaticFetcher::new(BING_RESULTS));
    let page = adapter
        .fetch("https://example.com/apache", Some(fetcher))
        .unwrap()
        .unwrap();
    assert_eq!(page.title, "example - Bing");
    assert!(page.text.contains("Apache License"));
    let fetcher = Arc::new(StaticFetcher::new(BING_RESULTS));
    let err = adapter
        .fetch("file:///etc/passwd", Some(fetcher))
        .unwrap_err();
    assert_eq!(err.kind(), "adapter");
    assert!(err.to_string().contains("non-http"));
}
