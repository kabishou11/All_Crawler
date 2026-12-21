//! Configuration loading, validation, environment expansion, and masking.
//!
//! Precedence, from lowest to highest:
//!
//! 1. Built-in defaults ([`AppConfig::default`]).
//! 2. `.env` in the current working directory (never overrides existing env vars).
//! 3. `./config.yaml`, `$ALL_CRAWLER_CONFIG`, or `--config PATH`.
//! 4. `${VAR}` / `${VAR:-default}` expansion inside YAML values.
//!
//! `config.example.yaml` is a template only and is never loaded automatically.

use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::{Captures, Regex};
use serde_json::{json, Value as JsonValue};
use serde_yaml::{Mapping, Value as YamlValue};

use crate::error::CrawlError;

static ENV_PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\$\{([A-Z0-9_]+)(?::-([^}]*))?\}").unwrap());

pub const DEFAULT_USER_AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36";
pub const DEFAULT_BING_URL: &str = "https://www.bing.com/search";
pub const DEFAULT_YAHOO_URL: &str = "https://search.yahoo.com/search";
pub const DEFAULT_X_API_BASE: &str = "https://api.twitter.com/2";
pub const DEFAULT_X_GRAPHQL_ENDPOINT: &str = "https://twitter.com/i/api/graphql";
pub const DEFAULT_X_SEARCH_QUERY_ID: &str = "tUJgNbJvuiieOXvq7OmHwA";

/// X authentication mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum XMode {
    Api,
    Cookie,
}

impl XMode {
    pub fn as_str(self) -> &'static str {
        match self {
            XMode::Api => "api",
            XMode::Cookie => "cookie",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BrowserConfig {
    pub headless: bool,
    pub timeout_seconds: u64,
    pub window_width: u32,
    pub window_height: u32,
    pub chrome_binary: Option<String>,
    pub chromedriver: Option<String>,
    pub no_sandbox: bool,
}

impl Default for BrowserConfig {
    fn default() -> Self {
        Self {
            headless: true,
            timeout_seconds: 20,
            window_width: 1280,
            window_height: 720,
            chrome_binary: None,
            chromedriver: None,
            no_sandbox: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BingConfig {
    pub base_url: String,
    pub regions: Vec<String>,
    pub max_pages: u32,
    pub follow_links: bool,
}

impl Default for BingConfig {
    fn default() -> Self {
        Self {
            base_url: DEFAULT_BING_URL.to_string(),
            regions: vec!["US".to_string()],
            max_pages: 3,
            follow_links: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct YahooConfig {
    pub base_url: String,
    pub language: String,
    pub region: String,
    pub max_pages: u32,
    pub follow_links: bool,
}

impl Default for YahooConfig {
    fn default() -> Self {
        Self {
            base_url: DEFAULT_YAHOO_URL.to_string(),
            language: "en".to_string(),
            region: "US".to_string(),
            max_pages: 3,
            follow_links: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct XConfig {
    pub mode: XMode,
    pub api_base: String,
    pub bearer_token: String,
    pub cookie: String,
    pub web_bearer: String,
    pub graphql_endpoint: String,
    pub search_query_id: String,
}

impl Default for XConfig {
    fn default() -> Self {
        Self {
            mode: XMode::Api,
            api_base: DEFAULT_X_API_BASE.to_string(),
            bearer_token: String::new(),
            cookie: String::new(),
            web_bearer: String::new(),
            graphql_endpoint: DEFAULT_X_GRAPHQL_ENDPOINT.to_string(),
            search_query_id: DEFAULT_X_SEARCH_QUERY_ID.to_string(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct XhsConfig {
    pub enabled: bool,
    /// External executable + arguments speaking the JSON stdio plugin protocol.
    pub plugin_command: Vec<String>,
    /// Optional checkout root; refused when it looks like Spider_XHS.
    pub plugin_path: Option<String>,
    pub cookie: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AppConfig {
    pub output_dir: String,
    pub request_delay_seconds: f64,
    pub user_agent: String,
    pub browser: BrowserConfig,
    pub bing: BingConfig,
    pub yahoo: YahooConfig,
    pub x: XConfig,
    pub xhs: XhsConfig,
    pub source_path: Option<String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            output_dir: "./output".to_string(),
            request_delay_seconds: 1.0,
            user_agent: DEFAULT_USER_AGENT.to_string(),
            browser: BrowserConfig::default(),
            bing: BingConfig::default(),
            yahoo: YahooConfig::default(),
            x: XConfig::default(),
            xhs: XhsConfig::default(),
            source_path: None,
        }
    }
}

/// Expand a leading `~` to the user's home directory.
pub fn expand_tilde(path: &str) -> PathBuf {
    let home = env::var_os("HOME")
        .or_else(|| env::var_os("USERPROFILE"))
        .map(PathBuf::from);
    if path == "~" {
        if let Some(home) = home {
            return home;
        }
    }
    if let Some(rest) = path.strip_prefix("~/") {
        if let Some(home) = home {
            return home.join(rest);
        }
    }
    PathBuf::from(path)
}

fn is_empty_sentinel(text: &str) -> bool {
    matches!(text, "" | "null" | "None" | "none")
}

fn clean_text(text: &str) -> String {
    let trimmed = text.trim();
    if is_empty_sentinel(trimmed) {
        String::new()
    } else {
        trimmed.to_string()
    }
}

/// Parse one `.env` line. Returns `None` for blank, comment, or malformed lines.
pub fn parse_dotenv_line(raw: &str) -> Option<(String, String)> {
    let line = raw.trim().trim_start_matches('\u{feff}').trim();
    if line.is_empty() || line.starts_with('#') || !line.contains('=') {
        return None;
    }
    let (key, value) = line.split_once('=')?;
    let mut key = key.trim();
    if let Some(stripped) = key.strip_prefix("export ") {
        key = stripped.trim();
    }
    if key.is_empty() {
        return None;
    }
    let value = value.trim();
    let chars: Vec<char> = value.chars().collect();
    if chars.len() >= 2
        && (chars[0] == '"' || chars[0] == '\'')
        && chars[chars.len() - 1] == chars[0]
    {
        let quote = chars[0];
        let inner_start = quote.len_utf8();
        let inner_end = value.len() - quote.len_utf8();
        let inner = &value[inner_start..inner_end];
        let parsed = if quote == '"' {
            inner.replace("\\n", "\n").replace("\\\"", "\"")
        } else {
            inner.to_string()
        };
        return Some((key.to_string(), parsed));
    }
    let comment_at = [value.find(" #"), value.find("\t#")]
        .into_iter()
        .flatten()
        .min();
    let unquoted = match comment_at {
        Some(index) => &value[..index],
        None => value,
    };
    Some((key.to_string(), unquoted.trim().to_string()))
}

/// Load `KEY=VALUE` pairs into the process environment without overriding existing keys.
pub fn load_env_file(path: &Path) {
    if !path.is_file() {
        return;
    }
    let Ok(text) = fs::read_to_string(path) else {
        return;
    };
    for raw in text.lines() {
        if let Some((key, value)) = parse_dotenv_line(raw) {
            if env::var_os(&key).is_none() {
                env::set_var(key, value);
            }
        }
    }
}

fn expand_env_string(input: &str) -> String {
    ENV_PATTERN
        .replace_all(input, |caps: &Captures<'_>| {
            let name = &caps[1];
            let default = caps.get(2).map(|m| m.as_str());
            match env::var(name) {
                Ok(found) => found,
                Err(_) => default.unwrap_or("").to_string(),
            }
        })
        .into_owned()
}

/// Recursively expand `${VAR}` / `${VAR:-default}` inside YAML values.
pub fn expand_env_value(value: &YamlValue) -> YamlValue {
    match value {
        YamlValue::String(text) => YamlValue::String(expand_env_string(text)),
        YamlValue::Sequence(items) => {
            YamlValue::Sequence(items.iter().map(expand_env_value).collect())
        }
        YamlValue::Mapping(map) => YamlValue::Mapping(
            map.iter()
                .map(|(key, item)| (key.clone(), expand_env_value(item)))
                .collect(),
        ),
        other => other.clone(),
    }
}

fn yaml_type_name(value: &YamlValue) -> &'static str {
    match value {
        YamlValue::Null => "null",
        YamlValue::Bool(_) => "bool",
        YamlValue::Number(number) => {
            if number.is_i64() || number.is_u64() {
                "integer"
            } else {
                "float"
            }
        }
        YamlValue::String(_) => "string",
        YamlValue::Sequence(_) => "list",
        YamlValue::Mapping(_) => "mapping",
        YamlValue::Tagged(_) => "tagged",
    }
}

fn yaml_display(value: &YamlValue) -> String {
    match value {
        YamlValue::Null => "null".to_string(),
        YamlValue::Bool(flag) => flag.to_string(),
        YamlValue::Number(number) => number.to_string(),
        YamlValue::String(text) => format!("{text:?}"),
        other => yaml_type_name(other).to_string(),
    }
}

fn get<'a>(map: &'a Mapping, key: &str) -> Option<&'a YamlValue> {
    map.get(YamlValue::String(key.to_string()))
}

fn check_allowed_keys(map: &Mapping, allowed: &[&str], prefix: &str) -> Result<(), CrawlError> {
    let allowed: BTreeSet<&str> = allowed.iter().copied().collect();
    for (key, _) in map {
        let Some(name) = key.as_str() else {
            let full = if prefix.is_empty() {
                yaml_display(key)
            } else {
                format!("{prefix}.{}", yaml_display(key))
            };
            return Err(CrawlError::config(format!("unknown config key {full}")));
        };
        if !allowed.contains(name) {
            let full = if prefix.is_empty() {
                name.to_string()
            } else {
                format!("{prefix}.{name}")
            };
            if name == "plugin_module" || name == "plugin_path_module" {
                return Err(CrawlError::config(format!(
                    "unknown config key {full}; xhs.plugin_module was replaced by xhs.plugin_command \
                     (an external executable speaking the JSON stdio plugin protocol). See docs/xhs-plugin.md."
                )));
            }
            return Err(CrawlError::config(format!("unknown config key {full}")));
        }
    }
    Ok(())
}

fn section<'a>(root: &'a Mapping, key: &str) -> Result<Option<&'a Mapping>, CrawlError> {
    match get(root, key) {
        None | Some(YamlValue::Null) => Ok(None),
        Some(YamlValue::Mapping(map)) => Ok(Some(map)),
        Some(other) => Err(CrawlError::config(format!(
            "{key} must be a mapping, got {}",
            yaml_type_name(other)
        ))),
    }
}

fn clean_optional(value: Option<&YamlValue>, name: &str) -> Result<String, CrawlError> {
    let Some(value) = value else {
        return Ok(String::new());
    };
    match value {
        YamlValue::Null => Ok(String::new()),
        YamlValue::String(text) => Ok(clean_text(text)),
        YamlValue::Bool(flag) => Ok(clean_text(&flag.to_string())),
        YamlValue::Number(number) => Ok(clean_text(&number.to_string())),
        other => Err(CrawlError::config(format!(
            "{name} must be a string, got {}",
            yaml_type_name(other)
        ))),
    }
}

fn as_bool(value: Option<&YamlValue>, default: bool, name: &str) -> Result<bool, CrawlError> {
    let Some(value) = value else {
        return Ok(default);
    };
    match value {
        YamlValue::Null => Ok(default),
        YamlValue::Bool(flag) => Ok(*flag),
        other => {
            let text = match other {
                YamlValue::String(text) => text.trim().to_lowercase(),
                YamlValue::Number(number) => number.to_string().to_lowercase(),
                _ => {
                    return Err(CrawlError::config(format!(
                        "{name} must be a boolean (true/false), got {}",
                        yaml_display(other)
                    )))
                }
            };
            if text.is_empty() {
                return Ok(default);
            }
            match text.as_str() {
                "1" | "true" | "yes" | "on" => Ok(true),
                "0" | "false" | "no" | "off" => Ok(false),
                _ => Err(CrawlError::config(format!(
                    "{name} must be a boolean (true/false), got {}",
                    yaml_display(other)
                ))),
            }
        }
    }
}

fn check_int_range(
    value: i64,
    name: &str,
    minimum: Option<i64>,
    maximum: Option<i64>,
) -> Result<i64, CrawlError> {
    if let Some(minimum) = minimum {
        if value < minimum {
            return Err(CrawlError::config(format!(
                "{name} must be >= {minimum}, got {value}"
            )));
        }
    }
    if let Some(maximum) = maximum {
        if value > maximum {
            return Err(CrawlError::config(format!(
                "{name} must be <= {maximum}, got {value}"
            )));
        }
    }
    Ok(value)
}

fn as_int(
    value: Option<&YamlValue>,
    default: i64,
    name: &str,
    minimum: Option<i64>,
    maximum: Option<i64>,
) -> Result<i64, CrawlError> {
    let Some(value) = value else {
        return check_int_range(default, name, minimum, maximum);
    };
    match value {
        YamlValue::Null => check_int_range(default, name, minimum, maximum),
        YamlValue::Bool(_) => Err(CrawlError::config(format!(
            "{name} must be an integer, got {}",
            yaml_display(value)
        ))),
        YamlValue::Number(number) if number_is_float(number) => Err(CrawlError::config(format!(
            "{name} must be an integer, got {}",
            yaml_display(value)
        ))),
        YamlValue::Number(number) => {
            let parsed = number.as_i64().ok_or_else(|| {
                CrawlError::config(format!(
                    "{name} must be an integer, got {}",
                    yaml_display(value)
                ))
            })?;
            check_int_range(parsed, name, minimum, maximum)
        }
        YamlValue::String(text) => {
            if text.is_empty() {
                return check_int_range(default, name, minimum, maximum);
            }
            let parsed = text.trim().parse::<i64>().map_err(|_| {
                CrawlError::config(format!(
                    "{name} must be an integer, got {}",
                    yaml_display(value)
                ))
            })?;
            check_int_range(parsed, name, minimum, maximum)
        }
        other => Err(CrawlError::config(format!(
            "{name} must be an integer, got {}",
            yaml_display(other)
        ))),
    }
}

fn number_is_float(number: &serde_yaml::Number) -> bool {
    !(number.is_i64() || number.is_u64())
}

fn as_float(
    value: Option<&YamlValue>,
    default: f64,
    name: &str,
    minimum: Option<f64>,
    maximum: Option<f64>,
) -> Result<f64, CrawlError> {
    let Some(value) = value else {
        return check_float_range(default, name, minimum, maximum);
    };
    if matches!(value, YamlValue::Null) {
        return check_float_range(default, name, minimum, maximum);
    }
    if matches!(value, YamlValue::Bool(_)) {
        return Err(CrawlError::config(format!(
            "{name} must be a number, got {}",
            yaml_display(value)
        )));
    }
    let text = match value {
        YamlValue::Number(number) => number.to_string(),
        YamlValue::String(text) => {
            if text.is_empty() {
                return check_float_range(default, name, minimum, maximum);
            }
            text.trim().to_string()
        }
        other => {
            return Err(CrawlError::config(format!(
                "{name} must be a number, got {}",
                yaml_display(other)
            )))
        }
    };
    let parsed = text.parse::<f64>().map_err(|_| {
        CrawlError::config(format!(
            "{name} must be a number, got {}",
            yaml_display(value)
        ))
    })?;
    if !parsed.is_finite() {
        return Err(CrawlError::config(format!(
            "{name} must be a finite number, got {}",
            yaml_display(value)
        )));
    }
    check_float_range(parsed, name, minimum, maximum)
}

fn check_float_range(
    value: f64,
    name: &str,
    minimum: Option<f64>,
    maximum: Option<f64>,
) -> Result<f64, CrawlError> {
    if let Some(minimum) = minimum {
        if value < minimum {
            return Err(CrawlError::config(format!(
                "{name} must be >= {minimum:?}, got {value:?}"
            )));
        }
    }
    if let Some(maximum) = maximum {
        if value > maximum {
            return Err(CrawlError::config(format!(
                "{name} must be <= {maximum:?}, got {value:?}"
            )));
        }
    }
    Ok(value)
}

fn parse_regions(value: Option<&YamlValue>, name: &str) -> Result<Vec<String>, CrawlError> {
    let Some(value) = value else {
        return Ok(vec!["US".to_string()]);
    };
    let cleaned: Vec<String> = match value {
        YamlValue::Null => return Ok(vec!["US".to_string()]),
        YamlValue::String(text) => {
            if text.is_empty() {
                return Ok(vec!["US".to_string()]);
            }
            text.split(',')
                .map(|item| item.trim().to_string())
                .filter(|item| !item.is_empty())
                .collect()
        }
        YamlValue::Sequence(items) => {
            if items.is_empty() {
                return Ok(vec!["US".to_string()]);
            }
            let mut collected = Vec::new();
            for item in items {
                let text = match item {
                    YamlValue::String(text) => text.trim().to_string(),
                    YamlValue::Bool(flag) => flag.to_string(),
                    YamlValue::Number(number) => number.to_string(),
                    YamlValue::Null => String::new(),
                    other => {
                        return Err(CrawlError::config(format!(
                            "{name} must be a list or comma-separated string, got {}",
                            yaml_type_name(other)
                        )))
                    }
                };
                if !text.is_empty() {
                    collected.push(text);
                }
            }
            collected
        }
        other => {
            return Err(CrawlError::config(format!(
                "{name} must be a list or comma-separated string, got {}",
                yaml_display(other)
            )))
        }
    };
    if cleaned.is_empty() {
        return Err(CrawlError::config(format!(
            "{name} must contain at least one region"
        )));
    }
    Ok(cleaned)
}

fn parse_plugin_command(value: Option<&YamlValue>) -> Result<Vec<String>, CrawlError> {
    const NAME: &str = "xhs.plugin_command";
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    match value {
        YamlValue::Null => Ok(Vec::new()),
        YamlValue::String(text) => {
            let trimmed = clean_text(text);
            if trimmed.is_empty() {
                Ok(Vec::new())
            } else {
                Ok(trimmed.split_whitespace().map(str::to_string).collect())
            }
        }
        YamlValue::Sequence(items) => {
            let mut command = Vec::new();
            for item in items {
                let piece = match item {
                    YamlValue::String(text) => text.trim().to_string(),
                    YamlValue::Bool(flag) => flag.to_string(),
                    YamlValue::Number(number) => number.to_string(),
                    _ => {
                        return Err(CrawlError::config(format!(
                            "{NAME} entries must be non-empty strings"
                        )))
                    }
                };
                if piece.is_empty() {
                    return Err(CrawlError::config(format!(
                        "{NAME} entries must be non-empty strings"
                    )));
                }
                command.push(piece);
            }
            Ok(command)
        }
        other => Err(CrawlError::config(format!(
            "{NAME} must be a list of strings or a string, got {}",
            yaml_type_name(other)
        ))),
    }
}

fn browser_from(map: Option<&Mapping>) -> Result<BrowserConfig, CrawlError> {
    let Some(map) = map else {
        return Ok(BrowserConfig::default());
    };
    check_allowed_keys(
        map,
        &[
            "headless",
            "timeout_seconds",
            "window_width",
            "window_height",
            "chrome_binary",
            "chromedriver",
            "no_sandbox",
        ],
        "browser",
    )?;
    let chrome_binary = clean_optional(get(map, "chrome_binary"), "browser.chrome_binary")?;
    let chromedriver = clean_optional(get(map, "chromedriver"), "browser.chromedriver")?;
    Ok(BrowserConfig {
        headless: as_bool(get(map, "headless"), true, "browser.headless")?,
        timeout_seconds: as_int(
            get(map, "timeout_seconds"),
            20,
            "browser.timeout_seconds",
            Some(1),
            Some(600),
        )? as u64,
        window_width: as_int(
            get(map, "window_width"),
            1280,
            "browser.window_width",
            Some(200),
            Some(10_000),
        )? as u32,
        window_height: as_int(
            get(map, "window_height"),
            720,
            "browser.window_height",
            Some(200),
            Some(10_000),
        )? as u32,
        chrome_binary: (!chrome_binary.is_empty()).then_some(chrome_binary),
        chromedriver: (!chromedriver.is_empty()).then_some(chromedriver),
        no_sandbox: as_bool(get(map, "no_sandbox"), false, "browser.no_sandbox")?,
    })
}

fn bing_from(map: Option<&Mapping>) -> Result<BingConfig, CrawlError> {
    let Some(map) = map else {
        return Ok(BingConfig::default());
    };
    check_allowed_keys(
        map,
        &["base_url", "regions", "max_pages", "follow_links"],
        "bing",
    )?;
    let base_url = clean_optional(get(map, "base_url"), "bing.base_url")?;
    Ok(BingConfig {
        base_url: if base_url.is_empty() {
            DEFAULT_BING_URL.to_string()
        } else {
            base_url
        },
        regions: parse_regions(get(map, "regions"), "bing.regions")?,
        max_pages: as_int(
            get(map, "max_pages"),
            3,
            "bing.max_pages",
            Some(1),
            Some(50),
        )? as u32,
        follow_links: as_bool(get(map, "follow_links"), false, "bing.follow_links")?,
    })
}

fn yahoo_from(map: Option<&Mapping>) -> Result<YahooConfig, CrawlError> {
    let Some(map) = map else {
        return Ok(YahooConfig::default());
    };
    check_allowed_keys(
        map,
        &[
            "base_url",
            "language",
            "region",
            "max_pages",
            "follow_links",
        ],
        "yahoo",
    )?;
    let base_url = clean_optional(get(map, "base_url"), "yahoo.base_url")?;
    let language = clean_optional(get(map, "language"), "yahoo.language")?;
    let region = clean_optional(get(map, "region"), "yahoo.region")?;
    Ok(YahooConfig {
        base_url: if base_url.is_empty() {
            DEFAULT_YAHOO_URL.to_string()
        } else {
            base_url
        },
        language: if language.is_empty() {
            "en".to_string()
        } else {
            language
        },
        region: if region.is_empty() {
            "US".to_string()
        } else {
            region
        },
        max_pages: as_int(
            get(map, "max_pages"),
            3,
            "yahoo.max_pages",
            Some(1),
            Some(50),
        )? as u32,
        follow_links: as_bool(get(map, "follow_links"), false, "yahoo.follow_links")?,
    })
}

fn x_from(map: Option<&Mapping>) -> Result<XConfig, CrawlError> {
    let Some(map) = map else {
        return Ok(XConfig::default());
    };
    check_allowed_keys(
        map,
        &[
            "mode",
            "api_base",
            "bearer_token",
            "cookie",
            "web_bearer",
            "graphql_endpoint",
            "search_query_id",
        ],
        "x",
    )?;
    let mode_text = clean_optional(get(map, "mode"), "x.mode")?;
    let mode = match mode_text.to_lowercase().as_str() {
        "" | "api" => XMode::Api,
        "cookie" => XMode::Cookie,
        _ => return Err(CrawlError::config("x.mode must be 'api' or 'cookie'")),
    };
    let api_base = clean_optional(get(map, "api_base"), "x.api_base")?;
    let graphql_endpoint = clean_optional(get(map, "graphql_endpoint"), "x.graphql_endpoint")?;
    let search_query_id = clean_optional(get(map, "search_query_id"), "x.search_query_id")?;
    Ok(XConfig {
        mode,
        api_base: if api_base.is_empty() {
            DEFAULT_X_API_BASE.to_string()
        } else {
            api_base
        },
        bearer_token: clean_optional(get(map, "bearer_token"), "x.bearer_token")?,
        cookie: clean_optional(get(map, "cookie"), "x.cookie")?,
        web_bearer: clean_optional(get(map, "web_bearer"), "x.web_bearer")?,
        graphql_endpoint: if graphql_endpoint.is_empty() {
            DEFAULT_X_GRAPHQL_ENDPOINT.to_string()
        } else {
            graphql_endpoint
        },
        search_query_id: if search_query_id.is_empty() {
            DEFAULT_X_SEARCH_QUERY_ID.to_string()
        } else {
            search_query_id
        },
    })
}

fn xhs_from(map: Option<&Mapping>) -> Result<XhsConfig, CrawlError> {
    let Some(map) = map else {
        return Ok(XhsConfig::default());
    };
    check_allowed_keys(
        map,
        &["enabled", "plugin_command", "plugin_path", "cookie"],
        "xhs",
    )?;
    let plugin_path = clean_optional(get(map, "plugin_path"), "xhs.plugin_path")?;
    Ok(XhsConfig {
        enabled: as_bool(get(map, "enabled"), false, "xhs.enabled")?,
        plugin_command: parse_plugin_command(get(map, "plugin_command"))?,
        plugin_path: (!plugin_path.is_empty()).then_some(plugin_path),
        cookie: clean_optional(get(map, "cookie"), "xhs.cookie")?,
    })
}

/// Build a validated [`AppConfig`] from an already-parsed YAML value.
pub fn config_from_mapping_with_source(
    data: &YamlValue,
    source_path: Option<String>,
) -> Result<AppConfig, CrawlError> {
    let expanded = expand_env_value(data);
    let map = match &expanded {
        YamlValue::Null => Mapping::new(),
        YamlValue::Mapping(map) => map.clone(),
        _ => return Err(CrawlError::config("config root must be a mapping")),
    };
    check_allowed_keys(
        &map,
        &[
            "output_dir",
            "request_delay_seconds",
            "user_agent",
            "browser",
            "bing",
            "yahoo",
            "x",
            "xhs",
        ],
        "",
    )?;
    let output_dir = clean_optional(get(&map, "output_dir"), "output_dir")?;
    let user_agent = clean_optional(get(&map, "user_agent"), "user_agent")?;
    Ok(AppConfig {
        output_dir: if output_dir.is_empty() {
            "./output".to_string()
        } else {
            output_dir
        },
        request_delay_seconds: as_float(
            get(&map, "request_delay_seconds"),
            1.0,
            "request_delay_seconds",
            Some(0.0),
            Some(300.0),
        )?,
        user_agent: if user_agent.is_empty() {
            DEFAULT_USER_AGENT.to_string()
        } else {
            user_agent
        },
        browser: browser_from(section(&map, "browser")?)?,
        bing: bing_from(section(&map, "bing")?)?,
        yahoo: yahoo_from(section(&map, "yahoo")?)?,
        x: x_from(section(&map, "x")?)?,
        xhs: xhs_from(section(&map, "xhs")?)?,
        source_path,
    })
}

/// Build a validated [`AppConfig`] from a YAML mapping.
pub fn config_from_mapping(data: &YamlValue) -> Result<AppConfig, CrawlError> {
    config_from_mapping_with_source(data, None)
}

/// Parse a YAML config string (root `null`/empty becomes defaults).
pub fn config_from_yaml(yaml: &str) -> Result<AppConfig, CrawlError> {
    let value = parse_yaml(yaml, "config")?;
    config_from_mapping(&value)
}

fn parse_yaml(text: &str, label: &str) -> Result<YamlValue, CrawlError> {
    if text.trim().is_empty() {
        return Ok(YamlValue::Null);
    }
    serde_yaml::from_str::<YamlValue>(text)
        .map_err(|err| CrawlError::config(format!("could not parse YAML in {label}: {err}")))
}

/// Read and parse a YAML config file.
pub fn load_yaml_file(path: &Path) -> Result<YamlValue, CrawlError> {
    let text = fs::read_to_string(path).map_err(|err| {
        CrawlError::config(format!(
            "could not read config file {}: {err}",
            path.display()
        ))
    })?;
    let loaded = parse_yaml(&text, &path.display().to_string())?;
    match loaded {
        YamlValue::Null => Ok(YamlValue::Mapping(Mapping::new())),
        YamlValue::Mapping(_) => Ok(loaded),
        _ => Err(CrawlError::config(format!(
            "{} must contain a YAML mapping",
            path.display()
        ))),
    }
}

/// Locate the config file to use. `config.example.yaml` is never auto-discovered.
pub fn discover_config_path(explicit: Option<&str>) -> Result<Option<PathBuf>, CrawlError> {
    if let Some(explicit) = explicit.filter(|value| !value.is_empty()) {
        let path = expand_tilde(explicit);
        if !path.is_file() {
            return Err(CrawlError::config(format!(
                "config file not found: {}",
                path.display()
            )));
        }
        return Ok(Some(path));
    }
    if let Ok(env_path) = env::var("ALL_CRAWLER_CONFIG") {
        if !env_path.is_empty() {
            let path = expand_tilde(&env_path);
            if !path.is_file() {
                return Err(CrawlError::config(format!(
                    "ALL_CRAWLER_CONFIG not found: {}",
                    path.display()
                )));
            }
            return Ok(Some(path));
        }
    }
    let cwd = env::current_dir().map_err(|err| {
        CrawlError::config(format!("could not determine current directory: {err}"))
    })?;
    let candidate = cwd.join("config.yaml");
    if candidate.is_file() {
        return Ok(Some(candidate));
    }
    Ok(None)
}

/// Load configuration with documented precedence.
pub fn load_config(explicit: Option<&str>, load_dotenv: bool) -> Result<AppConfig, CrawlError> {
    if load_dotenv {
        let cwd = env::current_dir().map_err(|err| {
            CrawlError::config(format!("could not determine current directory: {err}"))
        })?;
        load_env_file(&cwd.join(".env"));
    }
    let Some(path) = discover_config_path(explicit)? else {
        return config_from_mapping_with_source(&YamlValue::Null, None);
    };
    let loaded = load_yaml_file(&path)?;
    config_from_mapping_with_source(&loaded, Some(path.display().to_string()))
}

/// Mask a secret: `***` for short values, `ab***yz` for longer ones, `""` for empty.
pub fn mask_secret(value: &str) -> String {
    if value.is_empty() {
        return String::new();
    }
    let chars: Vec<char> = value.chars().collect();
    if chars.len() <= 8 {
        return "***".to_string();
    }
    let prefix: String = chars.iter().take(2).collect();
    let suffix: String = chars.iter().skip(chars.len() - 2).collect();
    format!("{prefix}***{suffix}")
}

/// Full configuration as JSON with every secret masked. Never leaks tokens or cookies.
pub fn public_view(config: &AppConfig) -> JsonValue {
    json!({
        "source_path": config.source_path,
        "output_dir": config.output_dir,
        "request_delay_seconds": config.request_delay_seconds,
        "browser": {
            "headless": config.browser.headless,
            "timeout_seconds": config.browser.timeout_seconds,
            "window_width": config.browser.window_width,
            "window_height": config.browser.window_height,
            "chrome_binary": config.browser.chrome_binary,
            "chromedriver": config.browser.chromedriver,
            "no_sandbox": config.browser.no_sandbox,
        },
        "bing": {
            "base_url": config.bing.base_url,
            "regions": config.bing.regions,
            "max_pages": config.bing.max_pages,
            "follow_links": config.bing.follow_links,
        },
        "yahoo": {
            "base_url": config.yahoo.base_url,
            "language": config.yahoo.language,
            "region": config.yahoo.region,
            "max_pages": config.yahoo.max_pages,
            "follow_links": config.yahoo.follow_links,
        },
        "x": {
            "mode": config.x.mode.as_str(),
            "api_base": config.x.api_base,
            "bearer_token": mask_secret(&config.x.bearer_token),
            "cookie": mask_secret(&config.x.cookie),
            "web_bearer": mask_secret(&config.x.web_bearer),
            "graphql_endpoint": config.x.graphql_endpoint,
            "search_query_id": config.x.search_query_id,
        },
        "xhs": {
            "enabled": config.xhs.enabled,
            "plugin_command": config.xhs.plugin_command,
            "plugin_path": config.xhs.plugin_path,
            "cookie": mask_secret(&config.xhs.cookie),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static ENV_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn defaults_and_empty_inputs() {
        let cfg = config_from_mapping(&YamlValue::Null).unwrap();
        assert_eq!(cfg.output_dir, "./output");
        assert_eq!(cfg.bing.regions, vec!["US"]);
        assert_eq!(cfg.x.mode, XMode::Api);
        assert!(!cfg.browser.no_sandbox);
        assert!(cfg.source_path.is_none());
        assert!(config_from_mapping(&serde_yaml::from_str("[]").unwrap()).is_err());
        assert!(config_from_yaml("").unwrap() == AppConfig::default());
    }

    #[test]
    fn coercion_and_defaults() {
        let cfg = config_from_yaml(
            r#"
request_delay_seconds: "0.25"
browser:
  headless: "off"
  timeout_seconds: "30"
  no_sandbox: "yes"
  chrome_binary: " /bin/chrome "
bing:
  regions: "US, DE"
  max_pages: "5"
  follow_links: "true"
yahoo:
  max_pages: 2
  follow_links: 1
x:
  mode: "COOKIE"
  cookie: "null"
xhs:
  enabled: "on"
  plugin_command: ["python3", "wrapper.py"]
  plugin_path: " /tmp/x "
"#,
        )
        .unwrap();
        assert_eq!(cfg.request_delay_seconds, 0.25);
        assert!(!cfg.browser.headless);
        assert_eq!(cfg.browser.timeout_seconds, 30);
        assert!(cfg.browser.no_sandbox);
        assert_eq!(cfg.browser.chrome_binary.as_deref(), Some("/bin/chrome"));
        assert_eq!(cfg.bing.regions, vec!["US", "DE"]);
        assert_eq!(cfg.bing.max_pages, 5);
        assert!(cfg.bing.follow_links);
        assert_eq!(cfg.yahoo.max_pages, 2);
        assert!(cfg.yahoo.follow_links);
        assert_eq!(cfg.x.mode, XMode::Cookie);
        assert_eq!(cfg.x.cookie, "");
        assert!(cfg.xhs.enabled);
        assert_eq!(cfg.xhs.plugin_command, vec!["python3", "wrapper.py"]);
        assert_eq!(cfg.xhs.plugin_path.as_deref(), Some("/tmp/x"));

        let defaults = config_from_yaml(
            r#"
bing:
  regions: []
user_agent: ""
output_dir: "null"
xhs:
  plugin_command: "python3   wrapper.py"
"#,
        )
        .unwrap();
        assert_eq!(defaults.bing.regions, vec!["US"]);
        assert!(defaults.user_agent.starts_with("Mozilla/5.0"));
        assert_eq!(defaults.output_dir, "./output");
        assert!(!defaults.browser.no_sandbox);
        assert_eq!(defaults.xhs.plugin_command, vec!["python3", "wrapper.py"]);
    }

    #[test]
    fn invalid_types_and_ranges_name_the_key() {
        let cases = [
            ("[]", "root"),
            ("bing: []", "bing must be a mapping"),
            (
                "browser:\n  timeout_seconds: abc",
                "browser.timeout_seconds",
            ),
            (
                "browser:\n  timeout_seconds: true",
                "browser.timeout_seconds",
            ),
            (
                "browser:\n  max_width: 1",
                "unknown config key browser.max_width",
            ),
            ("bing:\n  max_pagse: 1", "unknown config key bing.max_pagse"),
            (
                "xhs:\n  plugin_module: foo",
                "replaced by xhs.plugin_command",
            ),
            ("request_delay_seconds: fast", "request_delay_seconds"),
            ("request_delay_seconds: nan", "request_delay_seconds"),
            ("browser:\n  headless: maybe", "browser.headless"),
            ("x:\n  mode: scrape", "x.mode"),
            ("bing:\n  max_pages: 0", "bing.max_pages"),
            ("bing:\n  max_pages: 999", "bing.max_pages"),
            ("bing:\n  max_pages: 3.0", "bing.max_pages"),
            ("bing:\n  max_pages: 3.5", "bing.max_pages"),
            ("bing:\n  max_pages: true", "bing.max_pages"),
            ("bing:\n  max_pages: \"2.5\"", "bing.max_pages"),
            ("request_delay_seconds: -1", "request_delay_seconds"),
            ("browser:\n  window_width: 10", "browser.window_width"),
            ("xhs:\n  enabled: sometimes", "xhs.enabled"),
            ("bing:\n  regions: 5", "bing.regions"),
            ("bing:\n  regions: [\"\", \" \"]", "at least one region"),
            (
                "bing:\n  base_url: [\"https://example.com\"]",
                "bing.base_url must be a string",
            ),
            ("user_agent:\n  ua: x", "user_agent must be a string"),
            (
                "browser:\n  chrome_binary:\n    path: /bin/chrome",
                "browser.chrome_binary must be a string",
            ),
            ("xhs:\n  plugin_command: [\"\"]", "xhs.plugin_command"),
            ("xhs:\n  plugin_command: 3", "xhs.plugin_command"),
        ];
        for (text, expected) in cases {
            let err = config_from_yaml(text).unwrap_err();
            assert!(err.to_string().contains(expected), "{text} -> {err}");
            assert_eq!(err.kind(), "config");
        }
    }

    #[test]
    fn public_view_masks_all_secrets() {
        let cfg = config_from_yaml(
            r#"
x:
  mode: cookie
  bearer_token: "bearer-secret-value"
  cookie: "auth_token=aaaaaaaa; ct0=bbbbbbbb"
  web_bearer: "short"
xhs:
  cookie: "xhs-secret-cookie-value"
  plugin_command: ["python3", "plugin.py"]
"#,
        )
        .unwrap();
        let view = public_view(&cfg);
        let blob = view.to_string();
        for secret in [
            "bearer-secret-value",
            "auth_token=aaaaaaaa",
            "xhs-secret-cookie-value",
        ] {
            assert!(!blob.contains(secret));
        }
        assert_eq!(view["x"]["bearer_token"], "be***ue");
        assert_eq!(view["x"]["web_bearer"], "***");
        assert_eq!(view["xhs"]["cookie"], "xh***ue");
        assert_eq!(view["x"]["graphql_endpoint"], DEFAULT_X_GRAPHQL_ENDPOINT);
        assert_eq!(view["browser"]["no_sandbox"], false);
        assert_eq!(view["bing"]["follow_links"], false);
        assert_eq!(view["yahoo"]["language"], "en");
        assert_eq!(mask_secret(""), "");
        assert_eq!(mask_secret("12345678"), "***");
        assert_eq!(mask_secret("123456789"), "12***89");
    }

    #[test]
    fn dotenv_parser_features() {
        let parsed = |line: &str| parse_dotenv_line(line);
        assert_eq!(
            parsed("PLAIN_KEY=plain-value  # inline comment"),
            Some(("PLAIN_KEY".into(), "plain-value".into()))
        );
        assert_eq!(
            parsed("export EXPORTED_KEY='quoted # not comment'"),
            Some(("EXPORTED_KEY".into(), "quoted # not comment".into()))
        );
        assert_eq!(
            parsed("DOUBLE_KEY=\"line\\nbreak\""),
            Some(("DOUBLE_KEY".into(), "line\nbreak".into()))
        );
        assert_eq!(
            parsed("\"SPACED_KEY = spaced value "),
            Some(("\"SPACED_KEY".into(), "spaced value".into()))
        );
        assert_eq!(
            parsed("SPACED_KEY = spaced value "),
            Some(("SPACED_KEY".into(), "spaced value".into()))
        );
        assert_eq!(parsed("BAD_LINE_WITHOUT_EQUALS"), None);
        assert_eq!(parsed("=nameless"), None);
        assert_eq!(parsed("# comment"), None);
        assert_eq!(
            parsed("\u{feff}BOM_KEY=bom"),
            Some(("BOM_KEY".into(), "bom".into()))
        );
        assert_eq!(
            parsed("TAB_KEY=value\t# note"),
            Some(("TAB_KEY".into(), "value".into()))
        );
        assert_eq!(
            parsed("DOUBLE_QUOTED=\"a\\\"b\""),
            Some(("DOUBLE_QUOTED".into(), "a\"b".into()))
        );
    }

    #[test]
    fn env_loading_and_expansion() {
        let _guard = ENV_LOCK.lock().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let env_file = dir.path().join(".env");
        fs::write(
            &env_file,
            "\u{feff}# comment\nCFG_TEST_PLAIN=plain-value  # inline\n\
             export CFG_TEST_EXPORTED='quoted # not comment'\n\
             CFG_TEST_DOUBLE=\"line\\nbreak\"\n\
             CFG_TEST_EXISTING=from-file\n",
        )
        .unwrap();
        for key in [
            "CFG_TEST_PLAIN",
            "CFG_TEST_EXPORTED",
            "CFG_TEST_DOUBLE",
            "CFG_TEST_EXISTING",
        ] {
            env::remove_var(key);
        }
        env::set_var("CFG_TEST_EXISTING", "from-process");
        load_env_file(&env_file);
        assert_eq!(env::var("CFG_TEST_PLAIN").unwrap(), "plain-value");
        assert_eq!(
            env::var("CFG_TEST_EXPORTED").unwrap(),
            "quoted # not comment"
        );
        assert_eq!(env::var("CFG_TEST_DOUBLE").unwrap(), "line\nbreak");
        assert_eq!(env::var("CFG_TEST_EXISTING").unwrap(), "from-process");
        load_env_file(&dir.path().join("missing.env"));

        env::set_var("ALL_CRAWLER_TEST_TOKEN", "tok-123456789");
        env::remove_var("ALL_CRAWLER_TEST_MISSING");
        let cfg = config_from_yaml(
            r#"
bing:
  regions: ["${ALL_CRAWLER_TEST_REGION:-DE}"]
x:
  bearer_token: "${ALL_CRAWLER_TEST_TOKEN}"
  web_bearer: "${ALL_CRAWLER_TEST_MISSING:-fallback}"
  cookie: "${ALL_CRAWLER_TEST_MISSING}"
"#,
        )
        .unwrap();
        assert_eq!(cfg.bing.regions, vec!["DE"]);
        assert_eq!(cfg.x.bearer_token, "tok-123456789");
        assert_eq!(cfg.x.web_bearer, "fallback");
        assert_eq!(cfg.x.cookie, "");
        for key in [
            "CFG_TEST_PLAIN",
            "CFG_TEST_EXPORTED",
            "CFG_TEST_DOUBLE",
            "CFG_TEST_EXISTING",
            "ALL_CRAWLER_TEST_TOKEN",
        ] {
            env::remove_var(key);
        }
    }

    #[test]
    fn load_config_paths_and_yaml_errors() {
        let _guard = ENV_LOCK.lock().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let cfg_path = dir.path().join("config.yaml");
        fs::write(&cfg_path, "yahoo:\n  max_pages: 2\n").unwrap();
        let cfg = load_config(Some(cfg_path.to_str().unwrap()), false).unwrap();
        assert_eq!(cfg.yahoo.max_pages, 2);
        assert_eq!(cfg.source_path.as_deref(), Some(cfg_path.to_str().unwrap()));
        assert!(
            discover_config_path(Some(dir.path().join("nope.yaml").to_str().unwrap()))
                .unwrap_err()
                .to_string()
                .contains("config file not found")
        );

        let bad = dir.path().join("bad.yaml");
        fs::write(&bad, "bing: [unclosed\n").unwrap();
        assert!(load_yaml_file(&bad)
            .unwrap_err()
            .to_string()
            .contains("could not parse YAML"));
        let scalar = dir.path().join("scalar.yaml");
        fs::write(&scalar, "just-a-string\n").unwrap();
        assert!(load_yaml_file(&scalar)
            .unwrap_err()
            .to_string()
            .contains("YAML mapping"));
        assert!(load_yaml_file(&dir.path().join("missing.yaml"))
            .unwrap_err()
            .to_string()
            .contains("could not read"));
        let empty = dir.path().join("empty.yaml");
        fs::write(&empty, "").unwrap();
        assert_eq!(
            load_yaml_file(&empty).unwrap(),
            YamlValue::Mapping(Mapping::new())
        );

        let previous_dir = env::current_dir().unwrap();
        env::set_current_dir(dir.path()).unwrap();
        env::remove_var("ALL_CRAWLER_CONFIG");
        fs::remove_file(&cfg_path).unwrap();
        let defaults = load_config(None, false).unwrap();
        assert!(defaults.source_path.is_none());
        assert_eq!(defaults.bing.max_pages, 3);
        fs::write(
            dir.path().join(".env"),
            "ALL_CRAWLER_CFG_TEST_TOKEN=from-dotenv-token\n",
        )
        .unwrap();
        fs::write(
            dir.path().join("config.yaml"),
            "x:\n  bearer_token: \"${ALL_CRAWLER_CFG_TEST_TOKEN}\"\n",
        )
        .unwrap();
        env::remove_var("ALL_CRAWLER_CFG_TEST_TOKEN");
        let loaded = load_config(None, true).unwrap();
        assert_eq!(loaded.x.bearer_token, "from-dotenv-token");
        assert_eq!(
            loaded.source_path.as_deref(),
            Some(
                env::current_dir()
                    .unwrap()
                    .join("config.yaml")
                    .to_str()
                    .unwrap()
            )
        );
        env::remove_var("ALL_CRAWLER_CFG_TEST_TOKEN");
        env::set_var("ALL_CRAWLER_CONFIG", &cfg_path);
        assert_eq!(
            discover_config_path(None).unwrap().as_deref(),
            Some(cfg_path.as_path())
        );
        env::set_var("ALL_CRAWLER_CONFIG", dir.path().join("missing-env.yaml"));
        assert!(discover_config_path(None)
            .unwrap_err()
            .to_string()
            .contains("ALL_CRAWLER_CONFIG not found"));
        env::remove_var("ALL_CRAWLER_CONFIG");
        env::set_current_dir(previous_dir).unwrap();
    }
}
