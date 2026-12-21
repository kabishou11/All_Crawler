//! Yahoo HTML adapter (WebDriver-rendered results, sitelinks filtered out).

use std::sync::Arc;

use scraper::ElementRef;

use crate::adapters::base::{execute_paginated, fetch_page, Adapter};
use crate::browser::PageFetcher;
use crate::config::AppConfig;
use crate::error::CrawlError;
use crate::models::{PageContent, SearchQuery, SearchResult};
use crate::text::{element_text, parse_document, select_all, selector, title_from_link};

/// Selector groups tried in order; the first group that yields results wins.
pub const YAHOO_RESULT_SELECTORS: &[&str] = &[
    "a[data-matarget=\"algo\"]",
    "li div.compTitle a",
    "div#web li h3 a",
    "ol.searchCenterMiddle li h3 a",
    "div#results h3 a",
];

/// True when the anchor lives inside a Yahoo sitelink block.
pub fn is_yahoo_sitelink(link: ElementRef<'_>) -> bool {
    let target = link
        .attr("data-matarget")
        .unwrap_or_default()
        .trim()
        .to_lowercase();
    if target.starts_with("algo-ql") || target.contains("sitelink") {
        return true;
    }
    let classes = link
        .value()
        .classes()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    if classes.contains("sitelink") {
        return true;
    }
    for parent in link.ancestors().filter_map(ElementRef::wrap) {
        let parent_classes = parent
            .value()
            .classes()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase();
        if parent_classes.contains("sitelink") {
            return true;
        }
        let parent_id = parent.attr("id").unwrap_or_default().to_lowercase();
        if parent_id.contains("sitelink") {
            return true;
        }
    }
    false
}

/// Extract main results from a Yahoo SERP snapshot (pure, no network).
pub fn parse_yahoo_html(html: &str) -> Vec<SearchResult> {
    parse_yahoo_html_for(html, "yahoo")
}

fn parse_yahoo_html_for(html: &str, platform: &str) -> Vec<SearchResult> {
    let doc = parse_document(html);
    let mut seen = std::collections::HashSet::new();
    let mut results = Vec::new();
    for css in YAHOO_RESULT_SELECTORS {
        for link in select_all(&doc, css) {
            if is_yahoo_sitelink(link) {
                continue;
            }
            let href = link.attr("href").unwrap_or_default().trim().to_string();
            let title = title_from_link(link);
            if !href.starts_with("http") || seen.contains(&href) {
                continue;
            }
            if href.contains("yahoo.com") && href.contains("/search") {
                continue;
            }
            seen.insert(href.clone());
            let mut snippet = String::new();
            if let Some(parent) = link
                .ancestors()
                .filter_map(ElementRef::wrap)
                .find(|element| element.value().name() == "li")
            {
                let text_node = parent
                    .select(&selector("span"))
                    .next()
                    .or_else(|| parent.select(&selector("p")).next());
                if let Some(node) = text_node {
                    snippet = element_text(node);
                }
            }
            let title = if title.is_empty() {
                href.clone()
            } else {
                title
            };
            results.push(SearchResult::new(platform, title, href).snippet(snippet));
        }
        if !results.is_empty() {
            break;
        }
    }
    results
}

/// Build a Yahoo search URL for one page.
pub fn yahoo_search_url(
    base_url: &str,
    query: &str,
    page: u32,
    language: &str,
    region: &str,
) -> String {
    let mut serializer = url::form_urlencoded::Serializer::new(String::new());
    serializer.append_pair("p", query);
    serializer.append_pair("b", &(page * 10 + 1).to_string());
    serializer.append_pair("vl", &format!("lang_{language}"));
    if !region.is_empty() {
        serializer.append_pair("ei", "UTF-8");
        serializer.append_pair("fr2", "sa");
    }
    format!("{base_url}?{}", serializer.finish())
}

/// Yahoo HTML search adapter.
pub struct YahooAdapter {
    config: AppConfig,
}

impl YahooAdapter {
    pub fn new(config: AppConfig) -> Self {
        Self { config }
    }

    /// Deterministic list of pages to visit for this query.
    pub fn planned_urls(&self, query: &SearchQuery) -> Vec<String> {
        let pages_wanted = query.limit.div_ceil(10);
        let pages = self.config.yahoo.max_pages.min(pages_wanted.max(1));
        let language = query
            .language
            .as_deref()
            .filter(|value| !value.is_empty())
            .unwrap_or(&self.config.yahoo.language);
        let region = query
            .region
            .as_deref()
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| self.config.yahoo.region.clone());
        (0..pages)
            .map(|page| {
                yahoo_search_url(
                    &self.config.yahoo.base_url,
                    &query.text,
                    page,
                    language,
                    &region,
                )
            })
            .collect()
    }
}

impl Adapter for YahooAdapter {
    fn name(&self) -> &str {
        "yahoo"
    }

    fn search(
        &self,
        query: &SearchQuery,
        fetcher: Option<Arc<dyn PageFetcher>>,
    ) -> Result<Vec<SearchResult>, CrawlError> {
        execute_paginated(
            "yahoo",
            "[dry-run] Yahoo search page",
            &self.config,
            query,
            self.planned_urls(query),
            |html| parse_yahoo_html_for(html, "yahoo"),
            |_| false,
            &[],
            self.config.yahoo.follow_links,
            fetcher,
        )
    }

    fn fetch(
        &self,
        url: &str,
        fetcher: Option<Arc<dyn PageFetcher>>,
    ) -> Result<Option<PageContent>, CrawlError> {
        let page_fetcher = crate::browser::open_fetcher(&self.config, fetcher)?;
        Ok(Some(fetch_page(page_fetcher.as_ref(), url)?))
    }
}
