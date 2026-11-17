"""Explicit mixed-state routing; no frozen expectation is rewritten."""
import json
from pathlib import Path
from fixture_root import fixture_root


def load_routing(path):
    data = fixture_root()
    route = json.loads(Path(path).read_text())
    completed = json.loads(Path(__file__).with_name('completed_slices.json').read_text())['completed']
    if route['completed'] != completed: raise ValueError('routing/completed-slice mismatch')
    for key, filename in [('rows', 'rows.jsonl'), ('spans', 'span_rows.jsonl'), ('issues', 'anchors_issue.jsonl')]:
        ids = {r['id'] for r in map(json.loads, (data / filename).read_text().splitlines())}
        if set(route[key]) != ids or not set(route[key].values()) <= {'main', 'fixed'}:
            raise ValueError(f'incomplete or invalid {key} routing')
    anchors = {r['id'] for r in json.loads((data / 'anchors.json').read_text())['anchors']} | set(route['issues'])
    if set(route['anchors']) != anchors or any(route['anchors'][i] != (route['rows'] | route['issues'])[i] for i in anchors):
        raise ValueError('anchor routing mismatch')
    return route
