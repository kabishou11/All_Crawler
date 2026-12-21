//! Reference implementation of the Xiaohongshu plugin protocol.
//!
//! All_Crawler never bundles a Xiaohongshu crawler. This example shows the
//! contract your own executable must speak: it reads one JSON request line on
//! stdin and writes one JSON response line on stdout.
//!
//! Build and point `xhs.plugin_command` at the binary:
//!
//! ```yaml
//! xhs:
//!   plugin_command: ["target/release/examples/xhs_local_plugin"]
//!   cookie: "${ALL_CRAWLER_XHS_COOKIE}"
//! ```
//!
//! Replace the stub bodies with your own account-backed implementation.

use std::io::{self, Read};

use serde_json::{json, Value};

fn main() {
    let mut input = String::new();
    if io::stdin().read_to_string(&mut input).is_err() {
        eprintln!("could not read the request from stdin");
        std::process::exit(1);
    }
    let request: Value = match serde_json::from_str(input.trim()) {
        Ok(value) => value,
        Err(err) => {
            respond(json!({"error": format!("invalid JSON request: {err}")}));
            std::process::exit(1);
        }
    };
    let response = match request.get("action").and_then(Value::as_str) {
        Some("search") => handle_search(&request),
        Some("fetch") => handle_fetch(&request),
        Some(other) => {
            json!({"error": format!("unsupported action {other:?}: expected 'search' or 'fetch'")})
        }
        None => json!({"error": "request is missing the 'action' field"}),
    };
    respond(response);
}

fn respond(response: Value) {
    println!(
        "{}",
        serde_json::to_string(&response).expect("plugin response always serializes")
    );
}

fn handle_search(request: &Value) -> Value {
    let query = request
        .pointer("/query/text")
        .and_then(Value::as_str)
        .unwrap_or("");
    if query.trim().is_empty() {
        return json!({"error": "query text is required"});
    }
    let limit = request
        .pointer("/query/limit")
        .and_then(Value::as_i64)
        .unwrap_or(10)
        .clamp(1, 1000);
    // Stub results: swap for a real, account-backed crawler of your own.
    json!({
        "results": (1..=limit).map(|index| {
            json!({
                "platform": "xhs",
                "title": format!("stub note {index} for {query:?}"),
                "url": format!("https://www.xiaohongshu.com/search_result?keyword={}", urlencode(query)),
                "snippet": "Replace this stub with your own crawler output. See docs/xhs-plugin.md.",
            })
        }).collect::<Vec<_>>(),
    })
}

fn handle_fetch(request: &Value) -> Value {
    let url = request.get("url").and_then(Value::as_str).unwrap_or("");
    if !url.starts_with("https://www.xiaohongshu.com/") {
        return json!({"error": "refusing non-xiaohongshu URL"});
    }
    // Stub page: swap for your own page fetcher.
    json!({
        "page": {
            "url": url,
            "title": "stub note title",
            "text": "Replace this stub with your own fetched page text. See docs/xhs-plugin.md.",
        }
    })
}

/// Minimal percent-encoding for a query keyword.
fn urlencode(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}
