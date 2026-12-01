from __future__ import annotations

import os
import re
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

import yaml

from all_crawler.exceptions import ConfigError

_ENV_PATTERN = re.compile(r"\$\{([A-Z0-9_]+)(?::-([^}]*))?\}")
_EMPTY_SENTINELS = {"", "null", "None", "none"}
DEFAULT_USER_AGENT = (
    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 "
    "(KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36"
)


@dataclass(slots=True)
class BrowserConfig:
    headless: bool = True
    timeout_seconds: int = 20
    window_width: int = 1280
    window_height: int = 720
    chrome_binary: str | None = None
    chromedriver: str | None = None


@dataclass(slots=True)
class BingConfig:
    base_url: str = "https://www.bing.com/search"
    regions: list[str] = field(default_factory=lambda: ["US"])
    max_pages: int = 3
    follow_links: bool = False


@dataclass(slots=True)
class YahooConfig:
    base_url: str = "https://search.yahoo.com/search"
    language: str = "en"
    region: str = "US"
    max_pages: int = 3
    follow_links: bool = False


@dataclass(slots=True)
class XConfig:
    mode: str = "api"
    api_base: str = "https://api.twitter.com/2"
    bearer_token: str = ""
    cookie: str = ""
    web_bearer: str = ""
    graphql_endpoint: str = "https://twitter.com/i/api/graphql"
    search_query_id: str = "tUJgNbJvuiieOXvq7OmHwA"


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
    user_agent: str = (
        "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 "
        "(KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36"
    )
    browser: BrowserConfig = field(default_factory=BrowserConfig)
    bing: BingConfig = field(default_factory=BingConfig)
    yahoo: YahooConfig = field(default_factory=YahooConfig)
    x: XConfig = field(default_factory=XConfig)
    xhs: XhsConfig = field(default_factory=XhsConfig)
    source_path: str | None = None


def load_env_file(path: Path) -> None:
    if not path.is_file():
        return
    for raw in path.read_text(encoding="utf-8").splitlines():
        line = raw.strip()
        if not line or line.startswith("#") or "=" not in line:
            continue
        key, _, value = line.partition("=")
        key = key.strip()
        value = value.strip().strip("'").strip('"')
        if key and key not in os.environ:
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


def _clean_optional(value: str | None) -> str:
    if value is None:
        return ""
    text = str(value).strip()
    return "" if text in _EMPTY_SENTINELS else text


def _as_bool(value: Any, default: bool) -> bool:
    if value is None:
        return default
    if isinstance(value, bool):
        return value
    return str(value).strip().lower() in {"1", "true", "yes", "on"}


def _as_int(value: Any, default: int) -> int:
    if value is None or value == "":
        return default
    return int(value)


def _as_float(value: Any, default: float) -> float:
    if value is None or value == "":
        return default
    return float(value)


def _browser_from(data: dict[str, Any]) -> BrowserConfig:
    return BrowserConfig(
        headless=_as_bool(data.get("headless"), True),
        timeout_seconds=_as_int(data.get("timeout_seconds"), 20),
        window_width=_as_int(data.get("window_width"), 1280),
        window_height=_as_int(data.get("window_height"), 720),
        chrome_binary=_clean_optional(data.get("chrome_binary")) or None,
        chromedriver=_clean_optional(data.get("chromedriver")) or None,
    )


def _bing_from(data: dict[str, Any]) -> BingConfig:
    regions = data.get("regions") or ["US"]
    if isinstance(regions, str):
        regions = [item.strip() for item in regions.split(",") if item.strip()]
    return BingConfig(
        base_url=_clean_optional(data.get("base_url")) or "https://www.bing.com/search",
        regions=list(regions),
        max_pages=max(1, _as_int(data.get("max_pages"), 3)),
        follow_links=_as_bool(data.get("follow_links"), False),
    )


def _yahoo_from(data: dict[str, Any]) -> YahooConfig:
    return YahooConfig(
        base_url=_clean_optional(data.get("base_url")) or "https://search.yahoo.com/search",
        language=_clean_optional(data.get("language")) or "en",
        region=_clean_optional(data.get("region")) or "US",
        max_pages=max(1, _as_int(data.get("max_pages"), 3)),
        follow_links=_as_bool(data.get("follow_links"), False),
    )


def _x_from(data: dict[str, Any]) -> XConfig:
    mode = (_clean_optional(data.get("mode")) or "api").lower()
    if mode not in {"api", "cookie"}:
        raise ConfigError("x.mode must be 'api' or 'cookie'")
    return XConfig(
        mode=mode,
        api_base=_clean_optional(data.get("api_base")) or "https://api.twitter.com/2",
        bearer_token=_clean_optional(data.get("bearer_token")),
        cookie=_clean_optional(data.get("cookie")),
        web_bearer=_clean_optional(data.get("web_bearer")),
        graphql_endpoint=_clean_optional(data.get("graphql_endpoint"))
        or "https://twitter.com/i/api/graphql",
        search_query_id=_clean_optional(data.get("search_query_id"))
        or "tUJgNbJvuiieOXvq7OmHwA",
    )


def _xhs_from(data: dict[str, Any]) -> XhsConfig:
    return XhsConfig(
        enabled=_as_bool(data.get("enabled"), False),
        plugin_module=_clean_optional(data.get("plugin_module")),
        plugin_path=_clean_optional(data.get("plugin_path")),
        cookie=_clean_optional(data.get("cookie")),
    )


def config_from_mapping(data: dict[str, Any], source_path: str | None = None) -> AppConfig:
    data = expand_env_value(data or {})
    if not isinstance(data, dict):
        raise ConfigError("config root must be a mapping")
    return AppConfig(
        output_dir=_clean_optional(data.get("output_dir")) or "./output",
        request_delay_seconds=max(0.0, _as_float(data.get("request_delay_seconds"), 1.0)),
        user_agent=_clean_optional(data.get("user_agent")) or DEFAULT_USER_AGENT,
        browser=_browser_from(data.get("browser") or {}),
        bing=_bing_from(data.get("bing") or {}),
        yahoo=_yahoo_from(data.get("yahoo") or {}),
        x=_x_from(data.get("x") or {}),
        xhs=_xhs_from(data.get("xhs") or {}),
        source_path=source_path,
    )


def load_yaml_file(path: Path) -> dict[str, Any]:
    text = path.read_text(encoding="utf-8")
    loaded = yaml.safe_load(text) or {}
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
        example = Path.cwd() / "config.example.yaml"
        data: dict[str, Any] = {}
        if example.is_file():
            data = load_yaml_file(example)
        return config_from_mapping(data, source_path=str(example) if example.is_file() else None)
    return config_from_mapping(load_yaml_file(path), source_path=str(path))


def mask_secret(value: str | None) -> str:
    if not value:
        return ""
    if len(value) <= 8:
        return "***"
    return f"{value[:2]}***{value[-2:]}"


def public_view(config: AppConfig) -> dict[str, Any]:
    return {
        "source_path": config.source_path,
        "output_dir": config.output_dir,
        "request_delay_seconds": config.request_delay_seconds,
        "browser": {
            "headless": config.browser.headless,
            "timeout_seconds": config.browser.timeout_seconds,
        },
        "bing": {
            "base_url": config.bing.base_url,
            "regions": config.bing.regions,
            "max_pages": config.bing.max_pages,
        },
        "yahoo": {
            "base_url": config.yahoo.base_url,
            "max_pages": config.yahoo.max_pages,
        },
        "x": {
            "mode": config.x.mode,
            "api_base": config.x.api_base,
            "bearer_token": mask_secret(config.x.bearer_token),
            "cookie": mask_secret(config.x.cookie),
            "web_bearer": mask_secret(config.x.web_bearer),
        },
        "xhs": {
            "enabled": config.xhs.enabled,
            "plugin_module": config.xhs.plugin_module or None,
            "plugin_path": config.xhs.plugin_path or None,
            "cookie": mask_secret(config.xhs.cookie),
        },
    }
