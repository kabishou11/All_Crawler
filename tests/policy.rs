//! Policy guard tests: the repo must never ship XHS signature assets or
//! stealth/anti-detection code, and live tests must stay opt-in.

use std::fs;
use std::path::{Path, PathBuf};

const ROOT: &str = env!("CARGO_MANIFEST_DIR");
const SKIP_DIRS: &[&str] = &[
    ".git",
    "target",
    ".venv",
    "venv",
    "__pycache__",
    ".pytest_cache",
    ".ruff_cache",
    "build",
    "dist",
    "node_modules",
];

fn iter_files(root: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(name) = path.file_name().and_then(|name| name.to_str()) {
                if SKIP_DIRS.contains(&name) {
                    continue;
                }
            }
            iter_files(&path, out);
        } else if path.is_file() {
            out.push(path);
        }
    }
}

fn repo_files() -> Vec<PathBuf> {
    let mut files = Vec::new();
    iter_files(Path::new(ROOT), &mut files);
    files
}

#[test]
fn no_xhs_signature_assets() {
    let names: Vec<String> = repo_files()
        .iter()
        .filter_map(|path| path.file_name().and_then(|name| name.to_str()))
        .map(str::to_string)
        .collect();
    for forbidden in [
        "xhs_xray.js",
        "xhs_xray_pack1.js",
        "xhs_creator_sign.js",
        "xhs_creator_sign_other.js",
    ] {
        assert!(
            !names.iter().any(|name| name == forbidden),
            "forbidden XHS signature asset shipped: {forbidden}"
        );
    }
}

#[test]
fn no_stealth_scripts_in_sources() {
    // Only the shipped crate source is scanned (mirrors the old all_crawler/
    // scan); tests legitimately mention these strings while guarding them.
    let mut sources = Vec::new();
    iter_files(Path::new(ROOT).join("src").as_path(), &mut sources);
    for path in sources {
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        assert!(
            !text.contains("Object.defineProperty(navigator, 'webdriver'"),
            "stealth script found in {}",
            path.display()
        );
        assert!(
            !text.contains("execute_cdp_cmd"),
            "CDP stealth command found in {}",
            path.display()
        );
    }
}

#[test]
fn chrome_arguments_have_no_stealth_flags() {
    use all_crawler::browser::{chrome_arguments, DISALLOWED_STEALTH_FLAGS};
    use all_crawler::config::AppConfig;
    let blob = chrome_arguments(&AppConfig::default()).join(" ");
    for flag in DISALLOWED_STEALTH_FLAGS {
        assert!(!blob.contains(flag), "unexpected stealth flag {flag}");
    }
}

#[test]
fn live_marker_file_exists() {
    assert!(Path::new(ROOT).join("tests").join("live.rs").is_file());
}
