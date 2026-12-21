//! Live site checks. These do not run unless `ALL_CRAWLER_LIVE=1` is set AND
//! `--ignored` is passed, so offline runs and CI never fake live results.
//!
//! ```sh
//! ALL_CRAWLER_LIVE=1 cargo test --test live -- --ignored
//! ```

use all_crawler::models::SearchQuery;
use all_crawler::toolkit::Toolkit;

fn enabled() -> bool {
    std::env::var("ALL_CRAWLER_LIVE").ok().as_deref() == Some("1")
}

#[test]
#[ignore = "live site fetch; set ALL_CRAWLER_LIVE=1 and pass --ignored"]
fn bing_live_search() {
    if !enabled() {
        return;
    }
    let toolkit = Toolkit::from_path(None).unwrap();
    let results = toolkit
        .search(
            "bing",
            &SearchQuery::new("Open Source Initiative", 3).unwrap(),
        )
        .unwrap();
    assert!(!results.is_empty());
    assert!(results[0].url.starts_with("http"));
}

#[test]
#[ignore = "live site fetch; set ALL_CRAWLER_LIVE=1 and pass --ignored"]
fn x_live_search() {
    if !enabled() {
        return;
    }
    let toolkit = Toolkit::from_path(None).unwrap();
    let results = toolkit
        .search("x", &SearchQuery::new("python", 3).unwrap())
        .unwrap();
    assert!(!results.is_empty());
}
