//! Yahoo HTML parser and adapter tests (offline fixtures only).

mod common;

use std::sync::Arc;

use all_crawler::adapters::yahoo::{parse_yahoo_html, yahoo_search_url, YahooAdapter};
use all_crawler::adapters::Adapter;
use all_crawler::models::SearchQuery;
use common::{app_config, config_from, MappingFetcher, StaticFetcher};

const YAHOO_RESULTS: &str = include_str!("fixtures/yahoo_results.html");
const YAHOO_SITELINKS: &str = include_str!("fixtures/yahoo_sitelinks.html");
const YAHOO_SMEARED: &str = include_str!("fixtures/yahoo_smeared_title.html");

#[test]
fn parse_yahoo_fixture() {
    let results = parse_yahoo_html(YAHOO_RESULTS);
    let urls: Vec<&str> = results.iter().map(|item| item.url.as_str()).collect();
    assert_eq!(
        urls,
        vec![
            "https://example.com/yahoo-one",
            "https://example.com/yahoo-two"
        ]
    );
}

#[test]
fn yahoo_adapter_injected_fetcher() {
    let fetcher = StaticFetcher::new(YAHOO_RESULTS);
    let adapter = YahooAdapter::new(app_config());
    let results = adapter
        .search(
            &SearchQuery::new("cats", 10).unwrap(),
            Some(Arc::new(fetcher.clone())),
        )
        .unwrap();
    assert_eq!(results.len(), 2);
    assert!(fetcher.urls()[0].contains("p=cats"));
}

#[test]
fn yahoo_skips_sitelinks_and_keeps_main_urls() {
    let results = parse_yahoo_html(YAHOO_SITELINKS);
    let urls: Vec<&str> = results.iter().map(|item| item.url.as_str()).collect();
    assert_eq!(
        urls,
        vec![
            "https://www.apache.org/licenses/LICENSE-2.0",
            "https://opensource.org/license/apache-2-0"
        ]
    );
    let blob = urls.join(" ");
    assert!(!blob.contains("httpd.apache.org"));
    assert!(!blob.contains("apply-license"));
    assert!(!blob.contains("portals.apache.org"));
    assert_eq!(
        results[0].title,
        "Apache License, Version 2.0 | Apache Software Foundation"
    );
    let titles: Vec<&str> = results.iter().map(|item| item.title.as_str()).collect();
    assert!(!titles.contains(&"0"));
    assert!(!titles.contains(&"License"));
}

#[test]
fn yahoo_titles_drop_site_and_breadcrumb() {
    let results = parse_yahoo_html(YAHOO_SMEARED);
    let urls: Vec<&str> = results.iter().map(|item| item.url.as_str()).collect();
    assert_eq!(
        urls,
        vec![
            "https://www.apache.org/licenses/LICENSE-2.0",
            "https://en.wikipedia.org/wiki/Apache_License"
        ]
    );
    assert_eq!(results[0].title, "Apache License 2.0");
    assert_eq!(results[1].title, "Apache License");
    assert!(!results[0].title.contains("https://"));
    assert!(!results[0].title.contains('›'));
    assert!(!results[0].title.contains("The Apache Software Foundation"));
}

#[test]
fn yahoo_planned_urls_language_region_pagination() {
    let cfg = config_from(
        "yahoo:\n  max_pages: 3\n  language: en\n  region: US\nrequest_delay_seconds: 0\n",
    );
    let adapter = YahooAdapter::new(cfg);
    let query = SearchQuery::new("cats", 15)
        .unwrap()
        .language("zh")
        .region("CN");
    let urls = adapter.planned_urls(&query);
    assert_eq!(urls.len(), 2);
    assert!(urls[0].contains("vl=lang_zh"));
    assert!(urls[0].contains("b=1"));
    assert!(urls[1].contains("b=11"));
    assert!(urls[0].contains("p=cats"));
    let no_region = yahoo_search_url("https://search.yahoo.com/search", "cats", 0, "en", "");
    assert!(!no_region.contains("ei="));
    assert!(!no_region.contains("fr2="));
}

#[test]
fn yahoo_search_and_follow_links() {
    let cfg = config_from("yahoo:\n  max_pages: 1\nrequest_delay_seconds: 0\n");
    let adapter = YahooAdapter::new(cfg.clone());
    let planned = adapter.planned_urls(&SearchQuery::new("cats", 2).unwrap());
    let pages = vec![
        (planned[0].clone(), YAHOO_RESULTS.to_string()),
        (
            "https://example.com/yahoo-one".to_string(),
            "<html><head><title>One</title></head><body><p>One body</p></body></html>".to_string(),
        ),
    ];
    let fetcher = MappingFetcher::new(pages);
    let adapter = YahooAdapter::new(cfg);
    let query = SearchQuery::new("cats", 2).unwrap().follow_links(true);
    let results = adapter.search(&query, Some(Arc::new(fetcher))).unwrap();
    assert_eq!(results.len(), 2);
    assert_eq!(results[0].metadata["page_title"], "One");
    assert!(results[0].snippet.contains("One body"));
    assert!(!results[1].metadata.contains_key("page_title"));
}

#[test]
fn yahoo_skips_yahoo_search_links_and_empty_html() {
    assert!(parse_yahoo_html("").is_empty());
    let html = r#"
    <div id="web"><ol>
      <li><h3><a href="https://search.yahoo.com/search?p=next">Next</a></h3></li>
      <li><h3><a href="https://example.com/ok">Okay</a></h3><span>Snippet</span></li>
    </ol></div>
    "#;
    let results = parse_yahoo_html(html);
    let urls: Vec<&str> = results.iter().map(|item| item.url.as_str()).collect();
    assert_eq!(urls, vec!["https://example.com/ok"]);
    assert_eq!(results[0].snippet, "Snippet");
}

#[test]
fn yahoo_fetch() {
    let adapter = YahooAdapter::new(app_config());
    let fetcher = Arc::new(StaticFetcher::new(YAHOO_RESULTS));
    let page = adapter
        .fetch("https://example.com/page", Some(fetcher))
        .unwrap()
        .unwrap();
    assert_eq!(page.title, "example - Yahoo Search");
    assert!(page.text.contains("Yahoo result one"));
}
