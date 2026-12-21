//! Xiaohongshu plugin slot tests: refusal guards and the JSON stdio protocol.

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use all_crawler::adapters::xhs::{looks_like_spider_xhs, resolve_plugin, XhsAdapter, PLUGIN_HELP};
use all_crawler::adapters::Adapter;
use all_crawler::models::{PageContent, SearchQuery, SearchResult};
use all_crawler::toolkit::Toolkit;
use common::{app_config, config_from};

#[cfg(unix)]
fn write_script(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, body).unwrap();
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn script_config(path: &Path) -> all_crawler::config::AppConfig {
    config_from(&format!(
        "xhs:\n  enabled: true\n  plugin_command: [\"{}\"]\n",
        path.display()
    ))
}

#[test]
fn xhs_dry_run_without_plugin() {
    let adapter = XhsAdapter::new(app_config());
    let query = SearchQuery::new("notes", 1).unwrap().dry_run(true);
    let results = adapter.search(&query, None).unwrap();
    assert_eq!(results[0].metadata["configured"], false);
    assert!(results[0].snippet.to_lowercase().contains("plugin"));
}

#[test]
fn xhs_live_without_plugin_raises() {
    let adapter = XhsAdapter::new(app_config());
    let err = adapter
        .search(&SearchQuery::new("notes", 1).unwrap(), None)
        .unwrap_err();
    assert_eq!(err.kind(), "plugin");
    assert!(err.to_string().contains("optional plugin"));
}

#[test]
fn refuses_spider_xhs_tree() {
    let dir = tempfile::tempdir().unwrap();
    let static_dir = dir.path().join("static");
    fs::create_dir(&static_dir).unwrap();
    fs::write(static_dir.join("xhs_xray.js"), "/* not shipped */\n").unwrap();
    assert!(looks_like_spider_xhs(dir.path()));
    let cfg = config_from(&format!(
        "xhs:\n  enabled: true\n  plugin_path: \"{}\"\n",
        dir.path().display()
    ));
    let err = XhsAdapter::new(cfg)
        .search(&SearchQuery::new("q", 1).unwrap(), None)
        .unwrap_err();
    assert_eq!(err.kind(), "plugin");
    assert!(err.to_string().contains("Spider_XHS"));
    assert!(PLUGIN_HELP.to_lowercase().contains("plugin"));
}

#[cfg(unix)]
#[test]
fn refuses_each_spider_xhs_marker() {
    for (folder, filename) in [
        ("static", "xhs_xray.js"),
        ("apis", "xhs_pc_apis.py"),
        ("xhs_utils", "xhs_util.py"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let marker_dir = dir.path().join(folder);
        fs::create_dir(&marker_dir).unwrap();
        fs::write(marker_dir.join(filename), "// nope\n").unwrap();
        let cfg = config_from(&format!(
            "xhs:\n  enabled: true\n  plugin_path: \"{}\"\n",
            dir.path().display()
        ));
        let err = resolve_plugin(&cfg).unwrap_err();
        assert!(
            err.to_string().contains("Spider_XHS"),
            "{folder}/{filename}"
        );
    }
}

#[cfg(unix)]
#[test]
fn working_plugin_search_and_fetch() {
    let dir = tempfile::tempdir().unwrap();
    let script = write_script(
        dir.path(),
        "search-plugin.sh",
        "#!/bin/sh\nread line\necho '{\"results\":[{\"platform\":\"xhs\",\"title\":\"note\",\"url\":\"https://www.xiaohongshu.com/note/1\",\"snippet\":\"s\"}]}'\n",
    );
    let cfg = script_config(&script);
    let adapter = XhsAdapter::new(cfg.clone());
    let results = adapter
        .search(&SearchQuery::new("topic", 1).unwrap(), None)
        .unwrap();
    assert_eq!(results[0].title, "note");
    assert_eq!(results[0].platform, "xhs");

    let fetch_script = write_script(
        dir.path(),
        "fetch-plugin.sh",
        "#!/bin/sh\nread line\necho '{\"page\":{\"url\":\"https://www.xiaohongshu.com/note/1\",\"title\":\"Note title\",\"text\":\"body text\"}}'\n",
    );
    let cfg = script_config(&fetch_script);
    let adapter = XhsAdapter::new(cfg);
    let page = adapter
        .fetch("https://www.xiaohongshu.com/note/1", None)
        .unwrap()
        .unwrap();
    assert_eq!(page.title, "Note title");
    assert_eq!(page.text, "body text");
}

#[cfg(unix)]
#[test]
fn plugin_errors_are_wrapped() {
    let dir = tempfile::tempdir().unwrap();

    // Missing executable -> clear plugin error.
    let cfg = script_config(&dir.path().join("missing-plugin.sh"));
    let err = XhsAdapter::new(cfg)
        .search(&SearchQuery::new("q", 1).unwrap(), None)
        .unwrap_err();
    assert!(err.to_string().contains("Could not start XHS plugin"));

    // No output at all.
    let script = write_script(dir.path(), "empty.sh", "#!/bin/sh\nread line\n");
    let cfg = script_config(&script);
    let err = XhsAdapter::new(cfg)
        .search(&SearchQuery::new("q", 1).unwrap(), None)
        .unwrap_err();
    assert!(err.to_string().contains("no output"));

    // Invalid JSON on stdout.
    let script = write_script(
        dir.path(),
        "bad-json.sh",
        "#!/bin/sh\nread line\necho 'not json'\n",
    );
    let cfg = script_config(&script);
    let err = XhsAdapter::new(cfg)
        .search(&SearchQuery::new("q", 1).unwrap(), None)
        .unwrap_err();
    assert!(err.to_string().contains("invalid JSON"));

    // Plugin-reported error field.
    let script = write_script(
        dir.path(),
        "error.sh",
        "#!/bin/sh\nread line\necho '{\"error\":\"boom\"}'\n",
    );
    let cfg = script_config(&script);
    let err = XhsAdapter::new(cfg)
        .search(&SearchQuery::new("q", 1).unwrap(), None)
        .unwrap_err();
    assert_eq!(err.to_string(), "boom");

    // Missing results array.
    let script = write_script(
        dir.path(),
        "no-results.sh",
        "#!/bin/sh\nread line\necho '{}'\n",
    );
    let cfg = script_config(&script);
    let err = XhsAdapter::new(cfg)
        .search(&SearchQuery::new("q", 1).unwrap(), None)
        .unwrap_err();
    assert!(err.to_string().contains("results"));

    // Invalid result item.
    let script = write_script(
        dir.path(),
        "bad-item.sh",
        "#!/bin/sh\nread line\necho '{\"results\":[{\"title\": 3}]}'\n",
    );
    let cfg = script_config(&script);
    let err = XhsAdapter::new(cfg)
        .search(&SearchQuery::new("q", 1).unwrap(), None)
        .unwrap_err();
    assert!(err.to_string().contains("index 0 is invalid"));
}

#[cfg(unix)]
#[test]
fn plugin_command_loaded_even_when_disabled_by_flag() {
    let dir = tempfile::tempdir().unwrap();
    let script = write_script(
        dir.path(),
        "disabled-plugin.sh",
        "#!/bin/sh\nread line\necho '{\"results\":[{\"platform\":\"xhs\",\"title\":\"x\",\"url\":\"https://example.com/x\"}]}'\n",
    );
    let cfg = config_from(&format!(
        "xhs:\n  enabled: false\n  plugin_command: [\"{}\"]\n",
        script.display()
    ));
    assert!(resolve_plugin(&cfg).unwrap().is_some());
    let results = Toolkit::new(cfg)
        .search("xhs", &SearchQuery::new("q", 1).unwrap())
        .unwrap();
    assert_eq!(results[0].title, "x");
}

#[test]
fn fetch_without_plugin_raises() {
    let adapter = XhsAdapter::new(app_config());
    let err = adapter
        .fetch("https://www.xiaohongshu.com/explore/1", None)
        .unwrap_err();
    assert_eq!(err.kind(), "plugin");
}

#[test]
fn injected_plugin_instance_search_and_fetch() {
    // Library users can drive the resolved plugin protocol directly.
    let cfg = config_from("xhs:\n  enabled: true\n  plugin_command: [\"ignored\"]\n");
    let plugin = resolve_plugin(&cfg).unwrap().unwrap();
    let err = plugin
        .search(&SearchQuery::new("q", 1).unwrap())
        .unwrap_err();
    assert!(err.to_string().contains("Could not start"));
    let _ = PageContent::new("https://example.com", "t", "b");
    let _ = SearchResult::new("xhs", "t", "https://example.com");
}

#[test]
fn toolkit_dry_run_reports_unconfigured_plugin() {
    let toolkit = Toolkit::new(app_config());
    let query = SearchQuery::new("notes", 1).unwrap().dry_run(true);
    let results = toolkit.search("xhs", &query).unwrap();
    assert_eq!(results[0].metadata["configured"], false);
    assert!(results[0].snippet.to_lowercase().contains("plugin"));
}

#[test]
fn plugin_help_mentions_environment_and_docs() {
    assert!(PLUGIN_HELP.contains("xhs.plugin_command"));
    assert!(PLUGIN_HELP.contains("ALL_CRAWLER_XHS_COOKIE"));
    assert!(PLUGIN_HELP.contains("docs/xhs-plugin.md"));
}

#[test]
fn resolve_plugin_without_any_setting_is_none() {
    assert!(resolve_plugin(&app_config()).unwrap().is_none());
}

#[cfg(unix)]
#[test]
fn plugin_cookie_is_passed_through_environment() {
    let dir = tempfile::tempdir().unwrap();
    let script = write_script(
        dir.path(),
        "cookie-echo.sh",
        "#!/bin/sh\nread line\necho \"{\\\"results\\\":[{\\\"platform\\\":\\\"xhs\\\",\\\"title\\\":\\\"cookie=$ALL_CRAWLER_XHS_COOKIE\\\",\\\"url\\\":\\\"https://example.com/1\\\"}]}\"\n",
    );
    let cfg = config_from(&format!(
        "xhs:\n  plugin_command: [\"{}\"]\n  cookie: \"web_session=abc\"\n",
        script.display()
    ));
    let plugin = resolve_plugin(&cfg).unwrap().unwrap();
    assert_eq!(plugin.cookie, "web_session=abc");
    let results = plugin.search(&SearchQuery::new("q", 1).unwrap()).unwrap();
    assert_eq!(results[0].title, "cookie=web_session=abc");
}
