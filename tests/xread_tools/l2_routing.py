"""Explicit mixed-state routing; no frozen expectation is rewritten."""
import json
from pathlib import Path
from fixture_root import fixture_root
from s0b_locks import load_lock


def load_routing(path):
    data = fixture_root()
    route = json.loads(Path(path).read_text())
    completed = load_lock('completed_slices.json')['completed']
    allocation = load_lock('slice_allocation.json')['allocations']
    owners = load_lock('l2_allocation.json')
    if route['completed'] != completed: raise ValueError('routing/completed-slice mismatch')
    for key, filename in [('rows', 'rows.jsonl'), ('spans', 'span_rows.jsonl'), ('issues', 'anchors_issue.jsonl')]:
        rows = list(map(json.loads, (data / filename).read_text().splitlines()))
        ids = {r['id'] for r in rows}
        if set(route[key]) != ids or not set(route[key].values()) <= {'main', 'fixed'}:
            raise ValueError(f'incomplete or invalid {key} routing')
        red_ids = {r['id'] for r in rows if key != 'rows' or r['tag'] == 'RED'}
        if set(owners[key]) != red_ids:
            raise ValueError(f'incomplete {key} ownership')
        for row in rows:
            if route[key][row['id']] != 'fixed': continue
            positions = owners[key].get(row['id'], [])
            # Empty mappings are historical RED labels outside the allocated L1 RED set.
            # They cannot gain fixed-mode leniency without a reviewed ownership addition.
            if not positions or not all(allocation.get(i) in completed for i in positions):
                raise ValueError(f"{row['id']}: fixed requires RED ownership in completed slices")
    anchors = {r['id'] for r in json.loads((data / 'anchors.json').read_text())['anchors']} | set(route['issues'])
    if set(route['anchors']) != anchors or any(route['anchors'][i] != (route['rows'] | route['issues'])[i] for i in anchors):
        raise ValueError('anchor routing mismatch')
    return route
