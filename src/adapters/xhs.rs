//! Optional Xiaohongshu adapter.
//!
//! This module does not scrape Xiaohongshu, crack signatures, or ship
//! Spider_XHS source. It only runs a user-supplied executable that speaks a
//! small JSON-lines protocol over stdin/stdout.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;

use serde_json::{json, Map, Value};

use crate::adapters::base::Adapter;
use crate::browser::PageFetcher;
use crate::config::{expand_tilde, AppConfig};
use crate::error::CrawlError;
use crate::models::{PageContent, SearchQuery, SearchResult};
use crate::url_util::ensure_http_url;

/// Setup help shown whenever the plugin slot is not configured.
pub const PLUGIN_HELP: &str =
    "Xiaohongshu is an optional plugin. All_Crawler does not ship Spider_XHS \
source, signature scripts, or login bypass. To enable it: (1) keep a local \
executable or wrapper you are allowed to run, (2) make it speak the JSON-lines \
plugin protocol on stdin/stdout, (3) set xhs.plugin_command (arg list) via \
config or ALL_CRAWLER_XHS_PLUGIN_COMMAND. Cookies must come from your own \
account via ALL_CRAWLER_XHS_COOKIE and are passed to the plugin in the \
ALL_CRAWLER_XHS_COOKIE environment variable. See docs/xhs-plugin.md.";

/// True when `path` contains any marker file of a Spider_XHS checkout.
pub fn looks_like_spider_xhs(path: &Path) -> bool {
    [
        path.join("static").join("xhs_xray.js"),
        path.join("apis").join("xhs_pc_apis.py"),
        path.join("xhs_utils").join("xhs_util.py"),
    ]
    .iter()
    .any(|marker| marker.is_file())
}

/// A configured external plugin command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XhsPlugin {
    pub command: Vec<String>,
    pub plugin_path: Option<String>,
    pub cookie: String,
}

/// Resolve the optional plugin from config, enforcing the Spider_XHS refusal.
pub fn resolve_plugin(config: &AppConfig) -> Result<Option<XhsPlugin>, CrawlError> {
    let settings = &config.xhs;
    if !settings.enabled && settings.plugin_command.is_empty() && settings.plugin_path.is_none() {
        return Ok(None);
    }
    let plugin_path = settings.plugin_path.as_deref().map(|raw| {
        let expanded = expand_tilde(raw);
        if expanded.exists() && looks_like_spider_xhs(&expanded) {
            Err(CrawlError::plugin(format!(
                "The path looks like a Spider_XHS checkout. All_Crawler will not run \
                 that tree (it is unlicensed here and includes signature scripts). \
                 Write your own executable wrapper and set xhs.plugin_command to it. \
                 {PLUGIN_HELP}"
            )))
        } else {
            Ok(expanded.to_string_lossy().into_owned())
        }
    });
    let plugin_path = match plugin_path {
        Some(Ok(path)) => Some(path),
        Some(Err(err)) => return Err(err),
        None => None,
    };
    if settings.plugin_command.is_empty() {
        if settings.enabled {
            return Err(CrawlError::plugin(PLUGIN_HELP));
        }
        return Ok(None);
    }
    Ok(Some(XhsPlugin {
        command: settings.plugin_command.clone(),
        plugin_path,
        cookie: settings.cookie.clone(),
    }))
}

fn tail(text: &str, limit: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    let start = chars.len().saturating_sub(limit);
    chars[start..].iter().collect::<String>().trim().to_string()
}

impl XhsPlugin {
    fn invoke(&self, request: &Value) -> Result<Value, CrawlError> {
        let Some(program) = self.command.first() else {
            return Err(CrawlError::plugin(PLUGIN_HELP));
        };
        let mut command = Command::new(program);
        command
            .args(&self.command[1..])
            .env("ALL_CRAWLER_XHS_COOKIE", &self.cookie)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(path) = &self.plugin_path {
            command.env("ALL_CRAWLER_XHS_PLUGIN_PATH", path);
        }
        let mut child = command.spawn().map_err(|err| {
            CrawlError::plugin(format!(
                "Could not start XHS plugin command {:?}: {err}. {PLUGIN_HELP}",
                self.command
            ))
        })?;
        let payload = serde_json::to_string(request)
            .map_err(|err| CrawlError::plugin(format!("Could not encode plugin request: {err}")))?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(payload.as_bytes());
            let _ = stdin.write_all(b"\n");
            let _ = stdin.flush();
        }
        let output = child
            .wait_with_output()
            .map_err(|err| CrawlError::plugin(format!("XHS plugin process failed: {err}")))?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        let line = stdout.lines().map(str::trim).find(|line| !line.is_empty());
        let Some(line) = line else {
            let stderr = tail(&String::from_utf8_lossy(&output.stderr), 300);
            return Err(CrawlError::plugin(format!(
                "XHS plugin produced no output (status {}).{}",
                output.status,
                if stderr.is_empty() {
                    String::new()
                } else {
                    format!(" stderr: {stderr}")
                }
            )));
        };
        let response: Value = serde_json::from_str(line).map_err(|err| {
            let stderr = tail(&String::from_utf8_lossy(&output.stderr), 300);
            let mut message = format!("XHS plugin returned invalid JSON: {err}");
            if !stderr.is_empty() {
                message.push_str(&format!(" (stderr: {stderr})"));
            }
            CrawlError::plugin(message)
        })?;
        if !response.is_object() {
            return Err(CrawlError::plugin(
                "XHS plugin returned JSON that is not an object.",
            ));
        }
        if let Some(error) = response.get("error").filter(|value| !value.is_null()) {
            let message = error
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| error.to_string());
            return Err(CrawlError::plugin(message));
        }
        Ok(response)
    }

    /// Run a search through the plugin executable.
    pub fn search(&self, query: &SearchQuery) -> Result<Vec<SearchResult>, CrawlError> {
        let request = json!({
            "action": "search",
            "query": {
                "text": query.text,
                "limit": query.limit,
                "region": query.region,
                "language": query.language,
                "since": query.since,
                "until": query.until,
                "dry_run": query.dry_run,
                "follow_links": query.follow_links,
            }
        });
        let response = self.invoke(&request)?;
        let Some(items) = response.get("results").and_then(Value::as_array) else {
            return Err(CrawlError::plugin(
                "XHS plugin response is missing a 'results' array.",
            ));
        };
        let mut results = Vec::with_capacity(items.len());
        for (index, item) in items.iter().enumerate() {
            let parsed: SearchResult = serde_json::from_value(item.clone()).map_err(|err| {
                CrawlError::plugin(format!(
                    "XHS plugin result at index {index} is invalid: {err}"
                ))
            })?;
            results.push(parsed);
        }
        results.truncate(query.limit as usize);
        Ok(results)
    }

    /// Fetch one page through the plugin executable.
    pub fn fetch(&self, url: &str) -> Result<Option<PageContent>, CrawlError> {
        let absolute = ensure_http_url(url)?;
        let request = json!({ "action": "fetch", "url": absolute });
        let response = self.invoke(&request)?;
        let Some(page) = response.get("page") else {
            return Err(CrawlError::plugin(
                "XHS plugin response is missing a 'page' field.",
            ));
        };
        if page.is_null() {
            return Ok(None);
        }
        let parsed: PageContent = serde_json::from_value(page.clone()).map_err(|err| {
            CrawlError::plugin(format!("XHS plugin 'page' value is invalid: {err}"))
        })?;
        Ok(Some(parsed))
    }
}

/// Xiaohongshu optional plugin adapter.
pub struct XhsAdapter {
    config: AppConfig,
}

impl XhsAdapter {
    pub fn new(config: AppConfig) -> Self {
        Self { config }
    }
}

impl Adapter for XhsAdapter {
    fn name(&self) -> &str {
        "xhs"
    }

    fn search(
        &self,
        query: &SearchQuery,
        _fetcher: Option<Arc<dyn PageFetcher>>,
    ) -> Result<Vec<SearchResult>, CrawlError> {
        match resolve_plugin(&self.config)? {
            Some(plugin) => plugin.search(query),
            None if query.dry_run => {
                let mut metadata = Map::new();
                metadata.insert("dry_run".to_string(), Value::Bool(true));
                metadata.insert("configured".to_string(), Value::Bool(false));
                Ok(vec![SearchResult::new(
                    "xhs",
                    "[dry-run] Xiaohongshu plugin is not configured",
                    "https://www.xiaohongshu.com/",
                )
                .snippet(PLUGIN_HELP)
                .with_metadata(metadata)])
            }
            None => Err(CrawlError::plugin(PLUGIN_HELP)),
        }
    }

    fn fetch(
        &self,
        url: &str,
        _fetcher: Option<Arc<dyn PageFetcher>>,
    ) -> Result<Option<PageContent>, CrawlError> {
        let Some(plugin) = resolve_plugin(&self.config)? else {
            return Err(CrawlError::plugin(PLUGIN_HELP));
        };
        plugin.fetch(url)
    }
}
