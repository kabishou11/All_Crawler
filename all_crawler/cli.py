"""Command line interface.

Exit codes:

* ``0`` — success (including ``--help`` and ``--version``)
* ``1`` — runtime failure (network, auth, adapter, plugin not configured)
* ``2`` — usage or configuration error (bad arguments, invalid query, bad config)
"""

from __future__ import annotations

import argparse
import json
import sys
from collections.abc import Sequence
from typing import Any

from all_crawler import __version__
from all_crawler.config import public_view
from all_crawler.demo import all_demo_results, demo_results
from all_crawler.doctor import collect_doctor, format_doctor
from all_crawler.exceptions import AllCrawlerError, QueryError
from all_crawler.output import csv_text, render_table, write_csv, write_json
from all_crawler.toolkit import Toolkit

EXIT_OK = 0
EXIT_ERROR = 1
EXIT_USAGE = 2


def _add_config_option(parser: argparse.ArgumentParser) -> None:
    parser.add_argument(
        "--config",
        metavar="PATH",
        default=argparse.SUPPRESS,
        help="Path to YAML config (default: ./config.yaml if present)",
    )


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="all-crawler",
        description=(
            "Search Bing, Yahoo, and authenticated X. Xiaohongshu is an optional plugin. "
            "Use --dry-run to print planned requests without touching the network. "
            "A learning-oriented toolkit; it never bypasses CAPTCHAs or anti-bot systems."
        ),
    )
    _add_config_option(parser)
    parser.add_argument("--version", action="version", version=__version__)
    sub = parser.add_subparsers(dest="command", metavar="COMMAND")

    adapters = sub.add_parser("adapters", help="List built-in and optional adapters")
    _add_config_option(adapters)
    adapters.add_argument("--json", action="store_true", dest="as_json", help="Print adapter metadata as JSON")

    search = sub.add_parser("search", help="Run a search")
    _add_config_option(search)
    search.add_argument("platform", help="bing | yahoo | x | xhs")
    search.add_argument("query", help="Search text")
    search.add_argument("--limit", type=int, default=10, help="Maximum results (1-1000, default 10)")
    search.add_argument("--region", help="Region code (Bing cc / Yahoo region)")
    search.add_argument("--language", help="Yahoo language code (vl=lang_<code>)")
    search.add_argument("--since", help="Start bound: YYYYMMDD (Bing daterange) or YYYY-MM-DD / ISO-8601 (X API start_time)")
    search.add_argument("--until", help="End bound: YYYYMMDD (Bing daterange) or YYYY-MM-DD / ISO-8601 (X API end_time)")
    search.add_argument("--dry-run", action="store_true", help="Print planned requests; no network calls")
    search.add_argument("--follow-links", action="store_true", help="Also fetch each result page for title/snippet")
    search.add_argument("--format", choices=("table", "json", "csv"), default="table")
    search.add_argument("--out", metavar="PATH", help="Write JSON or CSV to this path")

    show = sub.add_parser("config", help="Show loaded config with secrets masked")
    _add_config_option(show)
    show.add_argument("--json", action="store_true", dest="as_json", help="Print JSON instead of a flat table")

    doctor = sub.add_parser("doctor", help="Check Chrome, chromedriver, config, and credential readiness")
    _add_config_option(doctor)
    doctor.add_argument("--json", action="store_true", dest="as_json", help="Print the report as JSON")

    demo = sub.add_parser("demo", help="Offline parser demo from bundled fixtures (no network, no Chrome)")
    demo.add_argument("--platform", choices=("bing", "yahoo", "x", "all"), default="all")
    demo.add_argument("--limit", type=int, default=10)
    demo.add_argument("--format", choices=("table", "json", "csv"), default="table")

    mcp = sub.add_parser("mcp", help="Start the stdio MCP server")
    _add_config_option(mcp)
    return parser


def _flatten(view: dict[str, Any], prefix: str = "") -> list[tuple[str, Any]]:
    rows: list[tuple[str, Any]] = []
    for key, value in view.items():
        name = f"{prefix}{key}"
        if isinstance(value, dict):
            rows.extend(_flatten(value, f"{name}."))
        else:
            rows.append((name, value))
    return rows


def _display_value(value: Any) -> str:
    if value is None:
        return "-"
    if isinstance(value, bool):
        return "true" if value else "false"
    if isinstance(value, (list, dict)):
        return json.dumps(value, ensure_ascii=False)
    return str(value)


def _print_config(view: dict[str, Any], as_json: bool) -> None:
    if as_json:
        print(json.dumps(view, ensure_ascii=False, indent=2))
        return
    for key, value in _flatten(view):
        print(f"{key:<38} {_display_value(value)}")


def _print_results(results: Sequence[Any], fmt: str, out: str | None) -> None:
    if out:
        target = str(out)
        if fmt == "csv" or target.lower().endswith(".csv"):
            path = write_csv(target, results)
        else:
            path = write_json(target, results)
        print(path)
        return
    if fmt == "json":
        print(json.dumps([item.to_dict() for item in results], ensure_ascii=False, indent=2))
        return
    if fmt == "csv":
        sys.stdout.write(csv_text(results))
        return
    print(render_table(results))


def run(argv: Sequence[str] | None = None) -> int:
    parser = build_parser()
    try:
        args = parser.parse_args(list(argv) if argv is not None else None)
    except SystemExit as exc:
        code = exc.code
        if code in (None, 0):
            return EXIT_OK
        return int(code) if isinstance(code, int) else EXIT_USAGE
    if not args.command:
        parser.print_help()
        return EXIT_OK
    config_path = getattr(args, "config", None)

    if args.command == "demo":
        if args.limit < 1:
            print("error: --limit must be >= 1", file=sys.stderr)
            return EXIT_USAGE
        try:
            results = all_demo_results() if args.platform == "all" else demo_results(args.platform)
        except AllCrawlerError as exc:
            print(f"error: {exc}", file=sys.stderr)
            return EXIT_ERROR
        _print_results(results[: args.limit], args.format, None)
        return EXIT_OK

    if args.command == "mcp":
        from all_crawler.mcp_server import run_stdio

        try:
            run_stdio(config_path=config_path)
        except AllCrawlerError as exc:
            print(f"error: {exc}", file=sys.stderr)
            return EXIT_USAGE
        return EXIT_OK

    try:
        toolkit = Toolkit.from_path(config_path)
    except AllCrawlerError as exc:
        print(f"error: {exc}", file=sys.stderr)
        return EXIT_USAGE

    if args.command == "adapters":
        rows = toolkit.adapters()
        if args.as_json:
            print(json.dumps(rows, ensure_ascii=False, indent=2))
        else:
            for row in rows:
                print(f"{row['name']:10} {row['status']:18} {row['notes']}")
        return EXIT_OK

    if args.command == "config":
        _print_config(public_view(toolkit.config), args.as_json)
        return EXIT_OK

    if args.command == "doctor":
        report = collect_doctor(toolkit.config)
        if args.as_json:
            print(json.dumps(report, ensure_ascii=False, indent=2))
        else:
            print(format_doctor(report))
        return EXIT_OK

    if args.command == "search":
        try:
            results = toolkit.search(
                args.platform,
                args.query,
                limit=args.limit,
                region=args.region,
                language=args.language,
                since=args.since,
                until=args.until,
                dry_run=args.dry_run,
                follow_links=args.follow_links,
            )
        except QueryError as exc:
            print(f"error: {exc}", file=sys.stderr)
            return EXIT_USAGE
        except AllCrawlerError as exc:
            print(f"error: {exc}", file=sys.stderr)
            return EXIT_ERROR
        _print_results(results, args.format, args.out)
        return EXIT_OK

    parser.print_help()
    return EXIT_OK


def main(argv: Sequence[str] | None = None) -> int:
    return run(argv)


if __name__ == "__main__":
    raise SystemExit(main())
