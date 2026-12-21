"""Configuration loading, validation, environment expansion, and masking.

Precedence, from lowest to highest:

1. Built-in defaults (``AppConfig`` and its nested dataclasses)
2. ``config.example.yaml`` is never loaded automatically; it is a template only
3. ``./config.yaml`` (or ``--config PATH`` / ``$ALL_CRAWLER_CONFIG``)
4. ``${VAR}`` / ``${VAR:-default}`` placeholders expand from the environment,
   which may be populated by a ``.env`` file in the working directory (existing
   environment variables always win over ``.env``).
"""

from __future__ import annotations

import math
import os
import re
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

import yaml

from all_crawler.exceptions import ConfigError

_ENV_PATTERN = re.compile(r"\$\{([A-Z0-9_]+)(?::-([^}]*))?\}")
_EMPTY_SENTINELS = {"", "null", "None", "none"}
_TRUE_VALUES = {"1", "true", "yes", "on"}
_FALSE_VALUES = {"0", "false", "no", "off"}

DEFAULT_USER_AGENT = (
    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 "
    "(KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36"
)
DEFAULT_BING_URL = "https://www.bing.com/search"
DEFAULT_YAHOO_URL = "https://search.yahoo.com/search"
DEFAULT_X_API_BASE = "https://api.twitter.com/2"
DEFAULT_X_GRAPHQL_ENDPOINT = "https://twitter.com/i/api/graphql"
DEFAULT_X_SEARCH_QUERY_ID = "tUJgNbJvuiieOXvq7OmHwA"

ERROR_SENTINELS = _EMPTY_SENTINELS


@dataclass(slots=True)
class BrowserConfig:
    headless: bool = True
    timeout_seconds: int = 20
    window_width: int = 1280
    window_height: int = 720
    chrome_binary: str | None = None
    chromedriver: str | None = None
    no_sandbox: bool = False


@dataclass(slots=True)
class BingConfig:
    base_url: str = DEFAULT_BING_URL
    regions: list[str] = field(default_factory=lambda: ["US"])
    max_pages: int = 3
    follow_links: bool = False


@dataclass(slots=True)
class YahooConfig:
    base_url: str = DEFAULT_YAHOO_URL
    language: str = "en"
    region: str = "US"
    max_pages: int = 3
    follow_links: bool = False


@dataclass(slots=True)
class XConfig:
    mode: str = "api"
    api_base: str = DEFAULT_X_API_BASE
    bearer_token: str = ""
    cookie: str = ""
    web_bearer: str = ""
    graphql_endpoint: str = DEFAULT_X_GRAPHQL_ENDPOINT
    search_query_id: str = DEFAULT_X_SEARCH_QUERY_ID


@dataclass(slots=True)
class XhsConfig:
    enabled: bool = False
    plugin_module: str = ""
    plugin_path: str = ""
    cookie: str = ""


@dataclass(slots=True)
class AppConfig:
    output_dir: str = "./output"
    request_delay_seconds: float = 1.0
    user_agent: str = DEFAULT_USER_AGENT
    browser: BrowserConfig = field(default_factory=BrowserConfig)
    bing: BingConfig = field(default_factory=BingConfig)
    yahoo: YahooConfig = field(default_factory=YahooConfig)
    x: XConfig = field(default_factory=XConfig)
    xhs: XhsConfig = field(default_factory=XhsConfig)
    source_path: str | None = None


def _parse_dotenv_line(raw: str) -> tuple[str, str] | None:
    line = raw.strip().lstrip("\ufeff")
    if not line or line.startswith("#") or "=" not in line:
        return None
    key, _, value = line.partition("=")
    key = key.strip()
    if key.startswith("export "):
        key = key[len("export ") :].strip()
    if not key:
        return None
    value = value.strip()
    if value[:1] in {'"', "'"} and value[-1:] == value[:1] and len(value) >= 2:
        quote, value = value[0], value[1:-1]
        if quote == '"':
            value = value.replace("\\n", "\n").replace('\\"', '"')
        return key, value
    # Unquoted values may carry an inline comment: KEY=value  # note
    for marker in (" #", "\t#"):
        if marker in value:
            value = value.split(marker, 1)[0]
    return key, value.strip()


def load_env_file(path: Path) -> None:
    """Load ``KEY=VALUE`` pairs into ``os.environ`` without overriding existing keys.

    Supports ``export KEY=value``, single/double quoted values, inline comments
    on unquoted values, and a UTF-8 BOM.
    """
    if not path.is_file():
        return
    for raw in path.read_text(encoding="utf-8-sig").splitlines():
        parsed = _parse_dotenv_line(raw)
        if parsed is None:
            continue
        key, value = parsed
        if key not in os.environ:
            os.environ[key] = value


def expand_env_value(value: Any) -> Any:
    if isinstance(value, str):

        def repl(match: re.Match[str]) -> str:
            name, default = match.group(1), match.group(2)
            found = os.environ.get(name)
            if found is None:
                return "" if default is None else default
            return found

        return _ENV_PATTERN.sub(repl, value)
    if isinstance(value, list):
        return [expand_env_value(item) for item in value]
    if isinstance(value, dict):
        return {key: expand_env_value(item) for key, item in value.items()}
    return value


def _clean_optional(value: Any, name: str = "value") -> str:
    if value is None:
        return ""
    if isinstance(value, (dict, list, tuple, set)):
        raise ConfigError(f"{name} must be a string, got {type(value).__name__}")
    text = str(value).strip()
    return "" if text in _EMPTY_SENTINELS else text


def _as_bool(value: Any, default: bool, name: str) -> bool:
    if value is None or value == "":
        return default
    if isinstance(value, bool):
        return value
    text = str(value).strip().lower()
    if text in _TRUE_VALUES:
        return True
    if text in _FALSE_VALUES:
        return False
    raise ConfigError(f"{name} must be a boolean (true/false), got {value!r}")


def _as_int(value: Any, default: int, name: str, *, minimum: int | None = None, maximum: int | None = None) -> int:
    if value is None or value == "":
        return default
    if isinstance(value, bool) or isinstance(value, float):
        raise ConfigError(f"{name} must be an integer, got {value!r}")
    try:
        parsed = int(value)
    except (TypeError, ValueError) as exc:
        raise ConfigError(f"{name} must be an integer, got {value!r}") from exc
    return _check_range(parsed, name, minimum, maximum)


def _as_float(
    value: Any, default: float, name: str, *, minimum: float | None = None, maximum: float | None = None
) -> float:
    if value is None or value == "":
        return default
    if isinstance(value, bool):
        raise ConfigError(f"{name} must be a number, got {value!r}")
    try:
        parsed = float(value)
    except (TypeError, ValueError) as exc:
        raise ConfigError(f"{name} must be a number, got {value!r}") from exc
    if not math.isfinite(parsed):
        raise ConfigError(f"{name} must be a finite number, got {value!r}")
    return _check_range(parsed, name, minimum, maximum)


def _check_range(value: Any, name: str, minimum: float | None, maximum: float | None) -> Any:
    if minimum is not None and value < minimum:
        raise ConfigError(f"{name} must be >= {minimum}, got {value!r}")
    if maximum is not None and value > maximum:
        raise ConfigError(f"{name} must be <= {maximum}, got {value!r}")
    return value


def _section(data: dict[str, Any], key: str) -> dict[str, Any]:
    value = data.get(key)
    if value is None:
        return {}
    if not isinstance(value, dict):
        raise ConfigError(f"{key} must be a mapping, got {type(value).__name__}")
    return value


def _browser_from(data: dict[str, Any]) -> BrowserConfig:
    return BrowserConfig(
        headless=_as_bool(data.get("headless"), True, "browser.headless"),
        timeout_seconds=_as_int(data.get("timeout_seconds"), 20, "browser.timeout_seconds", minimum=1, maximum=600),
        window_width=_as_int(data.get("window_width"), 1280, "browser.window_width", minimum=200, maximum=10000),
        window_height=_as_int(data.get("window_height"), 720, "browser.window_height", minimum=200, maximum=10000),
        chrome_binary=_clean_optional(data.get("chrome_binary"), "browser.chrome_binary") or None,
        chromedriver=_clean_optional(data.get("chromedriver"), "browser.chromedriver") or None,
        no_sandbox=_as_bool(data.get("no_sandbox"), False, "browser.no_sandbox"),
    )


def _regions(value: Any, name: str) -> list[str]:
    if value is None or value == "" or value == []:
        return ["US"]
    if isinstance(value, str):
        items = [item.strip() for item in value.split(",")]
    elif isinstance(value, (list, tuple)):
        items = [str(item).strip() for item in value]
    else:
        raise ConfigError(f"{name} must be a list or comma-separated string, got {value!r}")
    cleaned = [item for item in items if item]
    if not cleaned:
        raise ConfigError(f"{name} must contain at least one region")
    return cleaned


def _bing_from(data: dict[str, Any]) -> BingConfig:
    return BingConfig(
        base_url=_clean_optional(data.get("base_url"), "bing.base_url") or DEFAULT_BING_URL,
        regions=_regions(data.get("regions"), "bing.regions"),
        max_pages=_as_int(data.get("max_pages"), 3, "bing.max_pages", minimum=1, maximum=50),
        follow_links=_as_bool(data.get("follow_links"), False, "bing.follow_links"),
    )


def _yahoo_from(data: dict[str, Any]) -> YahooConfig:
    return YahooConfig(
        base_url=_clean_optional(data.get("base_url"), "yahoo.base_url") or DEFAULT_YAHOO_URL,
        language=_clean_optional(data.get("language"), "yahoo.language") or "en",
        region=_clean_optional(data.get("region"), "yahoo.region") or "US",
        max_pages=_as_int(data.get("max_pages"), 3, "yahoo.max_pages", minimum=1, maximum=50),
        follow_links=_as_bool(data.get("follow_links"), False, "yahoo.follow_links"),
    )


def _x_from(data: dict[str, Any]) -> XConfig:
    mode = (_clean_optional(data.get("mode"), "x.mode") or "api").lower()
    if mode not in {"api", "cookie"}:
        raise ConfigError("x.mode must be 'api' or 'cookie'")
    return XConfig(
        mode=mode,
        api_base=_clean_optional(data.get("api_base"), "x.api_base") or DEFAULT_X_API_BASE,
        bearer_token=_clean_optional(data.get("bearer_token"), "x.bearer_token"),
        cookie=_clean_optional(data.get("cookie"), "x.cookie"),
        web_bearer=_clean_optional(data.get("web_bearer"), "x.web_bearer"),
        graphql_endpoint=_clean_optional(data.get("graphql_endpoint"), "x.graphql_endpoint") or DEFAULT_X_GRAPHQL_ENDPOINT,
        search_query_id=_clean_optional(data.get("search_query_id"), "x.search_query_id") or DEFAULT_X_SEARCH_QUERY_ID,
    )


def _xhs_from(data: dict[str, Any]) -> XhsConfig:
    return XhsConfig(
        enabled=_as_bool(data.get("enabled"), False, "xhs.enabled"),
        plugin_module=_clean_optional(data.get("plugin_module"), "xhs.plugin_module"),
        plugin_path=_clean_optional(data.get("plugin_path"), "xhs.plugin_path"),
        cookie=_clean_optional(data.get("cookie"), "xhs.cookie"),
    )


def config_from_mapping(data: dict[str, Any], source_path: str | None = None) -> AppConfig:
    if data is None:
        data = {}
    if not isinstance(data, dict):
        raise ConfigError("config root must be a mapping")
    data = expand_env_value(data)
    return AppConfig(
        output_dir=_clean_optional(data.get("output_dir"), "output_dir") or "./output",
        request_delay_seconds=_as_float(
            data.get("request_delay_seconds"), 1.0, "request_delay_seconds", minimum=0.0, maximum=300.0
        ),
        user_agent=_clean_optional(data.get("user_agent"), "user_agent") or DEFAULT_USER_AGENT,
        browser=_browser_from(_section(data, "browser")),
        bing=_bing_from(_section(data, "bing")),
        yahoo=_yahoo_from(_section(data, "yahoo")),
        x=_x_from(_section(data, "x")),
        xhs=_xhs_from(_section(data, "xhs")),
        source_path=source_path,
    )


def load_yaml_file(path: Path) -> dict[str, Any]:
    try:
        text = path.read_text(encoding="utf-8")
    except OSError as exc:
        raise ConfigError(f"could not read config file {path}: {exc}") from exc
    try:
        loaded = yaml.safe_load(text) or {}
    except yaml.YAMLError as exc:
        raise ConfigError(f"could not parse YAML in {path}: {exc}") from exc
    if not isinstance(loaded, dict):
        raise ConfigError(f"{path} must contain a YAML mapping")
    return loaded


def discover_config_path(explicit: str | None = None) -> Path | None:
    if explicit:
        path = Path(explicit).expanduser()
        if not path.is_file():
            raise ConfigError(f"config file not found: {path}")
        return path
    env_path = os.environ.get("ALL_CRAWLER_CONFIG")
    if env_path:
        path = Path(env_path).expanduser()
        if not path.is_file():
            raise ConfigError(f"ALL_CRAWLER_CONFIG not found: {path}")
        return path
    cwd = Path.cwd() / "config.yaml"
    if cwd.is_file():
        return cwd
    return None


def load_config(explicit: str | None = None, load_dotenv: bool = True) -> AppConfig:
    if load_dotenv:
        load_env_file(Path.cwd() / ".env")
    path = discover_config_path(explicit)
    if path is None:
        return config_from_mapping({}, source_path=None)
    return config_from_mapping(load_yaml_file(path), source_path=str(path))


def mask_secret(value: str | None) -> str:
    if not value:
        return ""
    if len(value) <= 8:
        return "***"
    return f"{value[:2]}***{value[-2:]}"


def public_view(config: AppConfig) -> dict[str, Any]:
    """Return the full config as a dict with every secret masked."""
    return {
        "source_path": config.source_path,
        "output_dir": config.output_dir,
        "request_delay_seconds": config.request_delay_seconds,
        "browser": {
            "headless": config.browser.headless,
            "timeout_seconds": config.browser.timeout_seconds,
            "window_width": config.browser.window_width,
            "window_height": config.browser.window_height,
            "chrome_binary": config.browser.chrome_binary,
            "chromedriver": config.browser.chromedriver,
            "no_sandbox": config.browser.no_sandbox,
        },
        "bing": {
            "base_url": config.bing.base_url,
            "regions": config.bing.regions,
            "max_pages": config.bing.max_pages,
            "follow_links": config.bing.follow_links,
        },
        "yahoo": {
            "base_url": config.yahoo.base_url,
            "language": config.yahoo.language,
            "region": config.yahoo.region,
            "max_pages": config.yahoo.max_pages,
            "follow_links": config.yahoo.follow_links,
        },
        "x": {
            "mode": config.x.mode,
            "api_base": config.x.api_base,
            "bearer_token": mask_secret(config.x.bearer_token),
            "cookie": mask_secret(config.x.cookie),
            "web_bearer": mask_secret(config.x.web_bearer),
            "graphql_endpoint": config.x.graphql_endpoint,
            "search_query_id": config.x.search_query_id,
        },
        "xhs": {
            "enabled": config.xhs.enabled,
            "plugin_module": config.xhs.plugin_module or None,
            "plugin_path": config.xhs.plugin_path or None,
            "cookie": mask_secret(config.xhs.cookie),
        },
    }
