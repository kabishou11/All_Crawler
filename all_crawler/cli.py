from __future__ import annotations

import argparse
import json
import sys
from typing import Sequence

from all_crawler import __version__
from all_crawler.config import public_view
from all_crawler.exceptions import AllCrawlerError
from all_crawler.output import render_table, write_csv, write_json
from all_crawler.toolkit import Toolkit


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="all-crawler",
        description=(
            "Search Bing, Yahoo, and authenticated X. Xiaohongshu is an optional plugin. "
            "Use --dry-run to print planned requests without touching the network."
        ),
    )
    parser.add_argument("--config", help="Path to YAML config (default: ./config.yaml if present)")
    parser.add_argument("--version", action="store_true", help="Print version and exit")
    sub = parser.add_subparsers(dest="command")

    sub.add_parser("adapters", help="List built-in and optional adapters")

    search = sub.add_parser("search", help="Run a search")
    search.add_argument("platform", help="bing | yahoo | x | xhs")
    search.add_argument("query", help="Search text")
    search.add_argument("--limit", type=int, default=10)
    search.add_argument("--region")
    search.add_argument("--language")
    search.add_argument("--since", help="Bing daterange start YYYYMMDD")
    search.add_argument("--until", help="Bing daterange end YYYYMMDD")
    search.add_argument("--dry-run", action="store_true")
    search.add_argument("--follow-links", action="store_true")
    search.add_argument("--format", choices=("table", "json", "csv"), default="table")
    search.add_argument("--out", help="Write JSON or CSV to this path")

    show = sub.add_parser("config", help="Show loaded config with secrets masked")
    show.add_argument("--json", action="store_true", dest="as_json")

    sub.add_parser("mcp", help="Start the stdio MCP server")
    return parser


def _print_results(results, fmt: str, out: str | None) -> None:
    if out:
        if fmt == "csv" or str(out).endswith(".csv"):
            write_csv(out, results)
        else:
            write_json(out, results)
        print(out)
        return
    if fmt == "json":
        print(json.dumps([item.to_dict() for item in results], ensure_ascii=False, indent=2))
        return
    if fmt == "csv":
        print(_csv_stdout(results), end="")
        return
    print(render_table(results))


def _csv_stdout(results) -> str:
    import csv
    import io

    buffer = io.StringIO()
    writer = csv.DictWriter(
        buffer, fieldnames=["platform", "title", "url", "snippet", "author", "published_at"]
    )
    writer.writeheader()
    for item in results:
        writer.writerow(
            {
                "platform": item.platform,
                "title": item.title,
                "url": item.url,
                "snippet": item.snippet,
                "author": item.author or "",
                "published_at": item.published_at or "",
            }
        )
    return buffer.getvalue()


def run(argv: Sequence[str] | None = None) -> int:
    parser = build_parser()
    try:
        args = parser.parse_args(list(argv) if argv is not None else None)
    except SystemExit as exc:
        code = exc.code
        if code in (None, 0):
            return 0
        return int(code) if isinstance(code, int) else 2
    if args.version:
        print(__version__)
        return 0
    if not args.command:
        parser.print_help()
        return 0

    if args.command == "mcp":
        from all_crawler.mcp_server import run_stdio

        run_stdio(config_path=args.config)
        return 0

    try:
        toolkit = Toolkit.from_path(args.config)
    except AllCrawlerError as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2

    if args.command == "adapters":
        for row in toolkit.adapters():
            print(f"{row['name']:10} {row['status']:18} {row['notes']}")
        return 0

    if args.command == "config":
        view = public_view(toolkit.config)
        if args.as_json:
            print(json.dumps(view, ensure_ascii=False, indent=2))
        else:
            print(json.dumps(view, ensure_ascii=False, indent=2))
        return 0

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
        except AllCrawlerError as exc:
            print(f"error: {exc}", file=sys.stderr)
            return 1
        _print_results(results, args.format, args.out)
        return 0

    parser.print_help()
    return 0


def main(argv: Sequence[str] | None = None) -> int:
    return run(argv)


if __name__ == "__main__":
    raise SystemExit(main())
