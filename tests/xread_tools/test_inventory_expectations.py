"""Inventory keys must identify individual obligations, including repeated manual IDs."""
import json
from pathlib import Path


def test_inventory_keys_are_unique():
    rows = json.loads(Path(__file__).with_name('expected_changes.json').read_text())['entries']
    keys = [(r['path'], r['kind'], json.dumps(r['key'], sort_keys=True)) for r in rows]
    assert len(keys) == len(set(keys))


def test_inventory_binds_frozen_rows_and_preservation_controls():
    rows = json.loads(Path(__file__).with_name('expected_changes.json').read_text())['entries']
    positions = [r for r in rows if r['path'].endswith('/positions.jsonl')]
    assert len(positions) == 608
    assert sum(r['owning_slice'] != 'preserve' for r in positions) == 249
    assert any(r['path'].endswith('/legacy_producer.rs') and r['line'] == 92 for r in rows)
    assert sum(r['kind'] == 'matrix_row' for r in rows) == 45
    assert all(r['owning_slice'] == 'preserve' for r in rows if '/mcp/golden/' in r['path'])
    assert any(r['path'].endswith('/J2.java') and r['before_assertion'] == 'EXPECT b:binding-write:J-01' for r in rows)
    represented = {r['path'] for r in rows}
    assert all(str(p.relative_to(Path(__file__).resolve().parents[2])) in represented for p in Path(__file__).resolve().parents[1].glob('fixtures/dfg_xread/goldens/**/*.jsonl'))
