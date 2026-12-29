//! Stdio MCP server (JSON-RPC 2.0, MCP protocol `2024-11-05`).
//!
//! Tools: `list_adapters`, `search`, `batch_search`, `fetch_page`,
//! `show_config`, `doctor`. Secrets come from the environment / config file;
//! they are never hard-coded and never echoed in tool results.
//!
//! Transport: newline-delimited JSON or `Content-Length` framed JSON on
//! stdin/stdout. Notifications (messages without an `id` key) never receive a
//! reply. Replies are always `Content-Length` framed.

use std::io::{BufRead, BufReader, Write};

use serde_json::{json, Map, Value};

use crate::config::{public_view, AppConfig};
use crate::doctor::collect_doctor;
use crate::error::CrawlError;
use crate::models::{results_to_json, SearchQuery};
use crate::toolkit::{BatchOptions, Toolkit};
use crate::VERSION;

/// MCP protocol version announced by `initialize`.
pub const PROTOCOL_VERSION: &str = "2024-11-05";
/// Server name announced by `initialize`.
pub const SERVER_NAME: &str = "all-crawler";

/// Tool definitions returned by `tools/list`.
pub fn tool_definitions() -> Vec<Value> {
    vec![
        json!({
            "name": "list_adapters",
            "description": "List built-in adapters (bing, yahoo, x) and the optional xhs plugin slot.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false},
        }),
        json!({
            "name": "search",
            "description": "Search one platform. Use dry_run=true to inspect the planned request without a network call. Platform: bing, yahoo, x, or xhs. This toolkit never bypasses CAPTCHAs or anti-bot checks.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "platform": {"type": "string"},
                    "query": {"type": "string"},
                    "limit": {"type": "integer", "minimum": 1, "maximum": 1000, "default": 10},
                    "region": {"type": "string"},
                    "language": {"type": "string"},
                    "since": {"type": "string"},
                    "until": {"type": "string"},
                    "dry_run": {"type": "boolean", "default": false},
                    "follow_links": {"type": "boolean", "default": false},
                },
                "required": ["platform", "query"],
                "additionalProperties": false,
            },
        }),
        json!({
            "name": "batch_search",
            "description": "Run several queries against one platform in a single call (shared browser session when applicable). Each result carries metadata.query; limit_total caps the combined result count.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "platform": {"type": "string"},
                    "queries": {"type": "array", "items": {"type": "string"}, "minItems": 1},
                    "limit": {"type": "integer", "minimum": 1, "maximum": 1000, "default": 10},
                    "limit_total": {"type": "integer", "minimum": 1},
                    "region": {"type": "string"},
                    "language": {"type": "string"},
                    "since": {"type": "string"},
                    "until": {"type": "string"},
                    "dry_run": {"type": "boolean", "default": false},
                    "follow_links": {"type": "boolean", "default": false},
                },
                "required": ["platform", "queries"],
                "additionalProperties": false,
            },
        }),
        json!({
            "name": "fetch_page",
            "description": "Fetch one HTTP(S) page through a platform adapter and return its title and visible text. Supported by bing, yahoo, and a configured xhs plugin; x reporting has no page fetch.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "platform": {"type": "string"},
                    "url": {"type": "string"},
                },
                "required": ["platform", "url"],
                "additionalProperties": false,
            },
        }),
        json!({
            "name": "show_config",
            "description": "Show loaded configuration with secrets masked.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false},
        }),
        json!({
            "name": "doctor",
            "description": "Report Chrome/chromedriver and credential readiness (booleans only, no secrets).",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false},
        }),
    ]
}

fn content(text: String) -> Value {
    json!({"content": [{"type": "text", "text": text}]})
}

fn dump(payload: &Value) -> String {
    serde_json::to_string_pretty(payload).expect("JSON values always serialize")
}

fn ok(msg_id: Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": msg_id, "result": result})
}

fn error(msg_id: Value, code: i64, message: impl Into<String>) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": msg_id,
        "error": {"code": code, "message": message.into()},
    })
}

/// Python truthiness for JSON values (`bool(arguments.get(key))`).
fn json_truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(flag)) => *flag,
        Some(Value::Number(number)) => number.as_f64().map(|n| n != 0.0).unwrap_or(false),
        Some(Value::String(text)) => !text.is_empty(),
        Some(Value::Array(items)) => !items.is_empty(),
        Some(Value::Object(map)) => !map.is_empty(),
    }
}

fn py_string(value: &Value) -> String {
    match value {
        Value::Null => "None".to_string(),
        Value::Bool(true) => "True".to_string(),
        Value::Bool(false) => "False".to_string(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn optional_str(arguments: &Map<String, Value>, key: &str) -> Option<String> {
    match arguments.get(key) {
        None | Some(Value::Null) => None,
        Some(value) => {
            let text = py_string(value);
            let trimmed = text.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_string())
        }
    }
}

fn parse_integer(key: &str, value: Option<&Value>, default: i64) -> Result<i64, CrawlError> {
    let Some(value) = value else {
        return Ok(default);
    };
    match value {
        Value::Null => Ok(default),
        Value::String(text) if text.is_empty() => Ok(default),
        Value::Bool(_) => Err(CrawlError::query(format!("{key} must be an integer"))),
        Value::String(text) => text
            .trim()
            .parse::<i64>()
            .map_err(|_| CrawlError::query(format!("{key} must be an integer"))),
        Value::Number(number) => {
            if let Some(value) = number.as_i64() {
                return Ok(value);
            }
            if let Some(value) = number.as_u64() {
                if value <= i64::MAX as u64 {
                    return Ok(value as i64);
                }
                return Ok(i64::MAX);
            }
            let float = number.as_f64().unwrap_or(f64::NAN);
            if !float.is_finite() || float.fract() != 0.0 {
                return Err(CrawlError::query(format!("{key} must be an integer")));
            }
            if float > i64::MAX as f64 {
                Ok(i64::MAX)
            } else if float < i64::MIN as f64 {
                Ok(i64::MIN)
            } else {
                Ok(float as i64)
            }
        }
        _ => Err(CrawlError::query(format!("{key} must be an integer"))),
    }
}

fn int_argument(
    arguments: &Map<String, Value>,
    key: &str,
    default: i64,
) -> Result<i64, CrawlError> {
    parse_integer(key, arguments.get(key), default)
}

fn optional_int_argument(
    arguments: &Map<String, Value>,
    key: &str,
) -> Result<Option<i64>, CrawlError> {
    match arguments.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) if text.is_empty() => Ok(None),
        value => Ok(Some(parse_integer(key, value, 0)?)),
    }
}

/// MCP JSON-RPC request handler. Cloneable state lives in [`Toolkit`].
pub struct McpServer {
    pub toolkit: Toolkit,
}

impl McpServer {
    pub fn new(toolkit: Toolkit) -> Self {
        Self { toolkit }
    }

    /// Load configuration from `config_path` (or defaults / `./config.yaml`).
    pub fn from_path(config_path: Option<&str>) -> Result<Self, CrawlError> {
        Ok(Self::new(Toolkit::from_path(config_path)?))
    }

    pub fn from_config(config: AppConfig) -> Self {
        Self::new(Toolkit::new(config))
    }

    /// Handle one decoded JSON-RPC message. Returns `None` for notifications.
    pub fn handle(&self, message: &Value) -> Option<Value> {
        let Some(object) = message.as_object() else {
            return Some(error(
                Value::Null,
                -32600,
                "Invalid Request: expected a JSON object",
            ));
        };
        let has_id = object.contains_key("id");
        let msg_id = object.get("id").cloned().unwrap_or(Value::Null);
        let method = match object.get("method") {
            Some(Value::String(method)) => method.clone(),
            _ => {
                if !has_id {
                    return None;
                }
                return Some(error(
                    msg_id,
                    -32600,
                    "Invalid Request: method must be a string",
                ));
            }
        };
        if !has_id {
            return None;
        }
        match method.as_str() {
            "initialize" => Some(ok(
                msg_id,
                json!({
                    "protocolVersion": PROTOCOL_VERSION,
                    "capabilities": {"tools": {}},
                    "serverInfo": {"name": SERVER_NAME, "version": VERSION},
                }),
            )),
            "ping" => Some(ok(msg_id, json!({}))),
            "tools/list" => Some(ok(msg_id, json!({"tools": tool_definitions()}))),
            "tools/call" => {
                let Some(params) = object.get("params").and_then(Value::as_object) else {
                    return Some(error(
                        msg_id,
                        -32602,
                        "Invalid params: params must be an object",
                    ));
                };
                let empty = Map::new();
                let arguments = match params.get("arguments") {
                    None | Some(Value::Null) => &empty,
                    Some(Value::Object(map)) => map,
                    Some(_) => {
                        return Some(error(
                            msg_id,
                            -32602,
                            "Invalid params: arguments must be an object",
                        ));
                    }
                };
                let reply = match self.call_tool(params.get("name"), arguments) {
                    Ok(result) => ok(msg_id, result),
                    Err(err) => ok(
                        msg_id,
                        json!({
                            "content": [{"type": "text", "text": err.to_string()}],
                            "isError": true,
                        }),
                    ),
                };
                Some(reply)
            }
            other => Some(error(msg_id, -32601, format!("Method not found: {other}"))),
        }
    }

    /// Execute a tool and wrap its result as MCP content. Tool failures are
    /// returned as `Err(CrawlError)` and turned into `isError` responses.
    pub fn call_tool(
        &self,
        name: Option<&Value>,
        arguments: &Map<String, Value>,
    ) -> Result<Value, CrawlError> {
        let tool = name.and_then(Value::as_str);
        match tool {
            Some("list_adapters") => {
                let rows = Value::Array(self.toolkit.adapters());
                Ok(content(dump(&rows)))
            }
            Some("show_config") => Ok(content(dump(&public_view(&self.toolkit.config)))),
            Some("doctor") => Ok(content(dump(&collect_doctor(&self.toolkit.config)))),
            Some("search") => self.tool_search(arguments),
            Some("batch_search") => self.tool_batch_search(arguments),
            Some("fetch_page") => self.tool_fetch_page(arguments),
            _ => {
                let display = match name {
                    None | Some(Value::Null) => "None".to_string(),
                    Some(Value::String(text)) => text.clone(),
                    Some(other) => other.to_string(),
                };
                Err(CrawlError::query(format!("Unknown tool: {display}")))
            }
        }
    }

    fn tool_search(&self, arguments: &Map<String, Value>) -> Result<Value, CrawlError> {
        let platform = optional_str(arguments, "platform")
            .ok_or_else(|| CrawlError::query("platform is required"))?;
        let query_text = optional_str(arguments, "query")
            .ok_or_else(|| CrawlError::query("query is required"))?;
        let limit = int_argument(arguments, "limit", 10)?;
        let query = SearchQuery::new(query_text, limit)?
            .region(optional_str(arguments, "region").unwrap_or_default())
            .language(optional_str(arguments, "language").unwrap_or_default())
            .since(optional_str(arguments, "since").unwrap_or_default())
            .until(optional_str(arguments, "until").unwrap_or_default())
            .dry_run(json_truthy(arguments.get("dry_run")))
            .follow_links(json_truthy(arguments.get("follow_links")));
        let results = self.toolkit.search(&platform, &query)?;
        Ok(content(dump(&Value::Array(results_to_json(&results)))))
    }

    fn tool_batch_search(&self, arguments: &Map<String, Value>) -> Result<Value, CrawlError> {
        let platform = optional_str(arguments, "platform")
            .ok_or_else(|| CrawlError::query("platform is required"))?;
        let queries = match arguments.get("queries") {
            None | Some(Value::Null) => {
                return Err(CrawlError::query("queries is required"));
            }
            Some(Value::Array(items)) => {
                let mut queries = Vec::with_capacity(items.len());
                for (index, item) in items.iter().enumerate() {
                    match item {
                        Value::String(text) => queries.push(text.clone()),
                        _ => {
                            return Err(CrawlError::query(format!(
                                "queries[{index}] must be a string"
                            )));
                        }
                    }
                }
                queries
            }
            Some(_) => return Err(CrawlError::query("queries must be an array of strings")),
        };
        if queries.is_empty() {
            return Err(CrawlError::query("queries must contain at least one query"));
        }
        let options = BatchOptions {
            limit: int_argument(arguments, "limit", 10)?,
            limit_total: optional_int_argument(arguments, "limit_total")?,
            region: optional_str(arguments, "region"),
            language: optional_str(arguments, "language"),
            since: optional_str(arguments, "since"),
            until: optional_str(arguments, "until"),
            dry_run: json_truthy(arguments.get("dry_run")),
            follow_links: json_truthy(arguments.get("follow_links")),
        };
        let results = self.toolkit.batch_search(&platform, &queries, &options)?;
        Ok(content(dump(&Value::Array(results_to_json(&results)))))
    }

    fn tool_fetch_page(&self, arguments: &Map<String, Value>) -> Result<Value, CrawlError> {
        let platform = optional_str(arguments, "platform")
            .ok_or_else(|| CrawlError::query("platform is required"))?;
        let url =
            optional_str(arguments, "url").ok_or_else(|| CrawlError::query("url is required"))?;
        let page = self.toolkit.fetch(&platform, &url)?;
        Ok(content(dump(&page.to_json())))
    }
}

/// Maximum accepted `Content-Length` payload size (16 MiB).
pub const MAX_MESSAGE_BYTES: usize = 16 * 1024 * 1024;

fn parse_content_length(value: &str) -> Result<usize, String> {
    let length: isize = value
        .trim()
        .parse()
        .map_err(|_| "invalid Content-Length header".to_string())?;
    if length < 0 {
        return Err("negative Content-Length".to_string());
    }
    let length = length as usize;
    if length > MAX_MESSAGE_BYTES {
        return Err(format!(
            "Content-Length exceeds maximum of {MAX_MESSAGE_BYTES} bytes"
        ));
    }
    Ok(length)
}

/// Read one JSON-RPC message from `reader`.
///
/// Accepts newline-delimited JSON and `Content-Length` framed JSON (header
/// lines in any order). Returns `Ok(None)` at EOF and `Err(message)` for
/// malformed frames / JSON / oversized payloads.
pub fn read_message<R: BufRead>(reader: &mut R) -> Result<Option<Value>, String> {
    let mut raw_line: Vec<u8> = Vec::new();
    loop {
        raw_line.clear();
        let bytes = reader
            .read_until(b'\n', &mut raw_line)
            .map_err(|err| err.to_string())?;
        if bytes == 0 {
            return Ok(None);
        }
        let line = String::from_utf8_lossy(&raw_line);
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        // Newline-delimited JSON: one complete JSON value on a line.
        if trimmed.starts_with('{')
            || trimmed.starts_with('[')
            || trimmed.starts_with('"')
            || !trimmed.contains(':')
        {
            let value: Value = serde_json::from_str(trimmed).map_err(|err| err.to_string())?;
            return Ok(Some(value));
        }
        // Content-Length framed message: collect header lines in any order
        // until the blank separator line, then read exactly Content-Length bytes.
        let mut content_length: Option<usize> = None;
        let mut header = trimmed.to_string();
        loop {
            if let Some((name, value)) = header.split_once(':') {
                if name.trim().eq_ignore_ascii_case("content-length") {
                    if content_length.is_some() {
                        return Err("duplicate Content-Length header".to_string());
                    }
                    content_length = Some(parse_content_length(value)?);
                }
            }
            let mut sep = Vec::new();
            let read = reader
                .read_until(b'\n', &mut sep)
                .map_err(|err| err.to_string())?;
            if read == 0 {
                break;
            }
            let text = String::from_utf8_lossy(&sep);
            let next = text.trim();
            if next.is_empty() {
                break;
            }
            header.clear();
            header.push_str(next);
        }
        let Some(length) = content_length else {
            return Err("missing Content-Length header".to_string());
        };
        let mut body = vec![0u8; length];
        reader
            .read_exact(&mut body)
            .map_err(|_| "unexpected end of input reading message body".to_string())?;
        let text = String::from_utf8(body).map_err(|err| err.to_string())?;
        let value: Value = serde_json::from_str(&text).map_err(|err| err.to_string())?;
        return Ok(Some(value));
    }
}

/// Write one `Content-Length` framed JSON-RPC reply and flush.
pub fn write_message<W: Write>(payload: &Value, writer: &mut W) -> std::io::Result<()> {
    let raw = serde_json::to_vec(payload)
        .map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidData, err))?;
    write!(writer, "Content-Length: {}\r\n\r\n", raw.len())?;
    writer.write_all(&raw)?;
    writer.flush()
}

/// Run the MCP message loop over arbitrary reader/writer (used by tests).
pub fn run_stdio_with<R: BufRead, W: Write>(
    server: &McpServer,
    input: &mut R,
    output: &mut W,
) -> std::io::Result<()> {
    loop {
        match read_message(input) {
            Ok(None) => break,
            Ok(Some(message)) => {
                if let Some(reply) = server.handle(&message) {
                    write_message(&reply, output)?;
                }
            }
            Err(err) => {
                let reply = error(Value::Null, -32700, format!("Parse error: {err}"));
                write_message(&reply, output)?;
            }
        }
    }
    Ok(())
}

/// Start the stdio MCP server using the process stdin/stdout.
pub fn run_stdio(config_path: Option<&str>) -> Result<(), CrawlError> {
    let server = McpServer::from_path(config_path)?;
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut input = BufReader::new(stdin.lock());
    let mut output = stdout.lock();
    run_stdio_with(&server, &mut input, &mut output)
        .map_err(|err| CrawlError::fetch(format!("MCP stdio error: {err}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::config_from_mapping;
    use std::io::Cursor;

    fn config_from_json(value: &Value) -> AppConfig {
        let yaml: serde_yaml::Value = serde_yaml::from_str(&value.to_string()).unwrap();
        config_from_mapping(&yaml).unwrap()
    }

    fn server() -> McpServer {
        McpServer::from_config(config_from_json(&json!({})))
    }

    fn frame(payload: &Value) -> Vec<u8> {
        serde_json::to_vec(payload).unwrap()
    }

    fn call(server: &McpServer, name: &str, args: Value) -> Value {
        server
            .handle(&json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/call",
                "params": {"name": name, "arguments": args},
            }))
            .unwrap()
    }

    #[test]
    fn initialize_and_tool_listing() {
        let server = server();
        let init = server
            .handle(&json!({
                "jsonrpc": "2.0", "id": 1, "method": "initialize",
                "params": {"protocolVersion": PROTOCOL_VERSION, "capabilities": {},
                           "clientInfo": {"name": "test"}}
            }))
            .unwrap();
        assert_eq!(init["result"]["serverInfo"]["name"], "all-crawler");
        assert_eq!(init["result"]["serverInfo"]["version"], VERSION);
        assert_eq!(init["result"]["protocolVersion"], "2024-11-05");
        let listed = server
            .handle(&json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}}))
            .unwrap();
        let names: Vec<&str> = listed["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|tool| tool["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            vec![
                "list_adapters",
                "search",
                "batch_search",
                "fetch_page",
                "show_config",
                "doctor"
            ]
        );
    }

    #[test]
    fn search_and_batch_dry_run() {
        let server = server();
        let reply = call(
            &server,
            "search",
            json!({"platform": "yahoo", "query": "cats", "dry_run": true, "limit": 1}),
        );
        let text = reply["result"]["content"][0]["text"].as_str().unwrap();
        let parsed: Value = serde_json::from_str(text).unwrap();
        assert_eq!(parsed[0]["metadata"]["dry_run"], true);
        assert_eq!(parsed[0]["platform"], "yahoo");

        let reply = call(
            &server,
            "batch_search",
            json!({"platform": "bing", "queries": ["cats", "dogs"], "dry_run": true,
                   "limit": 1, "limit_total": 1}),
        );
        let parsed: Value =
            serde_json::from_str(reply["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        let items = parsed.as_array().unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["metadata"]["query"], "cats");

        let reply = call(
            &server,
            "batch_search",
            json!({"platform": "x", "queries": ["python"], "dry_run": true,
                   "limit": 3, "since": "2026-01-01", "until": "2026-01-31"}),
        );
        let parsed: Value =
            serde_json::from_str(reply["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(parsed[0]["metadata"]["query"], "python");
        assert_eq!(
            parsed[0]["metadata"]["params"]["start_time"],
            "2026-01-01T00:00:00Z"
        );
    }

    #[test]
    fn tool_argument_errors() {
        let server = server();
        let missing_platform = call(&server, "search", json!({"query": "cats"}));
        assert_eq!(missing_platform["result"]["isError"], true);
        assert!(missing_platform["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("platform is required"));
        let missing_query = call(&server, "search", json!({"platform": "bing"}));
        assert!(missing_query["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("query is required"));
        for (arguments, needle) in [
            (
                json!({"platform": "bing", "query": "q", "dry_run": true, "limit": "abc"}),
                "limit must be an integer",
            ),
            (
                json!({"platform": "bing", "query": "q", "dry_run": true, "limit": true}),
                "limit must be an integer",
            ),
            (
                json!({"platform": "bing", "query": "q", "dry_run": true, "limit": 1.5}),
                "limit must be an integer",
            ),
            (
                json!({"platform": "bing", "query": "q", "dry_run": true, "limit": 0}),
                "limit must be >= 1",
            ),
            (
                json!({"platform": "  ", "query": "q"}),
                "platform is required",
            ),
        ] {
            let reply = call(&server, "search", arguments);
            assert_eq!(reply["result"]["isError"], true);
            assert!(reply["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains(needle));
        }
        let bad_queries = call(
            &server,
            "batch_search",
            json!({"platform": "bing", "queries": []}),
        );
        assert!(bad_queries["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("at least one query"));
        let bad_element = call(
            &server,
            "batch_search",
            json!({"platform": "bing", "queries": [1]}),
        );
        assert!(bad_element["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("queries[0] must be a string"));
        let missing_url = call(&server, "fetch_page", json!({"platform": "bing"}));
        assert!(missing_url["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("url is required"));
        let unknown = call(&server, "nope", json!({}));
        assert!(unknown["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("Unknown tool: nope"));
    }

    #[test]
    fn full_search_options_and_string_limit() {
        let server = server();
        let reply = call(
            &server,
            "search",
            json!({"platform": "x", "query": "python", "limit": "3", "region": "US",
                   "language": "en", "since": "2026-01-01", "until": "2026-01-31",
                   "dry_run": true, "follow_links": false}),
        );
        let parsed: Value =
            serde_json::from_str(reply["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(parsed[0]["platform"], "x");
        assert_eq!(parsed[0]["metadata"]["params"]["query"], "python");
        assert_eq!(
            parsed[0]["metadata"]["params"]["start_time"],
            "2026-01-01T00:00:00Z"
        );
        assert_eq!(
            parsed[0]["metadata"]["params"]["end_time"],
            "2026-01-31T00:00:00Z"
        );
    }

    #[test]
    fn config_is_masked_and_doctor_has_no_python() {
        let cfg = config_from_json(&json!({"x": {"bearer_token": "super-secret-token-value"}}));
        let server = McpServer::from_config(cfg);
        let reply = call(&server, "show_config", json!({}));
        let text = reply["result"]["content"][0]["text"].as_str().unwrap();
        assert!(!text.contains("super-secret-token-value"));
        assert!(text.contains("***"));
        let reply = call(&server, "doctor", json!({}));
        let doctor: Value =
            serde_json::from_str(reply["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(doctor["runtime"]["ok"], true);
        assert!(doctor["adapters"]["x"].is_object());
        let listed = call(&server, "list_adapters", json!({}));
        let rows: Value =
            serde_json::from_str(listed["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(rows.as_array().unwrap().len(), 4);
    }

    #[test]
    fn notifications_and_invalid_requests() {
        let server = server();
        for method in [
            "notifications/initialized",
            "notifications/progress",
            "notifications/cancelled",
            "unknown/note",
        ] {
            assert!(server
                .handle(&json!({"jsonrpc": "2.0", "method": method, "params": {}}))
                .is_none());
        }
        assert!(server
            .handle(&json!({"jsonrpc": "2.0", "method": "tools/call", "params": {}}))
            .is_none());
        assert_eq!(
            server.handle(&json!(["not", "a", "mapping"])).unwrap()["error"]["code"],
            -32600
        );
        assert_eq!(
            server.handle(&json!({"jsonrpc": "2.0", "id": 1})).unwrap()["error"]["code"],
            -32600
        );
        assert_eq!(
            server
                .handle(&json!({"jsonrpc": "2.0", "id": 1, "method": 5}))
                .unwrap()["error"]["code"],
            -32600
        );
        assert_eq!(
            server
                .handle(&json!({"jsonrpc": "2.0", "id": 2, "method": "ping"}))
                .unwrap()["result"],
            json!({})
        );
        assert_eq!(
            server
                .handle(&json!({"jsonrpc": "2.0", "id": 9, "method": "nope", "params": {}}))
                .unwrap()["error"]["code"],
            -32601
        );
    }

    #[test]
    fn invalid_params_objects() {
        let server = server();
        let reply = server
            .handle(&json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": []}))
            .unwrap();
        assert_eq!(reply["error"]["code"], -32602);
        for bad in [json!([]), json!(""), json!(0), json!(false)] {
            let reply = server
                .handle(&json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                                "params": {"name": "search", "arguments": bad}}))
                .unwrap();
            assert_eq!(reply["error"]["code"], -32602);
        }
        let reply = server
            .handle(&json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {}}))
            .unwrap();
        assert_eq!(reply["result"]["isError"], true);
        assert!(reply["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("Unknown tool"));
        let reply = server
            .handle(&json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                            "params": {"name": "search", "arguments": {"platform": "bing"}}}))
            .unwrap();
        assert_eq!(reply["result"]["isError"], true);
    }

    #[test]
    fn live_error_becomes_tool_error() {
        let cfg = config_from_json(&json!({"x": {"mode": "api", "bearer_token": ""}}));
        let server = McpServer::from_config(cfg);
        let reply = call(
            &server,
            "search",
            json!({"platform": "x", "query": "python", "limit": 1}),
        );
        assert_eq!(reply["result"]["isError"], true);
        assert!(reply["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("BEARER"));
    }

    #[test]
    fn content_length_framing_roundtrip() {
        let payload = json!({"jsonrpc": "2.0", "id": 1, "method": "ping"});
        let mut buf = Vec::new();
        write_message(&payload, &mut buf).unwrap();
        let mut reader = Cursor::new(buf);
        assert_eq!(
            read_message(&mut reader).unwrap().unwrap()["method"],
            "ping"
        );
        assert!(read_message(&mut reader).unwrap().is_none());
        let mut out = Vec::new();
        write_message(
            &json!({"jsonrpc": "2.0", "id": 1, "result": {"text": "你好"}}),
            &mut out,
        )
        .unwrap();
        assert_eq!(
            read_message(&mut Cursor::new(out)).unwrap().unwrap()["result"]["text"],
            "你好"
        );
    }

    #[test]
    fn frames_and_stream_loop() {
        let server = server();
        let mut stream = Vec::new();
        let mut push_framed = |value: Value| {
            let raw = frame(&value);
            stream.extend_from_slice(format!("Content-Length: {}\r\n\r\n", raw.len()).as_bytes());
            stream.extend_from_slice(&raw);
        };
        push_framed(json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}));
        stream.extend_from_slice(b"\n\n");
        let ping = json!({"jsonrpc": "2.0", "id": 2, "method": "ping"});
        let raw = serde_json::to_vec(&ping).unwrap();
        stream.extend_from_slice(
            format!(
                "content-length: {}\r\nContent-Type: application/json\r\n\r\n",
                raw.len()
            )
            .as_bytes(),
        );
        stream.extend_from_slice(&raw);
        stream
            .extend_from_slice(b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n");
        stream.extend_from_slice(b"{not json\n");
        stream.extend_from_slice(b"[1, 2, 3]\n");
        let tools = json!({"jsonrpc": "2.0", "id": 3, "method": "tools/list"});
        let raw = serde_json::to_vec(&tools).unwrap();
        stream.extend_from_slice(format!("Content-Length: {}\r\n\r\n", raw.len()).as_bytes());
        stream.extend_from_slice(&raw);
        let mut reader = Cursor::new(stream);
        let mut output = Vec::new();
        run_stdio_with(&server, &mut reader, &mut output).unwrap();
        let mut replies = Vec::new();
        let mut cursor = Cursor::new(output);
        while let Some(value) = read_message(&mut cursor).unwrap() {
            replies.push(value);
        }
        let ids: Vec<Value> = replies.iter().map(|reply| reply["id"].clone()).collect();
        assert_eq!(
            ids,
            vec![json!(1), json!(2), Value::Null, Value::Null, json!(3)]
        );
        assert_eq!(replies[0]["result"]["serverInfo"]["name"], "all-crawler");
        assert_eq!(replies[1]["result"], json!({}));
        assert!(replies[2]["error"]["message"]
            .as_str()
            .unwrap()
            .contains("Parse error"));
        assert_eq!(replies[3]["error"]["code"], -32600);
        assert_eq!(replies[4]["result"]["tools"].as_array().unwrap().len(), 6);
    }

    #[test]
    fn read_message_bad_headers_and_blank_eof() {
        for bad in [
            b"Content-Length: nope\r\n\r\n{}".as_slice(),
            b"Content-Length: -5\r\n\r\n".as_slice(),
            b"Content-Length: 3\r\n\r\n{bad".as_slice(),
            b"{bad json\n".as_slice(),
        ] {
            assert!(read_message(&mut Cursor::new(bad.to_vec())).is_err());
        }
        assert!(read_message(&mut Cursor::new(Vec::new()))
            .unwrap()
            .is_none());
        assert!(read_message(&mut Cursor::new(b"\n\n".to_vec()))
            .unwrap()
            .is_none());
    }

    #[test]
    fn content_length_headers_any_order_and_size_cap() {
        let payload = json!({"jsonrpc": "2.0", "id": 7, "method": "ping"});
        let raw = serde_json::to_vec(&payload).unwrap();
        let framed = format!(
            "Content-Type: application/json\r\nX-Custom: yes\r\ncontent-length: {}\r\n\r\n{}",
            raw.len(),
            String::from_utf8(raw).unwrap()
        );
        let value = read_message(&mut Cursor::new(framed.into_bytes()))
            .unwrap()
            .unwrap();
        assert_eq!(value["id"], 7);
        let header_only = b"Content-Type: application/json\r\n\r\n{}".to_vec();
        let err = read_message(&mut Cursor::new(header_only)).unwrap_err();
        assert!(err.contains("missing Content-Length"));
        let duplicate = b"Content-Length: 2\r\nContent-Length: 2\r\n\r\n{}".to_vec();
        assert!(read_message(&mut Cursor::new(duplicate)).is_err());
        let oversized = format!("Content-Length: {}\r\n\r\n", MAX_MESSAGE_BYTES + 1);
        let err = read_message(&mut Cursor::new(oversized.into_bytes())).unwrap_err();
        assert!(err.contains("maximum"));
    }
}
