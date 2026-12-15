"""Explicit mixed-state routing; no frozen expectation is rewritten."""
import json
from pathlib import Path
from fixture_root import fixture_root
from s0b_locks import load_lock
from s1a_l2_effects import STAGED_EFFECT_SLICE, check_rows, decision_number, load_effects


def load_routing(path):
    route = json.loads(Path(path).read_text())
    completed = load_lock('completed_slices.json')['completed']
    validate_routing(route, completed)
    return route


def validate_routing(route, completed):
    data = fixture_root()
    effects = load_effects(data, completed=completed)
    allocation = load_lock('slice_allocation.json')['allocations']
    owners = load_lock('l2_allocation.json')
    if 'DEFERRED-818-REF' in completed: raise ValueError('decision 20 deferred positions cannot be admitted as a slice')
    if route['completed'] != completed: raise ValueError('routing/completed-slice mismatch')
    if 'S7' in completed and route['rows'].get('S135') != 'fixed':
        raise ValueError('S7 requires fixed S135')
    for key, filename in [('rows', 'rows.jsonl'), ('spans', 'span_rows.jsonl'), ('issues', 'anchors_issue.jsonl')]:
        rows = list(map(json.loads, (data / filename).read_text().splitlines()))
        if key == 'rows':
            rows = check_rows(rows, effects, published=True)
            for rid in effects:
                slice_name = STAGED_EFFECT_SLICE.get(rid, 'S1a')
                expected = 'fixed' if slice_name in completed else 'main'
                if route[key].get(rid) != expected:
                    raise ValueError(f'{rid}: decision {decision_number(rid)} requires {expected} routing')
        ids = {r['id'] for r in rows}
        if set(route[key]) != ids or not set(route[key].values()) <= {'main', 'fixed'}:
            raise ValueError(f'incomplete or invalid {key} routing')
        red_ids = {r['id'] for r in rows if key != 'rows' or r['tag'] == 'RED'}
        if set(owners[key]) != red_ids:
            raise ValueError(f'incomplete {key} ownership')
        for row in rows:
            if route[key][row['id']] != 'fixed': continue
            if key == 'rows' and row['id'] in effects: continue
            positions = owners[key].get(row['id'], [])
            # Empty mappings are historical RED labels outside the allocated L1 RED set.
            # They cannot gain fixed-mode leniency without a reviewed ownership addition.
            if not positions or not all(allocation.get(i) in completed for i in positions):
                raise ValueError(f"{row['id']}: fixed requires RED ownership in completed slices")
    anchors = {r['id'] for r in json.loads((data / 'anchors.json').read_text())['anchors']} | set(route['issues'])
    if set(route['anchors']) != anchors or any(route['anchors'][i] != (route['rows'] | route['issues'])[i] for i in anchors):
        raise ValueError('anchor routing mismatch')
