//! Result rendering and file output helpers.

use std::fs;
use std::path::{Path, PathBuf};

use csv::Terminator;
use serde_json::Value;

use crate::config::expand_tilde;
use crate::models::{PageContent, SearchResult};

/// Columns written by CSV output, in order.
pub const CSV_FIELDS: [&str; 6] = [
    "platform",
    "title",
    "url",
    "snippet",
    "author",
    "published_at",
];

fn expand_path(path: &str) -> PathBuf {
    expand_tilde(path)
}

/// Create `path` (expanding `~`) if needed and return the resolved directory.
pub fn ensure_output_dir(path: &str) -> std::io::Result<PathBuf> {
    let target = expand_path(path);
    fs::create_dir_all(&target)?;
    Ok(target)
}

/// Render results as CSV text (no BOM; CRLF line endings like Python's csv).
pub fn csv_text(results: &[SearchResult]) -> String {
    let mut writer = csv::WriterBuilder::new()
        .terminator(Terminator::CRLF)
        .from_writer(Vec::new());
    writer
        .write_record(CSV_FIELDS)
        .expect("writing to a Vec cannot fail");
    for item in results {
        writer
            .write_record([
                item.platform.as_str(),
                item.title.as_str(),
                item.url.as_str(),
                item.snippet.as_str(),
                item.author.as_deref().unwrap_or(""),
                item.published_at.as_deref().unwrap_or(""),
            ])
            .expect("writing to a Vec cannot fail");
    }
    let bytes = writer
        .into_inner()
        .expect("flushing a Vec writer cannot fail");
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Serialize results as pretty-printed JSON with a trailing newline.
pub fn json_text(results: &[SearchResult]) -> String {
    let payload: Vec<Value> = results.iter().map(SearchResult::to_json).collect();
    let mut text = serde_json::to_string_pretty(&payload).expect("SearchResult always serializes");
    text.push('\n');
    text
}

/// Serialize results as newline-delimited JSON (one compact object per line).
pub fn jsonl_text(results: &[SearchResult]) -> String {
    let mut text = String::new();
    for item in results {
        let line = serde_json::to_string(item).expect("SearchResult always serializes");
        text.push_str(&line);
        text.push('\n');
    }
    text
}

fn ensure_parent(target: &Path) -> std::io::Result<()> {
    if let Some(parent) = target.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    Ok(())
}

/// Write pretty JSON to `path`, creating parent directories as needed.
pub fn write_json(path: &str, results: &[SearchResult]) -> std::io::Result<PathBuf> {
    let target = expand_path(path);
    ensure_parent(&target)?;
    fs::write(&target, json_text(results))?;
    Ok(target)
}

/// Write UTF-8 BOM CSV to `path`, creating parent directories as needed.
pub fn write_csv(path: &str, results: &[SearchResult]) -> std::io::Result<PathBuf> {
    let target = expand_path(path);
    ensure_parent(&target)?;
    let mut bytes = Vec::with_capacity(3);
    bytes.extend_from_slice("\u{feff}".as_bytes());
    bytes.extend_from_slice(csv_text(results).as_bytes());
    fs::write(&target, bytes)?;
    Ok(target)
}

/// Write newline-delimited JSON to `path`, creating parent directories as needed.
pub fn write_jsonl(path: &str, results: &[SearchResult]) -> std::io::Result<PathBuf> {
    let target = expand_path(path);
    ensure_parent(&target)?;
    fs::write(&target, jsonl_text(results).as_bytes())?;
    Ok(target)
}

/// Write arbitrary text to `path`, creating parent directories as needed.
pub fn write_text(path: &str, text: &str) -> std::io::Result<PathBuf> {
    let target = expand_path(path);
    ensure_parent(&target)?;
    fs::write(&target, text.as_bytes())?;
    Ok(target)
}

/// Write one fetched page as pretty JSON to `path`.
pub fn write_page_json(path: &str, page: &PageContent) -> std::io::Result<PathBuf> {
    let mut text =
        serde_json::to_string_pretty(&page.to_json()).expect("PageContent always serializes");
    text.push('\n');
    write_text(path, &text)
}

/// Human-readable table (`limit` rows, title shortened to 80 chars).
pub fn render_table(results: &[SearchResult], limit: usize) -> String {
    if results.is_empty() || limit == 0 {
        return "(no results)".to_string();
    }
    let mut lines = Vec::new();
    for (index, item) in results.iter().take(limit).enumerate() {
        let title: String = item.title.replace('\n', " ").chars().take(80).collect();
        lines.push(format!(
            "{:>3}. [{}] {}\n      {}",
            index + 1,
            item.platform,
            title,
            item.url
        ));
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<SearchResult> {
        vec![
            SearchResult::new("bing", "A\nB", "https://example.com/a").snippet("s"),
            SearchResult::new("x", "T", "https://x.com/a/status/1")
                .author(Some("ada".into()))
                .published_at(Some("2026-01-01".into())),
        ]
    }

    #[test]
    fn renders_table_and_empty_marker() {
        let table = render_table(&sample(), 20);
        assert!(table.contains("  1. [bing] A B"));
        assert!(table.contains("      https://example.com/a"));
        assert_eq!(render_table(&[], 20), "(no results)");
        assert_eq!(render_table(&sample(), 0), "(no results)");
        let long = SearchResult::new("bing", "x".repeat(120), "https://example.com");
        let line = render_table(&[long], 20);
        let first = line.lines().next().unwrap();
        assert!(first.starts_with("  1. [bing] "));
        assert!(first.ends_with(&"x".repeat(80)));
        assert!(!first.ends_with(&"x".repeat(81)));
    }

    #[test]
    fn csv_json_and_jsonl_shapes() {
        let csv = csv_text(&sample());
        assert!(csv.starts_with("platform,title,url,snippet,author,published_at\r\n"));
        assert!(csv.contains("bing,\"A\nB\",https://example.com/a,s,,"));
        let json = json_text(&sample());
        assert!(json.ends_with("]\n"));
        let parsed: Value = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed[1]["author"], "ada");
        let lines: Vec<String> = jsonl_text(&sample()).lines().map(str::to_string).collect();
        assert_eq!(lines.len(), 2);
        assert!(jsonl_text(&[]).is_empty());
    }

    #[test]
    fn writes_files_with_parent_dirs_and_bom() {
        let dir = tempfile::tempdir().unwrap();
        let json_path = dir.path().join("nested/results.json");
        let written = write_json(json_path.to_str().unwrap(), &sample()).unwrap();
        assert_eq!(written, json_path);
        let body = fs::read_to_string(&written).unwrap();
        assert!(body.ends_with("]\n"));
        assert!(body.contains("\"platform\": \"bing\""));

        let csv_path = dir.path().join("out.csv");
        let written = write_csv(csv_path.to_str().unwrap(), &sample()).unwrap();
        let bytes = fs::read(&written).unwrap();
        assert!(bytes.starts_with(&[0xEF, 0xBB, 0xBF]));
        assert!(String::from_utf8_lossy(&bytes[3..]).starts_with("platform,title,url"));

        let jsonl_path = dir.path().join("out.jsonl");
        let written = write_jsonl(jsonl_path.to_str().unwrap(), &sample()).unwrap();
        let text = fs::read_to_string(&written).unwrap();
        assert_eq!(text.lines().count(), 2);
    }
}
