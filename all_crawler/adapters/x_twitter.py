"""X (Twitter) adapter.

Two documented, user-supplied auth modes:

* api — official X API v2 recent search with a bearer token from the developer
  portal. Supports ``since`` / ``until`` (mapped to ``start_time`` /
  ``end_time``) and ``next_token`` pagination up to ``limit``.
* cookie — cookies exported from the user's own logged-in browser session,
  plus a web bearer copied from that same session's DevTools. Single GraphQL
  page; GraphQL query ids rotate and must be refreshed from DevTools when a
  call fails.

Cookie-session GraphQL parsing was adapted from caolvchong-top/twitter_download
(MIT). See NOTICE and licenses/twitter_download.MIT.txt. No credentials from
settings.json were copied. Bearer tokens are never hard-coded.
"""

from __future__ import annotations

import json
import re
from datetime import datetime, timezone
from typing import Any
from urllib.parse import quote

import httpx

from all_crawler.adapters.base import BaseAdapter
from all_crawler.config import AppConfig
from all_crawler.exceptions import AuthError, FetchError, QueryError
from all_crawler.models import PageContent, SearchQuery, SearchResult

_CT0_RE = re.compile(r"(?:^|;\s*)ct0=([^;]+)")
_AUTH_TOKEN_RE = re.compile(r"(?:^|;\s*)auth_token=([^;]+)")
_COMPACT_DATE_RE = re.compile(r"^\d{8}$")
_DATE_ONLY_RE = re.compile(r"^\d{4}-\d{2}-\d{2}$")


def extract_ct0(cookie: str) -> str:
    match = _CT0_RE.search(cookie or "")
    return match.group(1) if match else ""


def cookie_has_session(cookie: str) -> bool:
    return bool(_AUTH_TOKEN_RE.search(cookie or "") and _CT0_RE.search(cookie or ""))


def format_time_bound(value: str | None, name: str) -> str | None:
    """Normalize ``YYYYMMDD`` / ``YYYY-MM-DD`` / ISO-8601 into an X API timestamp."""
    if value is None:
        return None
    text = str(value).strip()
    if not text:
        return None
    if _COMPACT_DATE_RE.match(text):
        candidate = f"{text[:4]}-{text[4:6]}-{text[6:8]}"
        try:
            datetime.strptime(candidate, "%Y-%m-%d")
        except ValueError as exc:
            raise QueryError(f"{name} is not a valid date: {value!r}") from exc
        return f"{candidate}T00:00:00Z"
    if _DATE_ONLY_RE.match(text):
        try:
            datetime.strptime(text, "%Y-%m-%d")
        except ValueError as exc:
            raise QueryError(f"{name} is not a valid date: {value!r}") from exc
        return f"{text}T00:00:00Z"
    try:
        datetime.fromisoformat(text.replace("Z", "+00:00"))
    except ValueError as exc:
        raise QueryError(f"{name} must be YYYY-MM-DD, YYYYMMDD, or an ISO-8601 timestamp, got {value!r}") from exc
    return text


def parse_api_search(payload: dict[str, Any], *, platform: str = "x") -> list[SearchResult]:
    users = {
        user.get("id"): user
        for user in (payload.get("includes") or {}).get("users") or []
        if user.get("id")
    }
    results: list[SearchResult] = []
    for tweet in payload.get("data") or []:
        author_id = tweet.get("author_id")
        user = users.get(author_id) or {}
        username = user.get("username") or ""
        tweet_id = tweet.get("id") or ""
        url = f"https://x.com/{username}/status/{tweet_id}" if username and tweet_id else ""
        results.append(
            SearchResult(
                platform=platform,
                title=(tweet.get("text") or "")[:80],
                url=url,
                snippet=tweet.get("text") or "",
                author=username or None,
                published_at=tweet.get("created_at"),
                metadata={"tweet_id": tweet_id, "source": "api_v2"},
            )
        )
    return results


def _legacy_user(tweet: dict[str, Any]) -> tuple[str, str]:
    core = ((tweet.get("core") or {}).get("user_results") or {}).get("result") or {}
    legacy = core.get("legacy") or {}
    return legacy.get("name") or "", legacy.get("screen_name") or ""


def parse_graphql_search(payload: dict[str, Any], *, platform: str = "x") -> list[SearchResult]:
    """Parse SearchTimeline JSON. Adapted from twitter_download (MIT)."""
    instructions: list[Any] = []
    try:
        instructions = payload["data"]["search_by_raw_query"]["search_timeline"]["timeline"]["instructions"]
    except (KeyError, TypeError):
        return []

    items: list[dict[str, Any]] = []
    for block in instructions:
        if not isinstance(block, dict):
            continue
        if "entries" in block:
            for entry in block.get("entries") or []:
                if isinstance(entry, dict) and "content" in entry:
                    items.append(entry)
            continue
        if "moduleItems" in block:
            items.extend(item for item in block["moduleItems"] if isinstance(item, dict))
            continue
        nested = (block.get("entry") or {}).get("content") or {}
        if nested:
            items.append(block["entry"])

    results: list[SearchResult] = []
    for item in items:
        entry_id = str(item.get("entryId") or "")
        if "promoted" in entry_id:
            continue
        tweet = _unwrap_tweet(item)
        if tweet is None:
            continue
        parsed = _result_from_legacy_tweet(tweet, platform=platform)
        if parsed is not None:
            results.append(parsed)
    return results


def _unwrap_tweet(item: dict[str, Any]) -> dict[str, Any] | None:
    node: Any = item
    for key in ("content", "item", "itemContent", "tweet_results", "result"):
        if isinstance(node, dict) and key in node:
            node = node[key]
    if isinstance(node, dict) and "tweet" in node and "legacy" in (node.get("tweet") or {}):
        node = node["tweet"]
    if isinstance(node, dict) and "legacy" in node:
        return node
    return None


def _result_from_legacy_tweet(tweet: dict[str, Any], *, platform: str) -> SearchResult | None:
    legacy = tweet.get("legacy") or {}
    display_name, screen_name = _legacy_user(tweet)
    status_id = legacy.get("conversation_id_str") or legacy.get("id_str")
    if not status_id:
        return None
    handle = f"@{screen_name}" if screen_name else ""
    url = f"https://x.com/{screen_name}/status/{status_id}" if screen_name else ""
    text = (legacy.get("full_text") or "").split("https://t.co/")[0].strip()
    return SearchResult(
        platform=platform,
        title=text[:80] or status_id,
        url=url,
        snippet=text,
        author=handle or None,
        metadata={
            "tweet_id": status_id,
            "display_name": display_name,
            "favorite_count": legacy.get("favorite_count"),
            "retweet_count": legacy.get("retweet_count"),
            "source": "cookie_graphql",
        },
    )


def build_graphql_search_url(endpoint: str, query_id: str, raw_query: str, count: int, cursor: str = "") -> str:
    variables = {
        "rawQuery": raw_query,
        "count": count,
        "cursor": cursor,
        "querySource": "typed_query",
        "product": "Latest",
    }
    features = {
        "rweb_tipjar_consumption_enabled": True,
        "responsive_web_graphql_exclude_directive_enabled": True,
        "verified_phone_label_enabled": False,
        "creator_subscriptions_tweet_preview_api_enabled": True,
        "responsive_web_graphql_timeline_navigation_enabled": True,
        "responsive_web_graphql_skip_user_profile_image_extensions_enabled": False,
        "communities_web_enable_tweet_community_results_fetch": True,
        "c9s_tweet_anatomy_moderator_badge_enabled": True,
        "articles_preview_enabled": True,
        "tweetypie_unmention_optimization_enabled": True,
        "responsive_web_edit_tweet_api_enabled": True,
        "graphql_is_translatable_rweb_tweet_is_translatable_enabled": True,
        "view_counts_everywhere_api_enabled": True,
        "longform_notetweets_consumption_enabled": True,
        "responsive_web_twitter_article_tweet_consumption_enabled": True,
        "tweet_awards_web_tipping_enabled": False,
        "creator_subscriptions_quote_tweet_preview_enabled": False,
        "freedom_of_speech_not_reach_fetch_enabled": True,
        "standardized_nudges_misinfo": True,
        "tweet_with_visibility_results_prefer_gql_limited_actions_policy_enabled": True,
        "rweb_video_timestamps_enabled": True,
        "longform_notetweets_rich_text_read_enabled": True,
        "longform_notetweets_inline_media_enabled": True,
        "responsive_web_enhance_cards_enabled": False,
    }
    root = endpoint.rstrip("/")
    return (
        f"{root}/{query_id}/SearchTimeline"
        f"?variables={quote(json.dumps(variables, separators=(',', ':')))}"
        f"&features={quote(json.dumps(features, separators=(',', ':')))}"
    )


def _rate_limit_message(label: str, response: httpx.Response) -> str:
    reset = (response.headers.get("x-rate-limit-reset") or "").strip()
    hint = ""
    if reset.isdigit():
        moment = datetime.fromtimestamp(int(reset), tz=timezone.utc).isoformat()
        hint = f" Rate limit resets at {moment}."
    return f"{label} rate limit exceeded (HTTP 429).{hint} Wait for the reset window before retrying."


class XAdapter(BaseAdapter):
    name = "x"

    def __init__(
        self,
        config: AppConfig,
        client: httpx.Client | None = None,
    ):
        self.config = config
        self._client = client

    def _http(self) -> httpx.Client:
        if self._client is not None:
            return self._client
        return httpx.Client(timeout=20.0, headers={"user-agent": self.config.user_agent})

    @staticmethod
    def _request(client: httpx.Client, url: str, *, label: str, **kwargs: Any) -> httpx.Response:
        try:
            return client.get(url, **kwargs)
        except httpx.HTTPError as exc:
            raise FetchError(f"{label} request failed: {exc}") from exc

    @staticmethod
    def _json(response: httpx.Response, label: str) -> dict[str, Any]:
        try:
            payload = response.json()
        except json.JSONDecodeError as exc:
            raise FetchError(f"{label} returned non-JSON") from exc
        if not isinstance(payload, dict):
            raise FetchError(f"{label} returned unexpected JSON (expected an object)")
        return payload

    def search(self, query: SearchQuery) -> list[SearchResult]:
        if self.config.x.mode == "cookie":
            return self._search_cookie(query)
        return self._search_api(query)

    def _search_api(self, query: SearchQuery) -> list[SearchResult]:
        token = self.config.x.bearer_token
        url = f"{self.config.x.api_base.rstrip('/')}/tweets/search/recent"
        base_params: dict[str, str] = {
            "query": query.text,
            "tweet.fields": "created_at,author_id,lang",
            "expansions": "author_id",
            "user.fields": "username,name",
        }
        start_time = format_time_bound(query.since, "since")
        end_time = format_time_bound(query.until, "until")
        if start_time:
            base_params["start_time"] = start_time
        if end_time:
            base_params["end_time"] = end_time
        if query.dry_run:
            params = dict(base_params)
            params["max_results"] = str(min(max(query.limit, 10), 100))
            return [
                SearchResult(
                    platform=self.name,
                    title="[dry-run] X API v2 recent search",
                    url=url,
                    snippet="No network request was made. Supply ALL_CRAWLER_X_BEARER_TOKEN for live calls.",
                    metadata={
                        "dry_run": True,
                        "params": params,
                        "auth_present": bool(token),
                    },
                )
            ]
        if not token:
            raise AuthError(
                "X API mode needs ALL_CRAWLER_X_BEARER_TOKEN (developer portal bearer). "
                "This toolkit does not ship a token."
            )
        client = self._http()
        owns = self._client is None
        headers = {"Authorization": f"Bearer {token}"}
        collected: list[SearchResult] = []
        next_token: str | None = None
        try:
            while len(collected) < query.limit:
                remaining = query.limit - len(collected)
                params = dict(base_params)
                params["max_results"] = str(min(max(remaining, 10), 100))
                if next_token:
                    params["next_token"] = next_token
                response = self._request(client, url, label="X API", params=params, headers=headers)
                if response.status_code in {401, 403}:
                    raise AuthError(f"X API rejected the bearer token (HTTP {response.status_code})")
                if response.status_code == 429:
                    raise FetchError(_rate_limit_message("X API", response))
                if response.status_code >= 400:
                    raise FetchError(f"X API returned HTTP {response.status_code}: {response.text[:300]}")
                payload = self._json(response, "X API")
                batch = parse_api_search(payload)
                collected.extend(batch)
                next_token = (payload.get("meta") or {}).get("next_token")
                if not next_token or not batch:
                    break
        finally:
            if owns:
                client.close()
        return collected[: query.limit]

    def _search_cookie(self, query: SearchQuery) -> list[SearchResult]:
        cookie = self.config.x.cookie
        web_bearer = self.config.x.web_bearer
        graphql_url = build_graphql_search_url(
            self.config.x.graphql_endpoint,
            self.config.x.search_query_id,
            query.text,
            min(max(query.limit, 10), 50),
        )
        if query.dry_run:
            return [
                SearchResult(
                    platform=self.name,
                    title="[dry-run] X cookie-session search",
                    url=graphql_url.split("?")[0],
                    snippet=(
                        "No network request was made. Cookie mode needs ALL_CRAWLER_X_COOKIE "
                        "(auth_token and ct0 from your own session) and ALL_CRAWLER_X_WEB_BEARER "
                        "(Authorization bearer copied from your own DevTools)."
                    ),
                    metadata={
                        "dry_run": True,
                        "cookie_present": cookie_has_session(cookie),
                        "web_bearer_present": bool(web_bearer),
                    },
                )
            ]
        if not cookie_has_session(cookie):
            raise AuthError(
                "Cookie mode needs ALL_CRAWLER_X_COOKIE from your own logged-in session, "
                "including auth_token and ct0. Do not use anyone else's cookies."
            )
        if not web_bearer:
            raise AuthError(
                "Cookie mode needs ALL_CRAWLER_X_WEB_BEARER copied from the Authorization "
                "header of your own browser session. This project does not embed a web token."
            )
        headers = {
            "user-agent": self.config.user_agent,
            "authorization": web_bearer if web_bearer.lower().startswith("bearer ") else f"Bearer {web_bearer}",
            "cookie": cookie,
            "x-csrf-token": extract_ct0(cookie),
            "referer": f"https://x.com/search?q={quote(query.text)}&src=typed_query",
        }
        client = self._http()
        owns = self._client is None
        try:
            response = self._request(client, graphql_url, label="X GraphQL", headers=headers)
        finally:
            if owns:
                client.close()
        if response.status_code in {401, 403}:
            raise AuthError(
                f"X cookie session was rejected (HTTP {response.status_code}). "
                "Refresh cookies from your own browser. GraphQL query ids also rotate; "
                "set x.search_query_id from DevTools if needed."
            )
        if response.status_code == 429:
            raise FetchError(_rate_limit_message("X GraphQL", response))
        if response.status_code >= 400:
            raise FetchError(f"X GraphQL returned HTTP {response.status_code}: {response.text[:300]}")
        payload = self._json(response, "X GraphQL")
        return parse_graphql_search(payload)[: query.limit]

    def fetch(self, url: str) -> PageContent | None:
        return None
