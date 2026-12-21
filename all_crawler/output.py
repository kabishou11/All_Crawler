"""Result rendering and file output helpers."""

from __future__ import annotations

import csv
import io
import json
from collections.abc import Iterable, Sequence
from pathlib import Path

from all_crawler.models import SearchResult

CSV_FIELDS = ("platform", "title", "url", "snippet", "author", "published_at")


def ensure_output_dir(path: str | Path) -> Path:
    target = Path(path).expanduser()
    target.mkdir(parents=True, exist_ok=True)
    return target


def csv_text(results: Sequence[SearchResult]) -> str:
    buffer = io.StringIO()
    writer = csv.DictWriter(buffer, fieldnames=list(CSV_FIELDS))
    writer.writeheader()
    for item in results:
        writer.writerow({name: getattr(item, name) or "" for name in CSV_FIELDS})
    return buffer.getvalue()


def write_json(path: str | Path, results: Sequence[SearchResult]) -> Path:
    target = Path(path).expanduser()
    target.parent.mkdir(parents=True, exist_ok=True)
    payload = [item.to_dict() for item in results]
    target.write_text(json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return target


def write_csv(path: str | Path, results: Sequence[SearchResult]) -> Path:
    target = Path(path).expanduser()
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(csv_text(results), encoding="utf-8-sig", newline="")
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
