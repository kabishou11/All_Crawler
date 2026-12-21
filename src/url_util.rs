//! Small URL validation helpers shared by the browser client and adapters.

use url::Url;

use crate::error::CrawlError;

/// True only for absolute `http://` / `https://` URLs with a host.
pub fn is_http_url(url: &str) -> bool {
    let candidate = url.trim();
    if candidate.is_empty() {
        return false;
    }
    match Url::parse(candidate) {
        Ok(parsed) => {
            matches!(parsed.scheme(), "http" | "https")
                && parsed
                    .host_str()
                    .map(|host| !host.is_empty())
                    .unwrap_or(false)
        }
        Err(_) => false,
    }
}

/// Return the trimmed URL or an adapter error refusing non-http(s) input.
pub fn ensure_http_url(url: &str) -> Result<String, CrawlError> {
    let candidate = url.trim();
    if !is_http_url(candidate) {
        return Err(CrawlError::adapter(format!(
            "Refusing to fetch non-http(s) URL: {url:?}"
        )));
    }
    Ok(candidate.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_http_urls() {
        assert!(is_http_url("https://example.com/a"));
        assert!(is_http_url("http://example.com"));
        assert!(!is_http_url("file:///etc/passwd"));
        assert!(!is_http_url("javascript:alert(1)"));
        assert!(!is_http_url(""));
        assert_eq!(
            ensure_http_url(" https://example.com ").unwrap(),
            "https://example.com"
        );
        let err = ensure_http_url("ftp://example.com/file").unwrap_err();
        assert!(err.to_string().contains("non-http"));
        assert_eq!(err.kind(), "adapter");
    }
}
