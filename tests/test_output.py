from pathlib import Path

from all_crawler.models import SearchResult
from all_crawler.output import render_table, write_csv, write_json


def test_json_and_csv_roundtrip(tmp_path: Path) -> None:
    results = [
        SearchResult(platform="bing", title="A", url="https://example.com/a", snippet="s"),
    ]
    json_path = write_json(tmp_path / "out.json", results)
    csv_path = write_csv(tmp_path / "out.csv", results)
    assert '"https://example.com/a"' in json_path.read_text(encoding="utf-8")
    csv_text = csv_path.read_text(encoding="utf-8")
    assert "bing" in csv_text
    table = render_table(results)
    assert "example.com/a" in table
