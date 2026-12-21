"""Thin wrappers so the original script names still work."""

from __future__ import annotations

import argparse
import sys

from all_crawler.cli import run as cli_run


def _legacy_parser(platform: str) -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description=f"Deprecated entry point. Prefer: all-crawler search {platform} QUERY",
    )
    parser.add_argument("--query", "-q", help="Search text")
    parser.add_argument("--limit", type=int, default=10)
    parser.add_argument("--region")
    parser.add_argument("--language")
    parser.add_argument("--follow-links", action="store_true")
    parser.add_argument("--dry-run", action="store_true")
    parser.add_argument("--config")
    parser.add_argument("positional_query", nargs="?", help="Search text (positional)")
    return parser


def run_legacy(platform: str, argv: list[str] | None = None) -> int:
    parser = _legacy_parser(platform)
    args = parser.parse_args(argv if argv is not None else sys.argv[1:])
    query = args.query or args.positional_query
    if not query:
        parser.print_help()
        print(
            f"\nThis file is a compatibility wrapper. Example:\n"
            f"  python {platform}_crawler.py --query 'example' --dry-run\n"
            f"  all-crawler search {platform} 'example' --dry-run\n",
            file=sys.stderr,
        )
        return 2
    cmd = ["search", platform, query, "--limit", str(args.limit)]
    if args.region:
        cmd.extend(["--region", args.region])
    if args.language:
        cmd.extend(["--language", args.language])
    if args.follow_links:
        cmd.append("--follow-links")
    if args.dry_run:
        cmd.append("--dry-run")
    if args.config:
        cmd = ["--config", args.config, *cmd]
    return cli_run(cmd)
