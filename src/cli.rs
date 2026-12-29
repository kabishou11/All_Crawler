//! Command line interface.
//!
//! Exit codes:
//!
//! * `0` — success (including `--help`, `--version`, and no subcommand)
//! * `1` — runtime failure (network, auth, adapter, plugin, output I/O)
//! * `2` — usage or configuration error (bad arguments, invalid query, bad config)

use std::fs;
use std::io::Write;

use clap::{CommandFactory, Parser, Subcommand, ValueEnum};
use serde_json::Value;

use crate::config::{expand_tilde, public_view};
use crate::demo::{all_demo_results, demo_results};
use crate::doctor::{collect_doctor, format_doctor};
use crate::error::CrawlError;
use crate::models::{PageContent, SearchQuery, SearchResult};
use crate::output::{
    csv_text, json_text, jsonl_text, render_table, write_csv, write_json, write_jsonl,
    write_page_json, write_text,
};
use crate::toolkit::{BatchOptions, Toolkit};
use crate::VERSION;

pub const EXIT_OK: i32 = 0;
pub const EXIT_ERROR: i32 = 1;
pub const EXIT_USAGE: i32 = 2;

const HELP_ABOUT: &str =
    "Search Bing, Yahoo, and authenticated X. Xiaohongshu is an optional plugin. \
Use --dry-run to print planned requests without touching the network. \
A learning-oriented toolkit; it never bypasses CAPTCHAs or anti-bot systems.";
const CONFIG_HELP: &str = "Path to YAML config (default: ./config.yaml if present)";

/// Starter config written by `all-crawler init`.
pub const STARTER_CONFIG: &str = include_str!("../config.example.yaml");

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum OutputFormat {
    Table,
    Json,
    Csv,
    Jsonl,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum FetchFormat {
    Table,
    Json,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum DemoPlatform {
    Bing,
    Yahoo,
    X,
    All,
}

impl DemoPlatform {
    fn as_str(self) -> &'static str {
        match self {
            DemoPlatform::Bing => "bing",
            DemoPlatform::Yahoo => "yahoo",
            DemoPlatform::X => "x",
            DemoPlatform::All => "all",
        }
    }
}

#[derive(Debug, Parser)]
#[command(name = "all-crawler", about = HELP_ABOUT, disable_version_flag = true)]
struct Cli {
    #[arg(long, global = true, value_name = "PATH", help = CONFIG_HELP)]
    config: Option<String>,
    #[arg(
        long = "version",
        global = true,
        help = "Print the crate version and exit"
    )]
    print_version: bool,
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// List built-in and optional adapters
    #[command(name = "adapters")]
    Adapters(AdaptersArgs),
    /// Run a search
    #[command(name = "search")]
    Search(SearchArgs),
    /// Run several queries against one platform in a single browser session
    #[command(name = "batch")]
    Batch(BatchArgs),
    /// Fetch one page and extract its title and visible text
    #[command(name = "fetch")]
    Fetch(FetchArgs),
    /// Show loaded config with secrets masked
    #[command(name = "config")]
    Config(ConfigArgs),
    /// Check Chrome, chromedriver, config, and credential readiness
    #[command(name = "doctor")]
    Doctor(DoctorArgs),
    /// Offline parser demo from bundled fixtures (no network, no Chrome)
    #[command(name = "demo")]
    Demo(DemoArgs),
    /// Write a commented starter config.yaml
    #[command(name = "init")]
    Init(InitArgs),
    /// Start the stdio MCP server
    #[command(name = "mcp")]
    Mcp,
}

#[derive(Debug, clap::Args)]
struct AdaptersArgs {
    #[arg(long = "json", help = "Print adapter metadata as JSON")]
    json: bool,
}

#[derive(Debug, clap::Args)]
struct SearchArgs {
    #[arg(help = "bing | yahoo | x | xhs")]
    platform: String,
    #[arg(help = "Search text")]
    query: String,
    #[arg(
        long,
        default_value_t = 10,
        allow_hyphen_values = true,
        help = "Maximum results (1-1000, default 10)"
    )]
    limit: i64,
    #[arg(
        long,
        value_name = "REGION",
        help = "Region code (Bing cc / Yahoo region)"
    )]
    region: Option<String>,
    #[arg(
        long,
        value_name = "LANG",
        help = "Yahoo language code (vl=lang_<code>)"
    )]
    language: Option<String>,
    #[arg(
        long,
        value_name = "DATE",
        help = "Start bound: YYYYMMDD (Bing daterange) or YYYY-MM-DD / ISO-8601 (X API start_time)"
    )]
    since: Option<String>,
    #[arg(
        long,
        value_name = "DATE",
        help = "End bound: YYYYMMDD (Bing daterange) or YYYY-MM-DD / ISO-8601 (X API end_time)"
    )]
    until: Option<String>,
    #[arg(long, help = "Print planned requests; no network calls")]
    dry_run: bool,
    #[arg(long, help = "Also fetch each result page for title/snippet")]
    follow_links: bool,
    #[arg(
        long,
        value_enum,
        help = "Output format (default: table when printing)"
    )]
    format: Option<OutputFormat>,
    #[arg(
        long,
        value_name = "PATH",
        help = "Write JSON, JSONL, or CSV to this path"
    )]
    out: Option<String>,
}

#[derive(Debug, clap::Args)]
struct BatchArgs {
    #[arg(help = "bing | yahoo | x | xhs")]
    platform: String,
    #[arg(value_name = "QUERY", num_args = 0.., help = "One or more search texts")]
    queries: Vec<String>,
    #[arg(
        long = "queries-file",
        value_name = "PATH",
        help = "Read one query per line (blank lines and # comments are skipped)"
    )]
    queries_file: Option<String>,
    #[arg(
        long,
        default_value_t = 10,
        allow_hyphen_values = true,
        help = "Maximum results per query (1-1000, default 10)"
    )]
    limit: i64,
    #[arg(
        long = "limit-total",
        value_name = "N",
        allow_hyphen_values = true,
        help = "Cap the combined number of results across all queries"
    )]
    limit_total: Option<i64>,
    #[arg(
        long,
        value_name = "REGION",
        help = "Region code (Bing cc / Yahoo region)"
    )]
    region: Option<String>,
    #[arg(
        long,
        value_name = "LANG",
        help = "Yahoo language code (vl=lang_<code>)"
    )]
    language: Option<String>,
    #[arg(
        long,
        value_name = "DATE",
        help = "Start bound: YYYYMMDD (Bing daterange) or YYYY-MM-DD / ISO-8601 (X API start_time)"
    )]
    since: Option<String>,
    #[arg(
        long,
        value_name = "DATE",
        help = "End bound: YYYYMMDD (Bing daterange) or YYYY-MM-DD / ISO-8601 (X API end_time)"
    )]
    until: Option<String>,
    #[arg(long, help = "Print planned requests; no network calls")]
    dry_run: bool,
    #[arg(long, help = "Also fetch each result page for title/snippet")]
    follow_links: bool,
    #[arg(
        long,
        value_enum,
        help = "Output format (default: table when printing)"
    )]
    format: Option<OutputFormat>,
    #[arg(
        long,
        value_name = "PATH",
        help = "Write JSON, JSONL, or CSV to this path"
    )]
    out: Option<String>,
}

#[derive(Debug, clap::Args)]
struct FetchArgs {
    #[arg(help = "bing | yahoo | xhs (x reports via search, not fetch)")]
    platform: String,
    #[arg(help = "HTTP(S) URL to fetch")]
    url: String,
    #[arg(long, value_enum, default_value = "table", help = "Output format")]
    format: FetchFormat,
    #[arg(long, value_name = "PATH", help = "Write the page to this path")]
    out: Option<String>,
}

#[derive(Debug, clap::Args)]
struct ConfigArgs {
    #[arg(long = "json", help = "Print JSON instead of a flat table")]
    json: bool,
}

#[derive(Debug, clap::Args)]
struct DoctorArgs {
    #[arg(long = "json", help = "Print the report as JSON")]
    json: bool,
}

#[derive(Debug, clap::Args)]
struct DemoArgs {
    #[arg(long, value_enum, default_value = "all", help = "Fixture set to parse")]
    platform: DemoPlatform,
    #[arg(
        long,
        default_value_t = 10,
        allow_hyphen_values = true,
        help = "Maximum rows to print"
    )]
    limit: i64,
    #[arg(
        long,
        value_enum,
        help = "Output format (default: table when printing)"
    )]
    format: Option<OutputFormat>,
}

#[derive(Debug, clap::Args)]
struct InitArgs {
    #[arg(
        long,
        value_name = "PATH",
        default_value = "config.yaml",
        help = "Where to write the starter config"
    )]
    path: String,
    #[arg(long, help = "Overwrite an existing file")]
    force: bool,
}

fn print_error(err: &mut dyn Write, message: &str, code: i32) -> i32 {
    let _ = writeln!(err, "error: {message}");
    code
}

fn print_crawl_error(err: &mut dyn Write, error: &CrawlError) -> i32 {
    print_error(err, &error.to_string(), error.exit_code())
}

fn load_toolkit(config_path: Option<&str>, err: &mut dyn Write) -> Result<Toolkit, i32> {
    Toolkit::from_path(config_path).map_err(|error| print_crawl_error(err, &error))
}

fn build_query(args: &SearchArgs) -> Result<SearchQuery, CrawlError> {
    SearchQuery::new(args.query.clone(), args.limit).map(|query| {
        query
            .region(args.region.clone().unwrap_or_default())
            .language(args.language.clone().unwrap_or_default())
            .since(args.since.clone().unwrap_or_default())
            .until(args.until.clone().unwrap_or_default())
            .dry_run(args.dry_run)
            .follow_links(args.follow_links)
    })
}

fn emit_results(
    results: &[SearchResult],
    format: Option<OutputFormat>,
    out_path: Option<&str>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let format = format.unwrap_or(OutputFormat::Table);
    if let Some(path) = out_path {
        let lower = path.to_lowercase();
        // An explicit json/csv/jsonl --format always wins over the --out suffix.
        // Without one (or with `--format table`) the suffix selects CSV/JSONL,
        // defaulting to JSON.
        let chosen = match format {
            OutputFormat::Csv => OutputFormat::Csv,
            OutputFormat::Json => OutputFormat::Json,
            OutputFormat::Jsonl => OutputFormat::Jsonl,
            OutputFormat::Table if lower.ends_with(".csv") => OutputFormat::Csv,
            OutputFormat::Table if lower.ends_with(".jsonl") => OutputFormat::Jsonl,
            OutputFormat::Table => OutputFormat::Json,
        };
        let written = match chosen {
            OutputFormat::Csv => write_csv(path, results),
            OutputFormat::Jsonl => write_jsonl(path, results),
            _ => write_json(path, results),
        };
        return match written {
            Ok(target) => {
                let _ = writeln!(out, "{}", target.display());
                EXIT_OK
            }
            Err(io_err) => print_error(
                err,
                &format!("could not write {path}: {io_err}"),
                EXIT_ERROR,
            ),
        };
    }
    match format {
        OutputFormat::Table => {
            let _ = writeln!(out, "{}", render_table(results, 20));
        }
        OutputFormat::Json => {
            let _ = write!(out, "{}", json_text(results));
        }
        OutputFormat::Csv => {
            let _ = write!(out, "{}", csv_text(results));
        }
        OutputFormat::Jsonl => {
            let _ = write!(out, "{}", jsonl_text(results));
        }
    }
    EXIT_OK
}

fn format_page(page: &PageContent) -> String {
    format!("Title: {}\nURL: {}\n\n{}", page.title, page.url, page.text)
}

fn flatten_view(view: &Value, prefix: &str, rows: &mut Vec<(String, Value)>) {
    if let Some(object) = view.as_object() {
        for (key, value) in object {
            let name = format!("{prefix}{key}");
            if value.is_object() {
                flatten_view(value, &format!("{name}."), rows);
            } else {
                rows.push((name, value.clone()));
            }
        }
    }
}

fn display_value(value: &Value) -> String {
    match value {
        Value::Null => "-".to_string(),
        Value::Bool(true) => "true".to_string(),
        Value::Bool(false) => "false".to_string(),
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        other => serde_json::to_string(other).unwrap_or_default(),
    }
}

fn read_queries_file(path: &str) -> std::io::Result<Vec<String>> {
    let resolved = expand_tilde(path);
    let content = fs::read_to_string(resolved)?;
    let content = content.strip_prefix('\u{feff}').unwrap_or(&content);
    Ok(content
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_string)
        .collect())
}

fn dispatch(cli: Cli, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let config_path = cli.config.as_deref();
    let Some(command) = cli.command else {
        let mut command = Cli::command();
        let help = command.render_help();
        let _ = write!(out, "{help}");
        return EXIT_OK;
    };

    match command {
        Commands::Demo(args) => {
            if args.limit < 1 {
                return print_error(err, "--limit must be >= 1", EXIT_USAGE);
            }
            let results = match args.platform {
                DemoPlatform::All => all_demo_results(),
                other => demo_results(other.as_str()),
            };
            let results = match results {
                Ok(results) => results,
                Err(error) => return print_crawl_error(err, &error),
            };
            let take = (args.limit as usize).min(results.len());
            emit_results(&results[..take], args.format, None, out, err)
        }
        Commands::Mcp => match crate::mcp::run_stdio(config_path) {
            Ok(()) => EXIT_OK,
            Err(error) => print_crawl_error(err, &error),
        },
        Commands::Init(args) => {
            let target = expand_tilde(&args.path);
            if target.exists() && !args.force {
                return print_error(
                    err,
                    &format!(
                        "config file already exists: {} (use --force to overwrite)",
                        target.display()
                    ),
                    EXIT_USAGE,
                );
            }
            if let Some(parent) = target.parent() {
                if !parent.as_os_str().is_empty() {
                    if let Err(io_err) = fs::create_dir_all(parent) {
                        return print_error(
                            err,
                            &format!("could not create {}: {io_err}", parent.display()),
                            EXIT_ERROR,
                        );
                    }
                }
            }
            match fs::write(&target, STARTER_CONFIG) {
                Ok(()) => {
                    let _ = writeln!(out, "{}", target.display());
                    EXIT_OK
                }
                Err(io_err) => print_error(
                    err,
                    &format!("could not write {}: {io_err}", target.display()),
                    EXIT_ERROR,
                ),
            }
        }
        Commands::Adapters(args) => {
            let toolkit = match load_toolkit(config_path, err) {
                Ok(toolkit) => toolkit,
                Err(code) => return code,
            };
            let rows: Vec<Value> = toolkit.adapters();
            if args.json {
                let payload = Value::Array(rows);
                let _ = writeln!(
                    out,
                    "{}",
                    serde_json::to_string_pretty(&payload).unwrap_or_default()
                );
            } else {
                for row in rows {
                    let name = row["name"].as_str().unwrap_or("");
                    let status = row["status"].as_str().unwrap_or("");
                    let notes = row["notes"].as_str().unwrap_or("");
                    let _ = writeln!(out, "{name:<10} {status:<18} {notes}");
                }
            }
            EXIT_OK
        }
        Commands::Config(args) => {
            let toolkit = match load_toolkit(config_path, err) {
                Ok(toolkit) => toolkit,
                Err(code) => return code,
            };
            let view = public_view(&toolkit.config);
            if args.json {
                let _ = writeln!(
                    out,
                    "{}",
                    serde_json::to_string_pretty(&view).unwrap_or_default()
                );
            } else {
                let mut rows = Vec::new();
                flatten_view(&view, "", &mut rows);
                for (key, value) in rows {
                    let _ = writeln!(out, "{key:<38} {}", display_value(&value));
                }
            }
            EXIT_OK
        }
        Commands::Doctor(args) => {
            let toolkit = match load_toolkit(config_path, err) {
                Ok(toolkit) => toolkit,
                Err(code) => return code,
            };
            let report = collect_doctor(&toolkit.config);
            if args.json {
                let _ = writeln!(
                    out,
                    "{}",
                    serde_json::to_string_pretty(&report).unwrap_or_default()
                );
            } else {
                let _ = writeln!(out, "{}", format_doctor(&report));
            }
            EXIT_OK
        }
        Commands::Search(args) => {
            let toolkit = match load_toolkit(config_path, err) {
                Ok(toolkit) => toolkit,
                Err(code) => return code,
            };
            let query = match build_query(&args) {
                Ok(query) => query,
                Err(error) => return print_crawl_error(err, &error),
            };
            let results = match toolkit.search(&args.platform, &query) {
                Ok(results) => results,
                Err(error) => return print_crawl_error(err, &error),
            };
            emit_results(&results, args.format, args.out.as_deref(), out, err)
        }
        Commands::Batch(args) => {
            let toolkit = match load_toolkit(config_path, err) {
                Ok(toolkit) => toolkit,
                Err(code) => return code,
            };
            let mut queries = args.queries;
            if let Some(path) = args.queries_file.as_deref() {
                match read_queries_file(path) {
                    Ok(extra) => queries.extend(extra),
                    Err(io_err) => {
                        return print_error(
                            err,
                            &format!("could not read queries file {path}: {io_err}"),
                            EXIT_USAGE,
                        );
                    }
                }
            }
            let options = BatchOptions {
                limit: args.limit,
                limit_total: args.limit_total,
                region: args.region,
                language: args.language,
                since: args.since,
                until: args.until,
                dry_run: args.dry_run,
                follow_links: args.follow_links,
            };
            let results = match toolkit.batch_search(&args.platform, &queries, &options) {
                Ok(results) => results,
                Err(error) => return print_crawl_error(err, &error),
            };
            emit_results(&results, args.format, args.out.as_deref(), out, err)
        }
        Commands::Fetch(args) => {
            let toolkit = match load_toolkit(config_path, err) {
                Ok(toolkit) => toolkit,
                Err(code) => return code,
            };
            let page = match toolkit.fetch(&args.platform, &args.url) {
                Ok(page) => page,
                Err(error) => return print_crawl_error(err, &error),
            };
            if let Some(path) = args.out.as_deref() {
                let written = match args.format {
                    FetchFormat::Json => write_page_json(path, &page),
                    FetchFormat::Table => write_text(path, &format!("{}\n", format_page(&page))),
                };
                return match written {
                    Ok(target) => {
                        let _ = writeln!(out, "{}", target.display());
                        EXIT_OK
                    }
                    Err(io_err) => print_error(
                        err,
                        &format!("could not write {path}: {io_err}"),
                        EXIT_ERROR,
                    ),
                };
            }
            match args.format {
                FetchFormat::Json => {
                    let mut text = serde_json::to_string_pretty(&page.to_json())
                        .expect("PageContent always serializes");
                    text.push('\n');
                    let _ = write!(out, "{text}");
                }
                FetchFormat::Table => {
                    let _ = writeln!(out, "{}", format_page(&page));
                }
            }
            EXIT_OK
        }
    }
}

/// True when `--version` appears as a real flag (before any `--` separator).
fn has_version_flag(args: &[String]) -> bool {
    args.iter()
        .take_while(|arg| arg.as_str() != "--")
        .any(|arg| arg == "--version")
}

fn print_version(out: &mut dyn Write) -> i32 {
    let _ = writeln!(out, "{VERSION}");
    let _ = out.flush();
    EXIT_OK
}

/// Run the CLI with explicit arguments and output streams (used by tests).
pub fn run_with(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let parsed =
        Cli::try_parse_from(std::iter::once("all-crawler".to_string()).chain(args.iter().cloned()));
    let cli = match parsed {
        Ok(cli) => cli,
        Err(error) => {
            // `--version` is a global flag, so it should still short-circuit when
            // a subcommand is missing required positional arguments
            // (e.g. `all-crawler search --version`). Other parse errors still
            // take precedence so typos are not silently hidden.
            if error.kind() == clap::error::ErrorKind::MissingRequiredArgument
                && has_version_flag(args)
            {
                return print_version(out);
            }
            let code = error.exit_code();
            if error.use_stderr() {
                let _ = write!(err, "{error}");
                let _ = err.flush();
                return if code == 0 { EXIT_USAGE } else { code };
            }
            let _ = write!(out, "{error}");
            let _ = out.flush();
            return EXIT_OK;
        }
    };
    if cli.print_version {
        return print_version(out);
    }
    let code = dispatch(cli, out, err);
    let _ = out.flush();
    let _ = err.flush();
    code
}

/// Run the CLI with `argv[0]`-style arguments (excluding the program name).
pub fn run(args: &[String]) -> i32 {
    let stdout = std::io::stdout();
    let stderr = std::io::stderr();
    let mut out = stdout.lock();
    let mut err = stderr.lock();
    run_with(args, &mut out, &mut err)
}

/// Binary entry point: reads process arguments and returns the exit code.
pub fn main() -> i32 {
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    run(&args)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn run_cli(args: &[&str]) -> (i32, String, String) {
        let args: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run_with(&args, &mut out, &mut err);
        (
            code,
            String::from_utf8_lossy(&out).into_owned(),
            String::from_utf8_lossy(&err).into_owned(),
        )
    }

    #[test]
    fn help_version_and_no_command() {
        let (code, out, _) = run_cli(&["--help"]);
        assert_eq!(code, 0);
        assert!(out.contains("search"));
        assert!(out.contains("batch"));
        assert!(out.contains("fetch"));
        assert!(out.contains("init"));
        let (code, out, _) = run_cli(&["--version"]);
        assert_eq!(code, 0);
        assert_eq!(out.trim(), "0.2.0");
        let (code, out, _) = run_cli(&[]);
        assert_eq!(code, 0);
        assert!(out.contains("all-crawler"));
        assert!(out.contains("search"));
        for command in [
            "adapters", "search", "batch", "fetch", "config", "doctor", "demo", "init", "mcp",
        ] {
            let (code, out, _) = run_cli(&[command, "--help"]);
            assert_eq!(code, 0, "{command} --help failed");
            assert!(!out.is_empty());
        }
    }

    #[test]
    fn version_flag_works_before_and_after_subcommands() {
        for args in [
            &["--version"][..],
            &["--config", "missing.yaml", "--version"][..],
            &["search", "bing", "cats", "--version"][..],
            &["config", "--config", "missing.yaml", "--version"][..],
            &["search", "--version"][..],
            &["search", "bing", "--version"][..],
            &["batch", "--version"][..],
            &["fetch", "--version"][..],
        ] {
            let (code, out, err) = run_cli(args);
            assert_eq!(code, 0, "{args:?}");
            assert_eq!(out, "0.2.0\n", "{args:?}");
            assert!(err.is_empty(), "{args:?}");
        }
        // Unknown flags still fail; `--` keeps `--version` as a query value.
        let (code, _, err) = run_cli(&["--version", "--bad"]);
        assert_eq!(code, 2);
        assert!(err.contains("--bad"));
        let (code, out, err) = run_cli(&["search", "bing", "--dry-run", "--", "--version"]);
        assert_eq!(code, 0);
        assert!(err.is_empty());
        assert!(out.contains("q=--version"));
    }

    #[test]
    fn adapters_human_and_json() {
        let (code, out, _) = run_cli(&["adapters"]);
        assert_eq!(code, 0);
        for name in ["bing", "yahoo", "x", "xhs"] {
            assert!(out.contains(name));
        }
        let (code, out, _) = run_cli(&["adapters", "--json"]);
        assert_eq!(code, 0);
        let rows: Value = serde_json::from_str(&out).unwrap();
        let names: Vec<&str> = rows
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, vec!["bing", "yahoo", "x", "xhs"]);
        assert_eq!(rows[3]["status"], "optional-plugin");
    }

    #[test]
    fn search_dry_run_formats() {
        let (code, out, _) = run_cli(&[
            "search",
            "bing",
            "apache license",
            "--dry-run",
            "--limit",
            "2",
            "--format",
            "json",
        ]);
        assert_eq!(code, 0);
        let payload: Value = serde_json::from_str(&out).unwrap();
        assert!(!payload.as_array().unwrap().is_empty());
        assert_eq!(payload[0]["metadata"]["dry_run"], true);
        assert!(payload[0]["url"]
            .as_str()
            .unwrap()
            .contains("bing.com/search"));
        assert!(payload[0]["url"].as_str().unwrap().contains("apache"));

        let (code, out, _) = run_cli(&["search", "x", "from:ada", "--dry-run", "--format", "json"]);
        assert_eq!(code, 0);
        let payload: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(payload[0]["metadata"]["dry_run"], true);

        let (code, out, _) = run_cli(&[
            "search",
            "x",
            "python",
            "--dry-run",
            "--since",
            "2026-01-02",
            "--until",
            "20260103",
            "--format",
            "json",
        ]);
        assert_eq!(code, 0);
        let payload: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(
            payload[0]["metadata"]["params"]["start_time"],
            "2026-01-02T00:00:00Z"
        );
        assert_eq!(
            payload[0]["metadata"]["params"]["end_time"],
            "2026-01-03T00:00:00Z"
        );

        let (code, out, _) = run_cli(&[
            "search",
            "bing",
            "apache license",
            "--dry-run",
            "--limit",
            "1",
            "--format",
            "csv",
        ]);
        assert_eq!(code, 0);
        assert!(out.starts_with("platform,title,url,snippet,author,published_at"));
        assert!(out.contains("bing"));
        assert!(out.contains("dry-run"));

        let (code, out, _) = run_cli(&[
            "search",
            "bing",
            "apache license",
            "--dry-run",
            "--limit",
            "1",
            "--format",
            "jsonl",
        ]);
        assert_eq!(code, 0);
        let line: Value = serde_json::from_str(out.lines().next().unwrap()).unwrap();
        assert_eq!(line["platform"], "bing");
    }

    #[test]
    fn search_errors_and_out_files() {
        let (code, _, err) = run_cli(&["search", "google", "q", "--dry-run"]);
        assert_eq!(code, 1);
        assert!(err.contains("Unknown adapter"));
        let (code, _, err) = run_cli(&["search", "bing", "q", "--dry-run", "--limit", "0"]);
        assert_eq!(code, 2);
        assert!(err.contains("limit"));
        let (code, _, err) = run_cli(&["search", "bing", "q", "--dry-run", "--limit", "-3"]);
        assert_eq!(code, 2);
        assert!(err.contains("limit"));
        let (code, _, err) = run_cli(&["search", "bing", "   ", "--dry-run"]);
        assert_eq!(code, 2);
        assert!(err.contains("query text is required"));

        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("nested/results.json");
        let (code, out, _) = run_cli(&[
            "search",
            "yahoo",
            "cats",
            "--dry-run",
            "--out",
            target.to_str().unwrap(),
        ]);
        assert_eq!(code, 0);
        assert_eq!(out.trim(), target.to_str().unwrap());
        let payload: Value = serde_json::from_str(&fs::read_to_string(&target).unwrap()).unwrap();
        assert_eq!(payload[0]["platform"], "yahoo");

        let csv_target = dir.path().join("results.csv");
        let (code, out, _) = run_cli(&[
            "search",
            "bing",
            "cats",
            "--dry-run",
            "--out",
            csv_target.to_str().unwrap(),
        ]);
        assert_eq!(code, 0);
        assert_eq!(out.trim(), csv_target.to_str().unwrap());
        let bytes = fs::read(&csv_target).unwrap();
        assert!(bytes.starts_with(&[0xEF, 0xBB, 0xBF]));
        assert!(String::from_utf8_lossy(&bytes[3..]).starts_with("platform,title,url"));
        assert!(String::from_utf8_lossy(&bytes).contains("https://www.bing.com/search"));

        let jsonl_target = dir.path().join("results.jsonl");
        let (code, _, _) = run_cli(&[
            "search",
            "bing",
            "cats",
            "--dry-run",
            "--out",
            jsonl_target.to_str().unwrap(),
        ]);
        assert_eq!(code, 0);
        let text = fs::read_to_string(&jsonl_target).unwrap();
        assert_eq!(text.lines().count(), 1);
        assert_eq!(
            serde_json::from_str::<Value>(text.lines().next().unwrap()).unwrap()["platform"],
            "bing"
        );

        // An explicit --format wins over a conflicting --out suffix.
        let forced_json = dir.path().join("forced_json.csv");
        let (code, out, _) = run_cli(&[
            "search",
            "bing",
            "cats",
            "--dry-run",
            "--format",
            "json",
            "--out",
            forced_json.to_str().unwrap(),
        ]);
        assert_eq!(code, 0);
        assert_eq!(out.trim(), forced_json.to_str().unwrap());
        let text = fs::read_to_string(&forced_json).unwrap();
        let payload: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(payload[0]["platform"], "bing");
        assert!(!text.starts_with('\u{feff}'));

        let forced_csv = dir.path().join("forced_csv.json");
        let (code, _, _) = run_cli(&[
            "search",
            "bing",
            "cats",
            "--dry-run",
            "--format",
            "csv",
            "--out",
            forced_csv.to_str().unwrap(),
        ]);
        assert_eq!(code, 0);
        let bytes = fs::read(&forced_csv).unwrap();
        assert!(bytes.starts_with(&[0xEF, 0xBB, 0xBF]));

        let forced_jsonl = dir.path().join("forced_jsonl.csv");
        let (code, _, _) = run_cli(&[
            "search",
            "bing",
            "cats",
            "--dry-run",
            "--format",
            "jsonl",
            "--out",
            forced_jsonl.to_str().unwrap(),
        ]);
        assert_eq!(code, 0);
        let text = fs::read_to_string(&forced_jsonl).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(text.lines().next().unwrap()).unwrap()["platform"],
            "bing"
        );
    }

    #[test]
    fn batch_dry_run_and_files() {
        let (code, out, _) = run_cli(&[
            "batch",
            "bing",
            "cats",
            "dogs",
            "--dry-run",
            "--limit",
            "1",
            "--limit-total",
            "1",
            "--format",
            "json",
        ]);
        assert_eq!(code, 0);
        let payload: Value = serde_json::from_str(&out).unwrap();
        let items = payload.as_array().unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["metadata"]["query"], "cats");

        let dir = tempfile::tempdir().unwrap();
        let queries_file = dir.path().join("queries.txt");
        fs::write(&queries_file, "# comment\n\ncats\ndogs\n").unwrap();
        let (code, out, _) = run_cli(&[
            "batch",
            "yahoo",
            "--queries-file",
            queries_file.to_str().unwrap(),
            "--dry-run",
            "--limit",
            "2",
            "--format",
            "json",
        ]);
        assert_eq!(code, 0);
        let payload: Value = serde_json::from_str(&out).unwrap();
        let items = payload.as_array().unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0]["metadata"]["query"], "cats");
        assert_eq!(items[1]["metadata"]["query"], "dogs");

        let (code, _, err) = run_cli(&["batch", "bing", "--dry-run"]);
        assert_eq!(code, 2);
        assert!(err.contains("at least one query"));
        let (code, _, err) = run_cli(&["batch", "bing", "cats", "--dry-run", "--limit-total", "0"]);
        assert_eq!(code, 2);
        assert!(err.contains("limit_total"));
        let (code, _, err) = run_cli(&[
            "batch",
            "bing",
            "--queries-file",
            dir.path().join("missing.txt").to_str().unwrap(),
            "--dry-run",
        ]);
        assert_eq!(code, 2);
        assert!(err.contains("could not read queries file"));
        let (code, _, err) = run_cli(&["batch", "bing", "  ", "--dry-run"]);
        assert_eq!(code, 2);
        assert!(err.contains("query text is required"));
    }

    #[test]
    fn queries_file_strips_bom_and_handles_crlf() {
        let dir = tempfile::tempdir().unwrap();
        let queries_file = dir.path().join("queries-bom.txt");
        fs::write(&queries_file, "\u{feff}cats\r\n# comment\r\ndogs\r\n").unwrap();
        let (code, out, _) = run_cli(&[
            "batch",
            "bing",
            "--queries-file",
            queries_file.to_str().unwrap(),
            "--dry-run",
            "--limit",
            "1",
            "--format",
            "json",
        ]);
        assert_eq!(code, 0);
        let payload: Value = serde_json::from_str(&out).unwrap();
        let items = payload.as_array().unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0]["metadata"]["query"], "cats");
        assert_eq!(items[1]["metadata"]["query"], "dogs");

        let empty = dir.path().join("empty.txt");
        fs::write(&empty, "\u{feff}# only comments\n\n").unwrap();
        let (code, _, err) = run_cli(&[
            "batch",
            "bing",
            "--queries-file",
            empty.to_str().unwrap(),
            "--dry-run",
        ]);
        assert_eq!(code, 2);
        assert!(err.contains("at least one query"));
    }

    #[test]
    fn config_table_json_and_option_positions() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = dir.path().join("custom.yaml");
        fs::write(&cfg, "bing:\n  max_pages: 7\n").unwrap();
        let config_str = cfg.to_str().unwrap();
        let (code, before, _) = run_cli(&["--config", config_str, "config"]);
        assert_eq!(code, 0);
        assert!(before.contains("bing.max_pages"));
        assert!(before.contains("7"));
        let (code, after, _) = run_cli(&["config", "--config", config_str]);
        assert_eq!(code, 0);
        assert_eq!(before, after);
        let (code, out, _) = run_cli(&["search", "bing", "q", "--dry-run", "--config", config_str]);
        assert_eq!(code, 0);
        assert!(out.contains("bing.com/search"));
        let (code, out, _) = run_cli(&["adapters", "--config", config_str]);
        assert_eq!(code, 0);
        assert!(out.contains("bing"));
        let (code, out, _) = run_cli(&["config", "--json", "--config", config_str]);
        assert_eq!(code, 0);
        let view: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(view["bing"]["max_pages"], 7);
        assert_eq!(view["source_path"], config_str);
        assert!(view.get("browser").is_some());
    }

    #[test]
    fn config_masks_secrets_in_table_and_json() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = dir.path().join("cfg.yaml");
        fs::write(
            &cfg,
            "x:\n  bearer_token: \"${ALL_CRAWLER_X_BEARER_TOKEN}\"\n",
        )
        .unwrap();
        std::env::set_var("ALL_CRAWLER_X_BEARER_TOKEN", "super-secret-token-value");
        let config_str = cfg.to_str().unwrap();
        let (code, out, _) = run_cli(&["config", "--config", config_str]);
        assert_eq!(code, 0);
        assert!(out.contains("x.mode"));
        assert!(out.contains("browser.headless"));
        assert!(!out.contains("super-secret-token-value"));
        assert!(out.contains("su***ue"));
        assert!(!out.trim_start().starts_with('{'));
        let (code, out, _) = run_cli(&["config", "--json", "--config", config_str]);
        assert_eq!(code, 0);
        let view: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(view["x"]["mode"], "api");
        assert_eq!(view["x"]["bearer_token"], "su***ue");
        std::env::remove_var("ALL_CRAWLER_X_BEARER_TOKEN");
    }

    #[test]
    fn config_errors_exit_two() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing.yaml");
        let (code, _, err) = run_cli(&["--config", missing.to_str().unwrap(), "adapters"]);
        assert_eq!(code, 2);
        assert!(err.contains("config file not found"));
        let bad = dir.path().join("bad.yaml");
        fs::write(&bad, "bing: [unclosed\n").unwrap();
        let (code, _, err) = run_cli(&["adapters", "--config", bad.to_str().unwrap()]);
        assert_eq!(code, 2);
        assert!(err.contains("error:"));
    }

    #[test]
    fn demo_outputs_and_limits() {
        let (code, out, _) = run_cli(&[
            "demo",
            "--platform",
            "bing",
            "--limit",
            "2",
            "--format",
            "json",
        ]);
        assert_eq!(code, 0);
        let payload: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(payload.as_array().unwrap().len(), 2);
        assert!(payload
            .as_array()
            .unwrap()
            .iter()
            .all(|item| item["platform"] == "bing"));
        assert_eq!(payload[0]["url"], "https://example.com/apache");

        let (code, out, _) = run_cli(&["demo", "--platform", "x", "--format", "csv"]);
        assert_eq!(code, 0);
        assert!(out.starts_with("platform,title,url"));
        assert!(out.contains("x"));

        let (code, out, _) = run_cli(&[
            "demo",
            "--platform",
            "all",
            "--limit",
            "5",
            "--format",
            "json",
        ]);
        assert_eq!(code, 0);
        let payload: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(payload.as_array().unwrap().len(), 5);
        let (code, out, _) = run_cli(&["demo", "--platform", "all", "--limit", "3"]);
        assert_eq!(code, 0);
        assert!(out.contains("bing"));

        let (code, _, err) = run_cli(&["demo", "--limit", "0"]);
        assert_eq!(code, 2);
        assert!(err.contains("limit"));
        let (code, _, _) = run_cli(&["demo", "--platform", "nope"]);
        assert_eq!(code, 2);
    }

    #[test]
    fn doctor_and_mcp_bad_config() {
        let (code, out, _) = run_cli(&["doctor"]);
        assert_eq!(code, 0);
        assert!(out.contains("All_Crawler doctor"));
        assert!(out.contains("adapters:"));
        assert!(out.contains("["));
        let (code, out, _) = run_cli(&["doctor", "--json"]);
        assert_eq!(code, 0);
        let report: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(report["runtime"]["ok"], true);
        assert_eq!(report["runtime"]["name"], "rust");
        assert!(report["adapters"]["xhs"].is_object());
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing.yaml");
        let (code, _, err) = run_cli(&["mcp", "--config", missing.to_str().unwrap()]);
        assert_eq!(code, 2);
        assert!(err.contains("config file not found"));
    }

    #[test]
    fn fetch_validates_url_and_platform_before_browser() {
        let (code, _, err) = run_cli(&["fetch", "bing", "file:///etc/passwd"]);
        assert_eq!(code, 1);
        assert!(err.contains("non-http"));
        let (code, _, err) = run_cli(&["fetch", "x", "https://example.com"]);
        assert_eq!(code, 1);
        assert!(err.contains("does not implement fetch"));
        let (code, _, err) = run_cli(&["fetch", "xhs", "https://example.com"]);
        assert_eq!(code, 1);
        assert!(err.contains("plugin"));
    }

    #[test]
    fn init_writes_starter_config_and_respects_force() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("nested/config.yaml");
        let path = target.to_str().unwrap();
        let (code, out, _) = run_cli(&["init", "--path", path]);
        assert_eq!(code, 0);
        assert_eq!(out.trim(), path);
        let body = fs::read_to_string(&target).unwrap();
        assert!(body.contains("bing:"));
        assert!(body.contains("plugin_command"));
        assert!(!body.contains("plugin_module:"));
        let (code, _, err) = run_cli(&["init", "--path", path]);
        assert_eq!(code, 2);
        assert!(err.contains("already exists"));
        fs::write(&target, "old\n").unwrap();
        let (code, _, _) = run_cli(&["init", "--path", path, "--force"]);
        assert_eq!(code, 0);
        assert!(fs::read_to_string(&target).unwrap().contains("bing:"));
    }

    #[test]
    fn flatten_helper_formats_values() {
        let view = json!({"a": {"b": true, "c": null, "d": [1, "x"]}, "e": 1.5, "f": "s"});
        let mut rows = Vec::new();
        flatten_view(&view, "", &mut rows);
        let keys: Vec<&str> = rows.iter().map(|(key, _)| key.as_str()).collect();
        assert_eq!(keys, vec!["a.b", "a.c", "a.d", "e", "f"]);
        assert_eq!(display_value(&rows[0].1), "true");
        assert_eq!(display_value(&rows[1].1), "-");
        assert_eq!(display_value(&rows[2].1), "[1,\"x\"]");
        assert_eq!(display_value(&rows[3].1), "1.5");
        assert_eq!(display_value(&rows[4].1), "s");
    }
}
