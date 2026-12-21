//! Bing HTML adapter (WebDriver-rendered results, organic results only).

use std::sync::Arc;

use base64::engine::general_purpose::URL_SAFE;
use base64::Engine as _;
use percent_encoding::percent_decode_str;
use scraper::{ElementRef, Html};
use url::Url;

use crate::adapters::base::{execute_paginated, fetch_page, Adapter};
use crate::browser::PageFetcher;
use crate::config::AppConfig;
use crate::error::CrawlError;
use crate::models::{PageContent, SearchQuery, SearchResult};
use crate::text::{element_text, parse_document, select_all, select_first, selector};

/// Selectors that indicate a Bing SERP has finished rendering.
pub const BING_READY_SELECTORS: &[&str] = &["#b_results li.b_algo", "#b_results li.b_no"];

const SKIP_CLASSES: &[&str] = &["b_ad", "b_adLastChild", "b_ans", "b_no"];

/// True when Bing returned its explicit "no results" marker and no organic
/// `.b_algo` item.
pub fn is_bing_no_results(html: &str) -> bool {
    let doc = parse_document(html);
    if select_first(&doc, "#b_results li.b_algo").is_some() {
        return false;
    }
    select_first(&doc, "#b_results li.b_no").is_some()
}

fn decode_bing_u_param(href: &str) -> Option<String> {
    let parsed = Url::parse(href).ok();
    let path_or_href = parsed
        .as_ref()
        .map(|url| url.path())
        .filter(|path| !path.is_empty())
        .unwrap_or(href);
    if !path_or_href.contains("/ck/a") {
        return None;
    }
    let url = parsed?;
    let mut raw = String::new();
    for (key, value) in url.query_pairs() {
        if key == "u" {
            raw = value.into_owned();
            break;
        }
    }
    if raw.is_empty() {
        return None;
    }
    let decoded_raw = percent_decode_str(&raw).decode_utf8_lossy().into_owned();
    let payload = decoded_raw.strip_prefix("a1").unwrap_or(&decoded_raw);
    let remainder = payload.len() % 4;
    let padding = if remainder == 0 { 0 } else { 4 - remainder };
    let mut padded = payload.to_string();
    padded.extend(std::iter::repeat_n('=', padding));
    let bytes = URL_SAFE.decode(padded.as_bytes()).ok()?;
    let decoded = String::from_utf8(bytes).ok()?;
    if decoded.starts_with("http://") || decoded.starts_with("https://") {
        return Some(decoded);
    }
    None
}

fn cite_destination(link: ElementRef<'_>) -> Option<String> {
    let parent_li = link
        .ancestors()
        .filter_map(ElementRef::wrap)
        .find(|element| element.value().name() == "li")?;
    let cite = parent_li.select(&selector("cite")).next()?;
    let raw = element_text(cite);
    let text = raw
        .replace(" › ", "/")
        .replace('›', "/")
        .replace(" > ", "/");
    let first = text.split_whitespace().next().unwrap_or("");
    if first.starts_with("http://") || first.starts_with("https://") {
        return Some(first.to_string());
    }
    let host = first.split('/').next().unwrap_or("");
    if host.contains('.') && !first.starts_with('/') {
        return Some(format!("https://{first}"));
    }
    None
}

/// Decode Bing `/ck/a?...&u=a1<base64url>` redirect URLs back to destination.
pub fn unwrap_bing_href(href: &str) -> String {
    let trimmed = href.trim();
    decode_bing_u_param(trimmed).unwrap_or_else(|| trimmed.to_string())
}

fn unwrap_bing_href_for_link(href: &str, link: ElementRef<'_>) -> String {
    let trimmed = href.trim();
    if let Some(decoded) = decode_bing_u_param(trimmed) {
        return decoded;
    }
    if trimmed.contains("/ck/a") {
        if let Some(cited) = cite_destination(link) {
            return cited;
        }
    }
    trimmed.to_string()
}

fn is_organic_algo(item: ElementRef<'_>) -> bool {
    let classes: Vec<&str> = item.value().classes().collect();
    if !classes.contains(&"b_algo") {
        return false;
    }
    if classes.iter().any(|class| SKIP_CLASSES.contains(class)) {
        return false;
    }
    let blob = element_text(item);
    let heading = item
        .select(&selector("h2, h1, span"))
        .take(6)
        .map(element_text)
        .collect::<Vec<_>>()
        .join(" ");
    let blob_short: String = blob.chars().take(200).collect();
    let combined = format!("{blob_short} {heading}").to_lowercase();
    let trimmed = combined.trim_start();
    !(combined.contains("recommended for you") || trimmed.starts_with("sponsored"))
}

/// Extract organic results from a Bing SERP snapshot (pure, no network).
pub fn parse_bing_html(html: &str) -> Vec<SearchResult> {
    parse_bing_html_for(html, "bing")
}

fn parse_bing_html_for(html: &str, platform: &str) -> Vec<SearchResult> {
    let doc: Html = parse_document(html);
    if is_bing_no_results(html) {
        return Vec::new();
    }
    let mut seen = std::collections::HashSet::new();
    let mut results = Vec::new();
    for item in select_all(&doc, "#b_results li.b_algo") {
        if !is_organic_algo(item) {
            continue;
        }
        let Some(link) = item
            .select(&selector("h2 a[href]"))
            .next()
            .or_else(|| item.select(&selector("a[href]")).next())
        else {
            continue;
        };
        let raw_href = link.attr("href").unwrap_or_default().trim();
        let href = unwrap_bing_href_for_link(raw_href, link);
        let title = element_text(link);
        if !href.starts_with("http") || seen.contains(&href) {
            continue;
        }
        if href.contains("bing.com/ck/a") {
            continue;
        }
        seen.insert(href.clone());
        let caption = item
            .select(&selector("p"))
            .next()
            .or_else(|| item.select(&selector(".b_caption")).next());
        let snippet = caption.map(element_text).unwrap_or_default();
        let title = if title.is_empty() {
            href.clone()
        } else {
            title
        };
        results.push(SearchResult::new(platform, title, href).snippet(snippet));
    }
    results
}

/// Build a Bing search URL for one page.
pub fn bing_search_url(
    base_url: &str,
    query: &str,
    region: &str,
    page: u32,
    since: Option<&str>,
    until: Option<&str>,
) -> String {
    let text = match (
        since.filter(|v| !v.is_empty()),
        until.filter(|v| !v.is_empty()),
    ) {
        (Some(since), Some(until)) => format!("{query} daterange:{since}-{until}"),
        _ => query.to_string(),
    };
    let mut serializer = url::form_urlencoded::Serializer::new(String::new());
    serializer.append_pair("q", &text);
    serializer.append_pair("first", &(page * 10 + 1).to_string());
    serializer.append_pair("cc", region);
    format!("{base_url}?{}", serializer.finish())
}

/// Bing HTML search adapter.
pub struct BingAdapter {
    config: AppConfig,
}

impl BingAdapter {
    pub fn new(config: AppConfig) -> Self {
        Self { config }
    }

    /// Deterministic list of pages to visit for this query.
    pub fn planned_urls(&self, query: &SearchQuery) -> Vec<String> {
        let regions: Vec<String> = match query.region.as_deref() {
            Some(region) if !region.is_empty() => vec![region.to_string()],
            _ => self.config.bing.regions.clone(),
        };
        let pages_wanted = query.limit.div_ceil(10);
        let pages = self.config.bing.max_pages.min(pages_wanted.max(1));
        let mut urls = Vec::new();
        for region in &regions {
            for page in 0..pages {
                urls.push(bing_search_url(
                    &self.config.bing.base_url,
                    &query.text,
                    region,
                    page,
                    query.since.as_deref(),
                    query.until.as_deref(),
                ));
            }
        }
        urls
    }
}

impl Adapter for BingAdapter {
    fn name(&self) -> &str {
        "bing"
    }

    fn search(
        &self,
        query: &SearchQuery,
        fetcher: Option<Arc<dyn PageFetcher>>,
    ) -> Result<Vec<SearchResult>, CrawlError> {
        execute_paginated(
            "bing",
            "[dry-run] Bing search page",
            &self.config,
            query,
            self.planned_urls(query),
            |html| parse_bing_html_for(html, "bing"),
            is_bing_no_results,
            BING_READY_SELECTORS,
            self.config.bing.follow_links,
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
