//! Environment diagnostics for `all-crawler doctor`.
//!
//! Every check reports a boolean or a path/boolean pair — never a secret value.

use std::env;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::adapters::x_twitter::cookie_has_session;
use crate::adapters::xhs::resolve_plugin;
use crate::config::{expand_tilde, AppConfig, XMode};

const CHROME_NAMES: &[&str] = &[
    "google-chrome",
    "google-chrome-stable",
    "chromium",
    "chromium-browser",
    "chrome",
];
const CHROME_MAC_PATHS: &[&str] = &[
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/Applications/Chromium.app/Contents/MacOS/Chromium",
];

fn find_in_path(name: &str) -> Option<PathBuf> {
    let paths = env::var_os("PATH")?;
    env::split_paths(&paths)
        .map(|dir| dir.join(name))
        .find(|path| path.is_file())
}

/// Locate Chrome from config, PATH, or the standard macOS app paths.
pub fn find_chrome(config: &AppConfig) -> Option<String> {
    if let Some(configured) = config.browser.chrome_binary.as_deref() {
        let path = expand_tilde(configured);
        return path.is_file().then(|| path.to_string_lossy().into_owned());
    }
    for name in CHROME_NAMES {
        if let Some(found) = find_in_path(name) {
            return Some(found.to_string_lossy().into_owned());
        }
    }
    for candidate in CHROME_MAC_PATHS {
        let path = Path::new(candidate);
        if path.is_file() {
            return Some((*candidate).to_string());
        }
    }
    None
}

/// Locate `chromedriver` from config or PATH.
pub fn find_chromedriver(config: &AppConfig) -> Option<String> {
    if let Some(configured) = config.browser.chromedriver.as_deref() {
        let path = expand_tilde(configured);
        return path.is_file().then(|| path.to_string_lossy().into_owned());
    }
    find_in_path("chromedriver").map(|path| path.to_string_lossy().into_owned())
}

fn x_status(config: &AppConfig) -> Value {
    if config.x.mode == XMode::Cookie {
        let cookie_ok = cookie_has_session(&config.x.cookie);
        let bearer_ok = !config.x.web_bearer.is_empty();
        json!({
            "ready": cookie_ok && bearer_ok,
            "detail": format!(
                "cookie mode: auth_token+ct0 cookies {}, web bearer {}",
                if cookie_ok { "present" } else { "missing" },
                if bearer_ok { "present" } else { "missing" }
            )
        })
    } else {
        let ready = !config.x.bearer_token.is_empty();
        json!({
            "ready": ready,
            "detail": format!(
                "api mode: bearer token {}",
                if ready { "present" } else { "missing" }
            )
        })
    }
}

fn xhs_program_found(program: &str) -> bool {
    let path = expand_tilde(program);
    if path.components().count() > 1 {
        return path.is_file();
    }
    find_in_path(program).is_some()
}

fn xhs_status(config: &AppConfig) -> Value {
    match resolve_plugin(config) {
        Err(error) => json!({
            "ready": false,
            "detail": format!("optional plugin misconfigured: {error}")
        }),
        Ok(None) => json!({
            "ready": false,
            "detail": "optional plugin not configured (Xiaohongshu is not bundled)"
        }),
        Ok(Some(plugin)) => match plugin.command.first() {
            Some(program) if xhs_program_found(program) => {
                let detail = if plugin.command.len() > 1 {
                    format!(
                        "optional plugin command configured: {program} (+{} args)",
                        plugin.command.len() - 1
                    )
                } else {
                    format!("optional plugin command configured: {program}")
                };
                json!({ "ready": true, "detail": detail })
            }
            Some(program) => json!({
                "ready": false,
                "detail": format!("optional plugin command not found: {program}")
            }),
            None => json!({
                "ready": false,
                "detail": "optional plugin not configured (Xiaohongshu is not bundled)"
            }),
        },
    }
}

/// Return a JSON-serializable readiness report. Never includes secret values.
pub fn collect_doctor(config: &AppConfig) -> Value {
    let chrome = find_chrome(config);
    let chromedriver = find_chromedriver(config);
    let browser_ready = chrome.is_some() && chromedriver.is_some();
    let browser_detail = if browser_ready {
        "Chrome + chromedriver found"
    } else {
        "needs Chrome + chromedriver on PATH (or browser.chrome_binary / browser.chromedriver)"
    };
    let browsers = json!({
        "ready": browser_ready,
        "detail": browser_detail
    });
    let executable = env::current_exe()
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_else(|_| "unknown".to_string());
    json!({
        "runtime": {
            "name": "rust",
            "version": env!("CARGO_PKG_VERSION"),
            "executable": executable,
            "ok": true
        },
        "config": {
            "source": config.source_path.clone().unwrap_or_else(|| "(built-in defaults)".to_string()),
            "ok": true
        },
        "chrome": { "path": chrome, "found": chrome.is_some() },
        "chromedriver": { "path": chromedriver, "found": chromedriver.is_some() },
        "webdriver": { "protocol": "W3C WebDriver", "ok": true },
        "adapters": {
            "bing": browsers.clone(),
            "yahoo": browsers,
            "x": x_status(config),
            "xhs": xhs_status(config)
        }
    })
}

fn mark(ok: bool) -> &'static str {
    if ok {
        "OK"
    } else {
        "!!"
    }
}

/// Human-readable rendering of a [`collect_doctor`] report.
pub fn format_doctor(report: &Value) -> String {
    let mut lines = vec!["All_Crawler doctor".to_string(), String::new()];
    let runtime = &report["runtime"];
    lines.push(format!(
        "[{}] {:<16} {} {} ({})",
        mark(runtime["ok"].as_bool().unwrap_or(false)),
        "runtime",
        runtime["name"].as_str().unwrap_or("rust"),
        runtime["version"].as_str().unwrap_or(""),
        runtime["executable"].as_str().unwrap_or("unknown")
    ));
    let config = &report["config"];
    lines.push(format!(
        "[{}] {:<16} {}",
        mark(config["ok"].as_bool().unwrap_or(false)),
        "config",
        config["source"].as_str().unwrap_or("(built-in defaults)")
    ));
    let chrome = &report["chrome"];
    lines.push(format!(
        "[{}] {:<16} {}",
        mark(chrome["found"].as_bool().unwrap_or(false)),
        "chrome",
        chrome["path"].as_str().unwrap_or("not found")
    ));
    let driver = &report["chromedriver"];
    let driver_note = driver["path"]
        .as_str()
        .unwrap_or("not found on PATH (install chromedriver or set browser.chromedriver)");
    lines.push(format!(
        "[{}] {:<16} {}",
        mark(driver["found"].as_bool().unwrap_or(false)),
        "chromedriver",
        driver_note
    ));
    lines.push(format!(
        "[{}] {:<16} built-in W3C client ({})",
        mark(report["webdriver"]["ok"].as_bool().unwrap_or(false)),
        "webdriver",
        report["webdriver"]["protocol"]
            .as_str()
            .unwrap_or("W3C WebDriver")
    ));
    lines.push(String::new());
    lines.push("adapters:".to_string());
    if let Some(adapters) = report["adapters"].as_object() {
        for (name, info) in adapters {
            lines.push(format!(
                "  [{}] {:<6} {}",
                mark(info["ready"].as_bool().unwrap_or(false)),
                name,
                info["detail"].as_str().unwrap_or("")
            ));
        }
    }
    lines.join("\n")
}
