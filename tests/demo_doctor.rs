//! Offline demo fixtures and doctor diagnostics tests.

mod common;

use serde_json::json;

use all_crawler::demo::{all_demo_results, demo_results, DEMO_PLATFORMS};
use all_crawler::doctor::{collect_doctor, format_doctor};
use common::config_from;

#[test]
fn demo_results_for_each_platform() {
    let bing = demo_results("bing").unwrap();
    let yahoo = demo_results("yahoo").unwrap();
    let x = demo_results("x").unwrap();
    let urls: Vec<&str> = bing.iter().map(|item| item.url.as_str()).collect();
    assert_eq!(
        urls,
        vec!["https://example.com/apache", "https://example.org/notice"]
    );
    assert_eq!(yahoo.len(), 2);
    let sources: Vec<&str> = x
        .iter()
        .map(|item| item.metadata["source"].as_str().unwrap())
        .collect();
    assert_eq!(sources, vec!["api_v2", "cookie_graphql"]);
    assert_eq!(demo_results("twitter").unwrap().len(), x.len());
    assert_eq!(
        all_demo_results().unwrap(),
        bing.into_iter().chain(yahoo).chain(x).collect::<Vec<_>>()
    );
    assert_eq!(DEMO_PLATFORMS, ["bing", "yahoo", "x"]);
    let err = demo_results("google").unwrap_err();
    assert_eq!(err.kind(), "adapter");
    assert!(err.to_string().contains("Unknown demo platform"));
}

#[test]
fn demo_titles_and_urls() {
    let all = all_demo_results().unwrap();
    let urls: Vec<&str> = all.iter().map(|item| item.url.as_str()).collect();
    assert_eq!(
        urls,
        vec![
            "https://example.com/apache",
            "https://example.org/notice",
            "https://example.com/yahoo-one",
            "https://example.com/yahoo-two",
            "https://x.com/ada/status/123",
            "https://x.com/ada/status/999",
        ]
    );
    assert_eq!(all[0].title, "Apache License 2.0");
    assert_eq!(all[1].title, "NOTICE file howto");
    assert_eq!(all[2].title, "Yahoo result one");
    assert_eq!(all[4].snippet, "hello from the documented API");
    assert!(all[5].snippet.contains("graph hello"));
}

#[test]
fn doctor_report_never_leaks_secrets() {
    let dir = tempfile::tempdir().unwrap();
    let wrapper = dir.path().join("my_wrapper");
    std::fs::write(&wrapper, "#!/bin/sh\n").unwrap();
    let cfg = config_from(&format!(
        r#"
x:
  mode: cookie
  cookie: "auth_token=secret-cookie-value; ct0=csrf-secret-value"
  web_bearer: "Bearer super-secret-web-token"
xhs:
  plugin_command: ["{}", "--flag"]
"#,
        wrapper.display()
    ));
    let report = collect_doctor(&cfg);
    let blob = serde_json::to_string(&report).unwrap();
    for secret in [
        "secret-cookie-value",
        "csrf-secret-value",
        "super-secret-web-token",
    ] {
        assert!(!blob.contains(secret));
    }
    assert_eq!(report["adapters"]["x"]["ready"], true);
    assert!(report["adapters"]["x"]["detail"]
        .as_str()
        .unwrap()
        .contains("auth_token+ct0 cookies present"));
    assert_eq!(report["adapters"]["xhs"]["ready"], true);
    assert!(report["adapters"]["xhs"]["detail"]
        .as_str()
        .unwrap()
        .contains("my_wrapper"));
    assert_eq!(report["config"]["source"], "(built-in defaults)");
    assert_eq!(report["runtime"]["name"], "rust");
}

#[test]
fn doctor_reports_xhs_plugin_missing_and_refused() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("no-such-plugin");
    let cfg = config_from(&format!(
        "xhs:\n  plugin_command: [\"{}\"]\n",
        missing.display()
    ));
    let report = collect_doctor(&cfg);
    assert_eq!(report["adapters"]["xhs"]["ready"], false);
    assert!(report["adapters"]["xhs"]["detail"]
        .as_str()
        .unwrap()
        .contains("optional plugin command not found"));

    let marker = dir.path().join("static").join("xhs_xray.js");
    std::fs::create_dir_all(marker.parent().unwrap()).unwrap();
    std::fs::write(&marker, "// marker\n").unwrap();
    let cfg = config_from(&format!(
        "xhs:\n  enabled: true\n  plugin_path: \"{}\"\n  plugin_command: [\"/bin/sh\"]\n",
        dir.path().display()
    ));
    let report = collect_doctor(&cfg);
    assert_eq!(report["adapters"]["xhs"]["ready"], false);
    assert!(report["adapters"]["xhs"]["detail"]
        .as_str()
        .unwrap()
        .contains("Spider_XHS"));

    let cfg = config_from("xhs:\n  enabled: true\n");
    let report = collect_doctor(&cfg);
    assert_eq!(report["adapters"]["xhs"]["ready"], false);
    assert!(report["adapters"]["xhs"]["detail"]
        .as_str()
        .unwrap()
        .contains("optional plugin misconfigured"));
}

#[test]
fn doctor_states() {
    // Configured paths that do not exist -> found: false, adapters not ready.
    // Both lookups are pinned via config so PATH discoveries (e.g. chromedriver
    // on CI runners) cannot flip the result.
    let dir = tempfile::tempdir().unwrap();
    let cfg = config_from(&format!(
        "browser:\n  chrome_binary: \"{}\"\n  chromedriver: \"{}\"\nx:\n  mode: api\n  bearer_token: \"\"\n",
        dir.path().join("no-chrome").display(),
        dir.path().join("no-chromedriver").display()
    ));
    let report = collect_doctor(&cfg);
    assert_eq!(report["chrome"]["found"], false);
    assert_eq!(report["chromedriver"]["found"], false);
    assert_eq!(report["adapters"]["bing"]["ready"], false);
    assert_eq!(
        report["adapters"]["x"],
        json!({"ready": false, "detail": "api mode: bearer token missing"})
    );
    assert_eq!(report["adapters"]["xhs"]["ready"], false);
    let text = format_doctor(&report);
    assert!(text.contains("[!!] chrome"));
    assert!(text.contains("not found"));
    assert!(text.contains("optional plugin not configured"));
    assert!(text.contains("All_Crawler doctor"));
    assert!(text.contains("adapters:"));

    // Real files configured -> chrome/chromedriver found and bing ready.
    let chrome = dir.path().join("chrome");
    std::fs::write(&chrome, "#!/bin/sh\n").unwrap();
    let driver = dir.path().join("chromedriver");
    std::fs::write(&driver, "#!/bin/sh\n").unwrap();
    let cfg = config_from(&format!(
        "browser:\n  chrome_binary: \"{}\"\n  chromedriver: \"{}\"\nx:\n  mode: cookie\n  cookie: \"auth_token=a; ct0=b\"\n  web_bearer: \"\"\n",
        chrome.display(),
        driver.display()
    ));
    let report = collect_doctor(&cfg);
    assert_eq!(report["chrome"]["path"], chrome.display().to_string());
    assert_eq!(report["chromedriver"]["path"], driver.display().to_string());
    assert_eq!(report["adapters"]["bing"]["ready"], true);
    assert_eq!(report["adapters"]["x"]["ready"], false);
    assert!(report["adapters"]["x"]["detail"]
        .as_str()
        .unwrap()
        .contains("web bearer missing"));
    assert_eq!(report["webdriver"]["ok"], true);
    let text = format_doctor(&report);
    assert!(text.contains("[OK] chrome"));
    assert!(text.contains("[OK] chromedriver"));
}

#[test]
fn doctor_detects_mac_chrome_path_when_present() {
    // Only assert when the standard macOS Chrome exists on this machine.
    let app = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
    if std::path::Path::new(app).is_file() {
        let cfg = all_crawler::config::AppConfig::default();
        let report = collect_doctor(&cfg);
        assert_eq!(report["chrome"]["path"], app);
    }
}
