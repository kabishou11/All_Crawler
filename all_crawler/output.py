from __future__ import annotations

import csv
import json
from pathlib import Path
from typing import Iterable, Sequence

from all_crawler.models import SearchResult


def ensure_output_dir(path: str | Path) -> Path:
    target = Path(path).expanduser()
    target.mkdir(parents=True, exist_ok=True)
    return target


def write_json(path: str | Path, results: Sequence[SearchResult]) -> Path:
    target = Path(path)
    target.parent.mkdir(parents=True, exist_ok=True)
    payload = [item.to_dict() for item in results]
    target.write_text(json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return target


def write_csv(path: str | Path, results: Sequence[SearchResult]) -> Path:
    target = Path(path)
    target.parent.mkdir(parents=True, exist_ok=True)
    fieldnames = ["platform", "title", "url", "snippet", "author", "published_at"]
    with target.open("w", encoding="utf-8-sig", newline="") as handle:
        writer = csv.DictWriter(handle, fieldnames=fieldnames)
        writer.writeheader()
        for item in results:
            writer.writerow({name: getattr(item, name) or "" for name in fieldnames})
    return target


def render_table(results: Iterable[SearchResult], limit: int = 20) -> str:
    rows = list(results)[:limit]
    if not rows:
        return "(no results)"
    lines = []
    for index, item in enumerate(rows, start=1):
        title = item.title.replace("\n", " ")[:80]
        lines.append(f"{index:>3}. [{item.platform}] {title}\n      {item.url}")
    return "\n".join(lines)
