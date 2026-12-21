#!/usr/bin/env python3
"""Compatibility wrapper. Prefer: all-crawler search yahoo QUERY"""

from all_crawler.compat import run_legacy

if __name__ == "__main__":
    raise SystemExit(run_legacy("yahoo"))
