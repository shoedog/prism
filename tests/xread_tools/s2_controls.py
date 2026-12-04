"""Prospective S2 routing and custody of the completed C edge population."""
import hashlib
import json
from pathlib import Path

from l2_routing import validate_routing
from s0b_locks import load_lock
from s1a_l2_effects import S3B_IDS, S4A_IDS

HERE = Path(__file__).parent


def staging(product_slice="S2"):
    completed = load_lock('completed_slices.json')['completed']
    route = load_lock('l2_routes.json')
    validate_routing(route, completed)
    if product_slice not in ('S2', 'S3a', 'S3b', 'S4a','S4b'):
        raise ValueError('unknown staged product slice')
    if product_slice in completed:
        # Reconstruct the historical admission when replaying it after S3b.
        completed = completed[:completed.index(product_slice) + 1]
    completed = list(dict.fromkeys([*completed, 'S2', product_slice]))
    route['completed'] = completed
    owners = load_lock('l2_allocation.json')
    allocation = load_lock('slice_allocation.json')['allocations']
    for kind in ('rows', 'spans', 'issues'):
        for ident, positions in owners[kind].items():
            if positions:
                route[kind][ident] = 'fixed' if all(allocation[i] in completed for i in positions) else 'main'
    route['rows'].update(dict.fromkeys(S3B_IDS, 'fixed' if 'S3b' in completed else 'main'))
    route['rows'].update(dict.fromkeys(S4A_IDS, 'fixed' if 'S4a' in completed else 'main'))
    route['anchors'] = {i: (route['rows'] | route['issues'])[i] for i in route['anchors']}
    validate_routing(route, completed)
    return route


def edge_digest(edges):
    encoded = sorted(json.dumps(e, sort_keys=True, separators=(',', ':')) for e in edges)
    return hashlib.sha256(('\n'.join(encoded)+'\n').encode()).hexdigest()


def check_c_base(case, edges):
    pins = json.loads((HERE / 's2' / 's1a-c-edges.json').read_text())
    if edge_digest(edges) != pins[case]:
        raise ValueError('completed S1a base golden mismatch: '+case)
