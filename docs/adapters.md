# Adapters

All_Crawler registers four names: three built-in adapters and one optional plugin slot. Aliases: `twitter` → `x`,
`xiaohongshu` → `xhs`. Anything else raises an adapter error.

| Name | Kind | Transport | Credentials | Pagination |
| --- | --- | --- | --- | --- |
| `bing` | built-in | Chrome via chromedriver **W3C WebDriver** HTML | none | Up to `max_pages` pages per region, 10 results/page |
| `yahoo` | built-in | Chrome via chromedriver W3C WebDriver HTML | none | Up to `max_pages` pages, 10 results/page |
| `x` | built-in | Official API v2 **or** cookie-session GraphQL | your bearer token **or** your own cookies + web bearer | API: `next_token`; cookie: single page |
| `xhs` | optional plugin | Your external executable | Your cookies (consumed by your plugin) | Your plugin's job |

## Shared HTML engine

`execute_paginated` in `src/adapters/base.rs` owns pagination for Bing and Yahoo:

```text
planned_urls(query)  →  dry-run preview (no fetcher opened)
                     →  open_fetcher(config, injected_fetcher)
                     →  for each URL:
                          html = fetcher.get(url, ready_css)
                          collected += parse_html(html)
                          if should_stop(html): break
                          if len(collected) >= query.limit: break
                     →  dedupe_and_limit(collected, query.limit)
                     →  if query.follow_links or config follow_links:
                          attach_page_text(results, config, fetcher)
```

Key guarantees:

- **Dry-run is offline**: `planned_urls` is pure and no fetcher is constructed.
- **One browser per search**: `open_fetcher` returns the injected test fetcher or launches one
  `ChromePageFetcher` for all planned URLs (and follow-links); Chrome is closed when it drops. `Toolkit::batch_search`
  launches at most **one** Chrome session for the whole batch.
- **Dedupe + limit**: results are unique by URL, empty URLs are dropped, and at most `limit` results are returned.
- **Follow-links is resilient**: each URL must be HTTP(S); a failed page fetch is skipped and the result is kept
  unchanged. Successful pages produce `metadata["page_title"]` (only when `<title>` is non-empty) and replace the
  snippet with up to 500 characters of cleaned page text.
- **`fetch(url)`**: `fetch_page` validates the URL scheme, fetches through the fetcher, and returns
  `PageContent { url, title, text }`.

Public helpers in `all_crawler::adapters::base`: `is_http_url`, `ensure_http_url`, `dedupe_and_limit`,
`fetch_page`, `attach_page_text`, `dry_run_results`, `execute_paginated`, and the `Adapter` trait. The
`PageFetcher` trait (`get(url, ready_css)`) is implemented by `ChromePageFetcher` in `src/browser.rs`; tests
inject their own.

### URL and browser safety

- Only `http`/`https` URLs with a host are fetched; `file:`, `javascript:`, `ftp:`, and relative URLs raise an
  error before any browser/HTTP call.
- Chrome arguments never include stealth/WebDriver-hiding flags. `--no-sandbox` + `--disable-dev-shm-usage` are
  added only when `browser.no_sandbox: true`.
- `ChromePageFetcher::get` waits for `<body>`, then for any selector in `ready_css` (when given). A ready-CSS
  timeout raises a fetch error. An obvious human-check/CAPTCHA page raises a fetch error suggesting you slow
  down, run non-headless and complete the check yourself, or stop. It never attempts to solve or bypass it.
- Startup failures are wrapped in fetch errors pointing at `all-crawler doctor`.

## Bing (`bing`)

- **URL parameters**: `q` (query text; with both `--since` and `--until` it becomes
  `"<query> daterange:YYYYMMDD-YYYYMMDD"`), `first = page * 10 + 1`, `cc = region`.
- **Regions/pages**: `planned_urls` iterates `query.region` (single) or configured `bing.regions`, and
  `min(bing.max_pages, max(1, ceil(limit/10)))` pages per region. So `limit=15`, `max_pages=3`, two regions →
  2 pages per region = 4 planned URLs.
- **Ready CSS**: `BING_READY_SELECTORS = ["#b_results li.b_algo", "#b_results li.b_no"]`. Wait succeeds when
  either organic results or a no-results block appears.
- **No-results early stop**: `is_bing_no_results(html)` is true when there is no `li.b_algo` and a
  `#b_results li.b_no` exists; search returns `[]` after the first page. This is **not** treated as a challenge.
- **Organic filter**: skips `b_ad`, `b_adLastChild`, `b_ans`, `b_no`; skips blocks whose text starts with
  `sponsored` or contains `recommended for you`.
- **URL unwrapping**: `unwrap_bing_href` decodes `bing.com/ck/a?...&u=a1<base64url>` (strips the `a1` prefix,
  pads and urlsafe-decodes) and falls back to a `cite` element inside the same `li` (converting breadcrumb
  separators to `/`, adding `https://` when the cite is a bare host/path). Unresolved `bing.com/ck/a`
  links are dropped.
- **Dry-run title**: `[dry-run] Bing search page`.
- **Follow-links**: `bing.follow_links` or per-query flag.
- **`fetch(url)`**: implemented — fetches any HTTP(S) page through the same WebDriver session.

## Yahoo (`yahoo`)

- **URL parameters**: `p` (query), `b = page * 10 + 1`, `vl = lang_<language>`; when a region is effective, `ei=UTF-8`
  and `fr2=sa` are added.
- **Language/region**: `query.language`/`query.region` override `yahoo.language`/`yahoo.region` for that search.
- **Pages**: `min(yahoo.max_pages, max(1, ceil(limit/10)))`.
- **Parsing**: tries `a[data-matarget="algo"]`, `li div.compTitle a`, `div#web li h3 a`,
  `ol.searchCenterMiddle li h3 a`, `div#results h3 a` in order and stops at the first selector that yields
  results.
- **Sitelink filtering**: `is_yahoo_sitelink` skips anchors with `data-matarget` starting `algo-ql` or containing
  `sitelink`, anchors/ancestors with `sitelink` in class or id. Links to `yahoo.com` with `/search` are ignored.
- **Title cleanup**: `title_from_link` joins split text nodes, drops URL/domain breadcrumbs, and trims trailing
  site names where appropriate.
- **Ready CSS / early stop**: none; the search proceeds page by page up to the effective page count.
- **Dry-run title**: `[dry-run] Yahoo search page`.
- **Follow-links**: `yahoo.follow_links` or per-query flag.
- **`fetch(url)`**: implemented — same as Bing.

## X (`x` / `twitter`)

Two auth modes controlled by `x.mode`. HTTP access goes through the `HttpClient` trait, so tests inject a mock
transport (`XAdapter::with_client`); live calls use a blocking `reqwest` client with rustls.

### `api` mode (recommended)

- Endpoint: `GET {x.api_base}/tweets/search/recent`; header `Authorization: Bearer <x.bearer_token>`.
- Params: `query`, `tweet.fields=created_at,author_id,lang`, `expansions=author_id`,
  `user.fields=username,name`, `max_results` = `min(max(remaining, 10), 100)` per request.
- **Date bounds**: `--since` → `start_time`, `--until` → `end_time`. Accepted inputs: `YYYYMMDD` and `YYYY-MM-DD`
  (normalized to `<date>T00:00:00Z`) or an ISO-8601 timestamp. Timestamps are normalized to UTC RFC 3339
  (`...Z`); offset-less datetimes such as `2026-01-02T03:04` or `2026-01-02 03:04` are treated as UTC, and
  invalid dates (e.g. Feb 30) raise a query error before any HTTP call (CLI exit `2`).
- **Pagination**: follows `meta.next_token` by sending `next_token` on the next request until `limit` results are
  collected, there is no token, or a page yields no parsed results.
- **Errors**:
  - HTTP 401/403 → auth error (`X API rejected the bearer token (HTTP ...)`).
  - HTTP 429 → fetch error with a message including the UTC reset time parsed from `x-rate-limit-reset` (when
    present) and advice to wait for the reset window.
  - Other HTTP ≥ 400 → fetch error with status and truncated body.
  - Non-JSON or non-object JSON → fetch error.
  - Network errors → fetch error (`X API request failed: ...`).
- **Missing token**: live call raises an auth error; dry-run still works and reports `metadata.auth_present`.
- **Output**: each tweet becomes a `SearchResult` with `platform="x"`, first 80 chars of text as title, URL
  `https://x.com/<username>/status/<id>` when the author is included, full text snippet, `author=username`,
  `published_at=created_at`, and `metadata={"tweet_id": ..., "source": "api_v2"}`.
- **Dry-run**: one preview result at the endpoint URL with `metadata.dry_run=true`,
  `metadata.auth_present`, and `metadata.params` (including `start_time`/`end_time` when supplied).

### `cookie` mode (your own session only)

- Requires `x.cookie` containing both `auth_token` and `ct0`, plus `x.web_bearer` copied from your own browser
  session's `Authorization` header (a `Bearer ` prefix is added if missing). No tokens are hard-coded; the
  `search_query_id` is only a query hash and may rotate (override `x.search_query_id` from your own DevTools).
- Builds `{graphql_endpoint}/{search_query_id}/SearchTimeline?variables=...&features=...` with
  `rawQuery`, `count` (10–50), `cursor`, `querySource=typed_query`, `product=Latest`. The request sends
  `authorization`, `cookie`, `x-csrf-token` (extracted `ct0`), `referer`, and the configured user agent.
- Parses `data.search_by_raw_query.search_timeline.timeline.instructions` (entries, `moduleItems`, or nested
  `entry`), skipping promoted entries and tweets without their own id (`legacy.id_str` or top-level `rest_id`;
  the thread root `conversation_id_str` is never used as the status id). Output metadata `source="cookie_graphql"`
  with engagement counts when present. Adapted from `caolvchong-top/twitter_download` (MIT) — see `NOTICE`.
- **Single page**: cookie mode does not paginate; `limit` slices returned results (max 50 requested). Each parsed
  tweet becomes a `SearchResult` with `platform="x"`, title = text up to 80 characters (or the status id), URL
  `https://x.com/<screen_name>/status/<id>`, snippet = text before any `https://t.co/` link, `author="@<screen_name>"`
  (or `null`), and `metadata` with `tweet_id`, `display_name`, `favorite_count`, `retweet_count`, and
  `source="cookie_graphql"`.
- Same 401/403 (auth), 429 (fetch with reset time), ≥ 400, non-JSON, and network error handling as API mode.
- **Dry-run**: one preview at the GraphQL endpoint path (query string stripped) with `metadata.cookie_present` and
  `metadata.web_bearer_present` (booleans only).
- **`fetch()`**: not implemented — the default `Adapter::fetch` returns `Ok(None)`; `Toolkit::fetch("x", url)`
  raises an adapter error (`x does not implement fetch()`).

## Xiaohongshu (`xhs`)

Optional plugin **slot** only. This repository ships no Xiaohongshu crawler, signature JS, or Spider_XHS source.
See [xhs-plugin.md](xhs-plugin.md) for the JSON-lines protocol, refusal rules, and example wrapper. In brief:

- `xhs.enabled: true` with no `plugin_command` → plugin error with setup help.
- `plugin_command` is an external executable; All_Crawler writes one JSON request line to its stdin and reads one
  JSON response line from stdout. Cookies are passed via the `ALL_CRAWLER_XHS_COOKIE` environment variable.
- A `plugin_path` containing `static/xhs_xray.js`, `apis/xhs_pc_apis.py`, or `xhs_utils/xhs_util.py` is refused
  with a plugin error mentioning `Spider_XHS`.
- With no plugin configured at all, `all-crawler search xhs "topic" --dry-run` returns one explanatory placeholder
  result (`metadata.configured=false`); a live search exits `1`.

## Result shape

`SearchResult` (serde) serializes with these fields:

| Field | Notes |
| --- | --- |
| `platform` | `bing`, `yahoo`, `x`, or `xhs` |
| `title` | Page result title (cleaned) or dry-run label |
| `url` | Destination URL (unwrapped for Bing; empty if unknown) |
| `snippet` | Result snippet; replaced by page text (first 500 chars) when follow-links succeeds |
| `author` | X username or plugin value; `null` for HTML adapters |
| `published_at` | X `created_at` when present; `null` otherwise |
| `metadata` | Adapter-specific extras (`dry_run`, `page_title`, `params`, `tweet_id`, `auth_present`, `configured`, `query` for batch rows, …) |

CLI output formats and `--out` rules are in [cli.md](cli.md); CSV columns are
`platform,title,url,snippet,author,published_at`.

## Writing or extending an adapter

For an in-scope parser change, prefer editing the existing module and adding fixtures/tests. For learning or a
fork, implement the `Adapter` trait (or reuse `execute_paginated`):

```rust
use std::sync::Arc;
use all_crawler::adapters::base::{execute_paginated, Adapter};
use all_crawler::browser::PageFetcher;
use all_crawler::config::AppConfig;
use all_crawler::error::CrawlError;
use all_crawler::models::{SearchQuery, SearchResult};

struct ExampleAdapter { config: AppConfig }

impl Adapter for ExampleAdapter {
    fn name(&self) -> &str { "example" }        // would also need registry + docs updates

    fn search(&self, query: &SearchQuery, fetcher: Option<Arc<dyn PageFetcher>>)
        -> Result<Vec<SearchResult>, CrawlError>
    {
        let planned = vec![format!("https://example.test/search?q={}", query.text)];
        let parse = |_html: &str| Vec::<SearchResult>::new();
        let stop = |_html: &str| false;
        execute_paginated("example", "[dry-run] Example page", &self.config, query,
                          planned, parse, stop, &["#results .item"], false, fetcher)
    }
}
```

Adding a new platform to this upstream repository is out of scope — see
[scope-and-non-goals.md](scope-and-non-goals.md).
