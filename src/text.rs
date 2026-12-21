//! HTML cleaning, title heuristics, and challenge detection.
//!
//! All functions here are pure: they take HTML (or a parsed element) and never
//! touch the network or a browser.

use std::sync::LazyLock;

use ego_tree::NodeRef;
use regex::Regex;
use scraper::{ElementRef, Html, Node, Selector};

static WHITESPACE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").unwrap());
static URL_WITH_CRUMBS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)https?://[^\s›>]+(?:\s*[›>]\s*[^\s›>]+)*").unwrap());
static URL_WITH_CRUMBS_FULL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^https?://[^\s›>]+(?:\s*[›>]\s*[^\s›>]+)*$").unwrap());
static DOMAIN_CRUMBS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:www\.)?[a-z0-9.-]+\.[a-z]{2,}(?:\s*[›>]\s*[^\s›>]+)+").unwrap()
});
static DOMAIN_CRUMBS_FULL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:www\.)?[a-z0-9.-]+\.[a-z]{2,}(?:\s*[›>]\s*[^\s›>]+)+$").unwrap()
});
static SITE_NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(foundation|incorporated|inc\.?|ltd\.?|corp\.?|software foundation)\b")
        .unwrap()
});
static TITLE_FRAGMENT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[\s,.;:|–·•/-]+$").unwrap());

const CHALLENGE_MARKERS: &[&str] = &[
    "verification",
    "captcha",
    "unusual traffic",
    "access denied",
    "pardon our interruption",
];
const NO_RESULTS_HINTS: &[&str] = &[
    "there are no results",
    "no results for",
    "did not match any documents",
];

pub(crate) fn collapse_ws(input: &str) -> String {
    WHITESPACE.replace_all(input, " ").trim().to_string()
}

/// Compile a static CSS selector. Panics only on a programmer error in a
/// selector literal shipped with the toolkit.
pub(crate) fn selector(css: &str) -> Selector {
    Selector::parse(css).unwrap_or_else(|err| panic!("invalid static selector {css:?}: {err:?}"))
}

/// Parse an HTML document.
pub(crate) fn parse_document(html: &str) -> Html {
    Html::parse_document(html)
}

/// First element matching `css`.
pub(crate) fn select_first<'a>(doc: &'a Html, css: &str) -> Option<ElementRef<'a>> {
    doc.select(&selector(css)).next()
}

/// All elements matching `css`, in document order.
pub(crate) fn select_all<'a>(doc: &'a Html, css: &str) -> Vec<ElementRef<'a>> {
    doc.select(&selector(css)).collect()
}

/// Join the trimmed text nodes under an element with single spaces
/// (equivalent to BeautifulSoup's `get_text(" ", strip=True)`).
pub(crate) fn element_text(element: ElementRef<'_>) -> String {
    element
        .text()
        .map(str::trim)
        .filter(|piece| !piece.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Collapse whitespace in an element's joined text.
pub(crate) fn element_text_collapsed(element: ElementRef<'_>) -> String {
    collapse_ws(&element_text(element))
}

fn collect_text(node: NodeRef<'_, Node>, skip_tags: &[&str], out: &mut Vec<String>) {
    for child in node.children() {
        match child.value() {
            Node::Text(text) => {
                let piece = text.trim();
                if !piece.is_empty() {
                    out.push(piece.to_string());
                }
            }
            Node::Element(element) => {
                if skip_tags.contains(&element.name()) {
                    continue;
                }
                collect_text(child, skip_tags, out);
            }
            _ => {}
        }
    }
}

fn extract_text(html: &str, limit: usize, skip_tags: &[&str]) -> String {
    if html.is_empty() {
        return String::new();
    }
    let doc = parse_document(html);
    let mut pieces = Vec::new();
    collect_text(doc.tree.root(), skip_tags, &mut pieces);
    let text = collapse_ws(&pieces.join(" "));
    text.chars().take(limit).collect()
}

/// Normalized text of the first `<title>` element, truncated to `limit` chars.
pub fn page_title(html: &str, limit: usize) -> String {
    if html.is_empty() {
        return String::new();
    }
    let doc = parse_document(html);
    let Some(title) = select_first(&doc, "title") else {
        return String::new();
    };
    collapse_ws(&element_text(title))
        .chars()
        .take(limit)
        .collect()
}

/// Visible body text with scripts, styles, navigation, and boilerplate removed.
pub fn html_to_text(html: &str, limit: usize) -> String {
    const SKIP: &[&str] = &[
        "script", "style", "nav", "footer", "header", "iframe", "noscript", "svg", "head",
    ];
    extract_text(html, limit, SKIP)
}

fn visible_text(html: &str, limit: usize) -> String {
    const SKIP: &[&str] = &["script", "style", "noscript", "svg"];
    extract_text(html, limit, SKIP)
}

/// True when `text` looks like a bare URL or a breadcrumb trail.
pub fn is_breadcrumb_text(text: &str) -> bool {
    let value = text.trim();
    if value.is_empty() {
        return false;
    }
    if value.contains('›') || value.starts_with("http://") || value.starts_with("https://") {
        return true;
    }
    DOMAIN_CRUMBS_FULL.is_match(value) || URL_WITH_CRUMBS_FULL.is_match(value)
}

fn looks_like_site_name(chunk: &str) -> bool {
    let value = chunk.trim();
    if value.is_empty() {
        return false;
    }
    if is_breadcrumb_text(value) {
        return true;
    }
    SITE_NAME.is_match(value)
}

/// Drop site names and URL breadcrumbs that are glued onto a result title.
pub fn narrow_title_text(text: &str) -> String {
    let raw = text.trim();
    if raw.is_empty() {
        return String::new();
    }
    let split = URL_WITH_CRUMBS.replace_all(raw, "\n").into_owned();
    let split = DOMAIN_CRUMBS.replace_all(&split, "\n").into_owned();
    let parts: Vec<&str> = split
        .split('\n')
        .map(str::trim)
        .filter(|part| !part.is_empty() && !is_breadcrumb_text(part))
        .collect();
    if parts.is_empty() {
        return collapse_ws(raw);
    }
    if parts.len() >= 2 {
        let last = parts[parts.len() - 1];
        if looks_like_site_name(parts[0]) && last.split_whitespace().count() >= 2 {
            return collapse_ws(last);
        }
    }
    collapse_ws(&parts.join(" "))
}

fn is_title_fragment(chunk: &str) -> bool {
    let value = chunk.trim();
    if value.is_empty() || value.chars().count() <= 2 {
        return true;
    }
    TITLE_FRAGMENT.is_match(value)
}

fn collect_anchor_chunks(node: NodeRef<'_, Node>, out: &mut Vec<String>) {
    for child in node.children() {
        match child.value() {
            Node::Text(text) => {
                let piece = collapse_ws(text);
                if !piece.is_empty() && !is_breadcrumb_text(&piece) {
                    out.push(piece);
                }
            }
            Node::Element(_) => {
                if let Some(element) = ElementRef::wrap(child) {
                    if is_breadcrumb_text(&element_text(element)) {
                        continue;
                    }
                }
                collect_anchor_chunks(child, out);
            }
            _ => {}
        }
    }
}

/// Best-effort title for a main search-result link.
///
/// Yahoo sometimes glues sitelinks or URL breadcrumbs into the same anchor.
/// This keeps the main title and discards breadcrumb children.
pub fn title_from_link(link: ElementRef<'_>) -> String {
    let fragment = Html::parse_fragment(&link.html());
    if let Some(root) = fragment.select(&selector("a")).next() {
        let mut chunks = Vec::new();
        collect_anchor_chunks(*root, &mut chunks);
        if !chunks.is_empty() {
            let joined = collapse_ws(&chunks.join(" "));
            let last = chunks[chunks.len() - 1].clone();
            if chunks.len() >= 2
                && !chunks.iter().any(|piece| is_title_fragment(piece))
                && looks_like_site_name(&chunks[0])
                && last.split_whitespace().count() >= 2
            {
                return collapse_ws(&last);
            }
            return narrow_title_text(&joined);
        }
    }
    narrow_title_text(&element_text_collapsed(link))
}

/// True only for an obvious human-check page, never for an ordinary empty SERP.
pub fn looks_like_challenge(title: &str, html: &str) -> bool {
    if !html.is_empty() {
        let doc = parse_document(html);
        if select_first(&doc, "#b_results li.b_no").is_some() {
            return false;
        }
        if select_first(&doc, "#b_results li.b_algo").is_some() {
            return false;
        }
    }
    let visible = format!("{} {}", title, visible_text(html, 4000)).to_lowercase();
    if NO_RESULTS_HINTS.iter().any(|hint| visible.contains(hint)) {
        return false;
    }
    CHALLENGE_MARKERS
        .iter()
        .any(|marker| visible.contains(marker))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_title_extraction() {
        assert_eq!(
            page_title(
                "<html><head><title>  Hello\n  World </title></head></html>",
                300
            ),
            "Hello World"
        );
        assert_eq!(
            page_title("<html><head></head><body>no title</body></html>", 300),
            ""
        );
        assert_eq!(page_title("", 300), "");
        assert_eq!(
            page_title(&format!("<title>{}</title>", "x".repeat(500)), 10),
            "x".repeat(10)
        );
    }

    #[test]
    fn html_to_text_cleans_noise_and_respects_limit() {
        let html = "<html><head><title>T</title><style>.a{color:red}</style></head><body><header>top</header><nav>menu</nav><iframe>frame</iframe><p> Hello   world </p><footer>foot</footer><script>x()</script></body></html>";
        assert_eq!(html_to_text(html, 8000), "Hello world");
        assert_eq!(html_to_text(html, 5), "Hello");
        assert_eq!(html_to_text("", 8000), "");
    }

    #[test]
    fn breadcrumb_and_title_helpers() {
        assert!(is_breadcrumb_text("https://example.com/x"));
        assert!(is_breadcrumb_text("example.com › docs › page"));
        assert!(!is_breadcrumb_text("Plain Title"));
        assert!(!is_breadcrumb_text(""));
        assert_eq!(narrow_title_text(""), "");
        assert_eq!(narrow_title_text("  Plain   Title "), "Plain Title");
        assert_eq!(
            narrow_title_text("https://example.com › only › crumbs"),
            "https://example.com › only › crumbs"
        );
        assert_eq!(
            narrow_title_text("The Apache Software Foundation https://www.apache.org › licenses › LICENSE-2 Apache Licens"),
            "Apache Licens"
        );
    }

    fn doc(html: &str) -> Html {
        Html::parse_fragment(html)
    }

    fn first_a(html: &str) -> Html {
        doc(html)
    }

    #[test]
    fn title_from_link_keeps_version_and_project_license() {
        let html = r#"<a href="https://httpd.apache.org/docs/current/license.html">The Apache License <span>, Version 2</span> <span>.</span> <span>0</span></a>"#;
        let parsed = first_a(html);
        let title = title_from_link(parsed.select(&selector("a")).next().unwrap());
        assert_ne!(title, "0");
        assert!(title.contains("License"));
        assert!(title.contains('2'));

        let parsed = doc(
            r#"<a href="https://portals.apache.org/applications/license.html"><span>Project</span> License</a>"#,
        );
        assert_eq!(
            title_from_link(parsed.select(&selector("a")).next().unwrap()),
            "Project License"
        );

        let parsed = doc(r#"<a href="https://example.com">  Simple   Title  </a>"#);
        assert_eq!(
            title_from_link(parsed.select(&selector("a")).next().unwrap()),
            "Simple Title"
        );
    }

    #[test]
    fn title_from_link_uses_last_non_breadcrumb_chunk() {
        let html = r#"<a href="https://example.com/x">The Apache Software Foundation<span>https://www.apache.org › licenses › LICENSE-2</span>Apache License 2.0</a>"#;
        let parsed = doc(html);
        assert_eq!(
            title_from_link(parsed.select(&selector("a")).next().unwrap()),
            "Apache License 2.0"
        );
    }

    #[test]
    fn challenge_detection_variants() {
        assert!(!looks_like_challenge("Anything", ""));
        assert!(looks_like_challenge(
            "Just a moment",
            "<body>Please complete the captcha to continue</body>"
        ));
        assert!(!looks_like_challenge(
            "Search",
            "<body><ol id='b_results'><li class='b_algo'><h2>Apache</h2></li></ol>captcha</body>"
        ));
        assert!(!looks_like_challenge(
            "Search",
            "<body>There are no results for x. access denied? no</body>"
        ));
        assert!(looks_like_challenge(
            "Search",
            "<body>unusual traffic</body>"
        ));
        assert!(looks_like_challenge(
            "",
            "<body>pardon our interruption</body>"
        ));
        let html = r#"<html><head><title>Query - Search</title><script>window.captcha = true;</script></head><body><ol id="b_results"><li class="b_no">There are no results for Query</li></ol></body></html>"#;
        assert!(!looks_like_challenge("Query - Search", html));
    }
}
