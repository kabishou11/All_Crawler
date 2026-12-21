//! Native Chrome automation through the W3C WebDriver protocol.
//!
//! One `chromedriver` process and one browser session are created per
//! [`ChromePageFetcher`] — there is no process-global driver. The toolkit never
//! sets flags that hide WebDriver or spoof browser fingerprints; a normal user
//! agent and polite delays are allowed.

use std::env;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::thread::sleep;
use std::time::{Duration, Instant};

use reqwest::blocking::Client;
use serde_json::{json, Value};

use crate::config::{expand_tilde, AppConfig};
use crate::error::CrawlError;
use crate::text::looks_like_challenge;
use crate::url_util::is_http_url;

/// Flags that hide WebDriver or spoof browser fingerprints. This toolkit does
/// not set them. Polite delays and a normal user-agent string are allowed.
pub const DISALLOWED_STEALTH_FLAGS: &[&str] = &[
    "--disable-blink-features=AutomationControlled",
    "excludeSwitches",
    "useAutomationExtension",
];

/// Anything that can load a page and return its HTML.
pub trait PageFetcher: Send + Sync {
    /// Load `url`, optionally waiting until one of `ready_css` appears.
    fn get(&self, url: &str, ready_css: Option<&[&str]>) -> Result<String, CrawlError>;
}

/// Chrome command-line arguments derived from the validated config.
///
/// Deliberately contains no stealth, anti-detection, or fingerprint-spoofing
/// flags. `--no-sandbox` is only added when the user opted into
/// `browser.no_sandbox: true`.
pub fn chrome_arguments(config: &AppConfig) -> Vec<String> {
    let browser = &config.browser;
    let mut args = Vec::new();
    if browser.headless {
        args.push("--headless=new".to_string());
    }
    args.push("--disable-gpu".to_string());
    if browser.no_sandbox {
        args.push("--no-sandbox".to_string());
        args.push("--disable-dev-shm-usage".to_string());
    }
    args.push(format!(
        "--window-size={},{}",
        browser.window_width, browser.window_height
    ));
    if !config.user_agent.is_empty() {
        args.push(format!("--user-agent={}", config.user_agent));
    }
    args
}

/// Resolve the Chrome binary path (configured value, or `None` to let Chrome
/// itself pick the default installation).
fn configured_chrome_binary(config: &AppConfig) -> Result<Option<PathBuf>, CrawlError> {
    let Some(configured) = config.browser.chrome_binary.as_deref() else {
        return Ok(None);
    };
    let path = expand_tilde(configured);
    if !path.is_file() {
        return Err(CrawlError::fetch(format!(
            "Configured browser.chrome_binary was not found: {}",
            path.display()
        )));
    }
    Ok(Some(path))
}

fn find_in_path(name: &str) -> Option<PathBuf> {
    let candidate = Path::new(name);
    if candidate.components().count() > 1 {
        return candidate.is_file().then(|| candidate.to_path_buf());
    }
    let paths = env::var_os("PATH")?;
    env::split_paths(&paths)
        .map(|dir| dir.join(name))
        .find(|path| path.is_file())
}

fn resolve_chromedriver(config: &AppConfig) -> Result<PathBuf, CrawlError> {
    if let Some(configured) = config.browser.chromedriver.as_deref() {
        let path = expand_tilde(configured);
        if !path.is_file() {
            return Err(CrawlError::fetch(format!(
                "Configured browser.chromedriver was not found: {}",
                path.display()
            )));
        }
        return Ok(path);
    }
    find_in_path("chromedriver").ok_or_else(|| {
        CrawlError::fetch(
            "Could not start Chrome. Install Chrome/Chromium and a matching chromedriver \
             on PATH, or set browser.chrome_binary / browser.chromedriver.",
        )
    })
}

fn free_local_port() -> Result<u16, CrawlError> {
    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|err| CrawlError::fetch(format!("Could not reserve a local port: {err}")))?;
    let port = listener
        .local_addr()
        .map_err(|err| CrawlError::fetch(format!("Could not read local port: {err}")))?
        .port();
    drop(listener);
    Ok(port)
}

fn webdriver_error(value: &Value, fallback: &str) -> String {
    value
        .pointer("/value/message")
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| {
            value
                .get("value")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .unwrap_or_else(|| fallback.to_string())
}

/// A live Chrome session driven through `chromedriver`.
pub struct ChromePageFetcher {
    config: AppConfig,
    client: Client,
    child: Child,
    port: u16,
    session_id: String,
}

impl ChromePageFetcher {
    /// Start `chromedriver`, wait for it to accept commands, and create a
    /// headless (by default) Chrome session.
    pub fn launch(config: &AppConfig) -> Result<Self, CrawlError> {
        let driver = resolve_chromedriver(config)?;
        let chrome_binary = configured_chrome_binary(config)?;
        let port = free_local_port()?;
        let child = Command::new(&driver)
            .arg(format!("--port={port}"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|err| {
                CrawlError::fetch(format!(
                    "Could not start Chrome. Failed to launch chromedriver {}: {err}",
                    driver.display()
                ))
            })?;
        let client = Client::builder()
            .timeout(Duration::from_secs(60))
            .build()
            .map_err(|err| {
                CrawlError::fetch(format!("Could not build WebDriver HTTP client: {err}"))
            })?;
        let mut fetcher = Self {
            config: config.clone(),
            client,
            child,
            port,
            session_id: String::new(),
        };
        fetcher.wait_until_ready()?;
        fetcher.create_session(chrome_binary.as_deref())?;
        Ok(fetcher)
    }

    fn base_url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    fn wait_until_ready(&mut self) -> Result<(), CrawlError> {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Ok(Some(status)) = self.child.try_wait() {
                return Err(CrawlError::fetch(format!(
                    "chromedriver exited before accepting connections ({status})"
                )));
            }
            if let Ok(response) = self
                .client
                .get(format!("{}/status", self.base_url()))
                .send()
            {
                if response.status().is_success() {
                    if let Ok(body) = response.json::<Value>() {
                        if body.pointer("/value/ready").and_then(Value::as_bool) == Some(true) {
                            return Ok(());
                        }
                    }
                }
            }
            if Instant::now() >= deadline {
                let _ = self.child.kill();
                let _ = self.child.wait();
                return Err(CrawlError::fetch(
                    "chromedriver did not become ready in time",
                ));
            }
            sleep(Duration::from_millis(100));
        }
    }

    fn create_session(&mut self, chrome_binary: Option<&Path>) -> Result<(), CrawlError> {
        let args = chrome_arguments(&self.config);
        let mut options = json!({ "args": args });
        if let Some(binary) = chrome_binary {
            options["binary"] = json!(binary.to_string_lossy());
        }
        let body = json!({
            "capabilities": {
                "alwaysMatch": {
                    "browserName": "chrome",
                    "goog:chromeOptions": options
                }
            }
        });
        let created = self.post("/session", &body)?;
        let session_id = created
            .pointer("/value/sessionId")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        if session_id.is_empty() {
            return Err(CrawlError::fetch(format!(
                "chromedriver did not return a session id: {}",
                webdriver_error(&created, "unknown error")
            )));
        }
        self.session_id = session_id;
        Ok(())
    }

    fn post(&self, path: &str, body: &Value) -> Result<Value, CrawlError> {
        let response = self
            .client
            .post(format!("{}{}", self.base_url(), path))
            .json(body)
            .send()
            .map_err(|err| CrawlError::fetch(format!("WebDriver request failed: {err}")))?;
        let status = response.status();
        let value = response.json::<Value>().unwrap_or_else(|_| json!({}));
        if !status.is_success() {
            return Err(CrawlError::fetch(format!(
                "WebDriver returned HTTP {}: {}",
                status.as_u16(),
                webdriver_error(&value, "unknown error")
            )));
        }
        Ok(value)
    }

    fn get_value(&self, path: &str) -> Result<Value, CrawlError> {
        let response = self
            .client
            .get(format!("{}{}", self.base_url(), path))
            .send()
            .map_err(|err| CrawlError::fetch(format!("WebDriver request failed: {err}")))?;
        let status = response.status();
        let value = response.json::<Value>().unwrap_or_else(|_| json!({}));
        if !status.is_success() {
            return Err(CrawlError::fetch(format!(
                "WebDriver returned HTTP {}: {}",
                status.as_u16(),
                webdriver_error(&value, "unknown error")
            )));
        }
        Ok(value)
    }

    fn element_present(&self, css: &str) -> Result<bool, CrawlError> {
        let path = format!("/session/{}/element", self.session_id);
        let response = self
            .client
            .post(format!("{}{}", self.base_url(), path))
            .json(&json!({ "using": "css selector", "value": css }))
            .send()
            .map_err(|err| CrawlError::fetch(format!("WebDriver request failed: {err}")))?;
        if response.status().is_success() {
            return Ok(true);
        }
        let status = response.status();
        let value = response.json::<Value>().unwrap_or_else(|_| json!({}));
        let error_code = value
            .pointer("/value/error")
            .and_then(Value::as_str)
            .unwrap_or("");
        if status.as_u16() == 404 || error_code == "no such element" {
            return Ok(false);
        }
        Err(CrawlError::fetch(format!(
            "WebDriver returned HTTP {}: {}",
            status.as_u16(),
            webdriver_error(&value, "unknown error")
        )))
    }

    fn wait_for(
        &self,
        timeout: Duration,
        mut predicate: impl FnMut() -> Result<bool, CrawlError>,
        timeout_message: &str,
    ) -> Result<(), CrawlError> {
        let deadline = Instant::now() + timeout;
        loop {
            if predicate()? {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(CrawlError::fetch(timeout_message.to_string()));
            }
            sleep(Duration::from_millis(150));
        }
    }
}

impl PageFetcher for ChromePageFetcher {
    fn get(&self, url: &str, ready_css: Option<&[&str]>) -> Result<String, CrawlError> {
        if !is_http_url(url) {
            return Err(CrawlError::fetch(format!(
                "Refusing to open non-http(s) URL: {url:?}"
            )));
        }
        let timeout = Duration::from_secs(self.config.browser.timeout_seconds);
        let navigate = format!("/session/{}/url", self.session_id);
        self.post(&navigate, &json!({ "url": url }))?;

        self.wait_for(
            timeout,
            || self.element_present("body"),
            "Timed out waiting for the page body.",
        )?;

        if let Some(selectors) = ready_css.filter(|list| !list.is_empty()) {
            let message = format!(
                "Timed out waiting for search results or a no-results marker ({}).",
                selectors.join(", ")
            );
            self.wait_for(
                timeout,
                || {
                    for css in selectors {
                        if self.element_present(css)? {
                            return Ok(true);
                        }
                    }
                    Ok(false)
                },
                &message,
            )?;
        }

        if self.config.request_delay_seconds > 0.0 {
            sleep(Duration::from_secs_f64(self.config.request_delay_seconds));
        }

        let source = self.get_value(&format!("/session/{}/source", self.session_id))?;
        let html = source
            .get("value")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let title_response = self.get_value(&format!("/session/{}/title", self.session_id))?;
        let title = title_response
            .get("value")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if looks_like_challenge(title, &html) {
            return Err(CrawlError::fetch(
                "The remote page asked for a human check. All_Crawler does not \
                 bypass that. Slow down, use fewer pages, run with browser.headless \
                 set to false and complete the check in the browser you control, \
                 or stop.",
            ));
        }
        Ok(html)
    }
}

impl Drop for ChromePageFetcher {
    fn drop(&mut self) {
        if !self.session_id.is_empty() {
            let url = format!("{}/session/{}", self.base_url(), self.session_id);
            let _ = self
                .client
                .delete(url)
                .timeout(Duration::from_secs(2))
                .send();
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Return an injected fetcher, or launch one Chrome session for real fetches.
pub fn open_fetcher(
    config: &AppConfig,
    override_fetcher: Option<Arc<dyn PageFetcher>>,
) -> Result<Arc<dyn PageFetcher>, CrawlError> {
    if let Some(fetcher) = override_fetcher {
        return Ok(fetcher);
    }
    Ok(Arc::new(ChromePageFetcher::launch(config)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::config_from_yaml;

    #[test]
    fn chrome_arguments_defaults_have_no_stealth_flags() {
        let cfg = AppConfig::default();
        let args = chrome_arguments(&cfg);
        assert!(args.contains(&"--headless=new".to_string()));
        assert!(args.contains(&"--disable-gpu".to_string()));
        assert!(args.contains(&"--window-size=1280,720".to_string()));
        assert!(args.iter().any(|arg| arg.starts_with("--user-agent=")));
        assert!(!args.iter().any(|arg| arg == "--no-sandbox"));
        let blob = args.join(" ");
        for flag in [
            "--disable-blink-features=AutomationControlled",
            "excludeSwitches",
            "useAutomationExtension",
        ] {
            assert!(!blob.contains(flag), "unexpected stealth flag {flag}");
        }
    }

    #[test]
    fn chrome_arguments_visible_and_no_sandbox_opt_in() {
        let mut cfg = config_from_yaml(
            "browser:\n  headless: false\n  no_sandbox: true\n  window_width: 800\n  window_height: 600\n",
        )
        .unwrap();
        cfg.user_agent = String::new();
        let args = chrome_arguments(&cfg);
        assert!(!args.contains(&"--headless=new".to_string()));
        assert!(args.contains(&"--no-sandbox".to_string()));
        assert!(args.contains(&"--disable-dev-shm-usage".to_string()));
        assert!(args.contains(&"--window-size=800,600".to_string()));
        assert!(!args.iter().any(|arg| arg.starts_with("--user-agent=")));
    }

    #[test]
    fn missing_chromedriver_is_a_clear_fetch_error() {
        let cfg = config_from_yaml("browser:\n  chromedriver: /definitely/missing/chromedriver\n")
            .unwrap();
        let err = ChromePageFetcher::launch(&cfg).err().unwrap();
        assert_eq!(err.kind(), "fetch");
        assert!(err.to_string().contains("chromedriver"));
    }
}
