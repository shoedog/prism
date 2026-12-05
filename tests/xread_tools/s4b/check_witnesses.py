"""Require behavioral base failures and compare every retained owner/token count."""
import hashlib
import json
from pathlib import Path
import re
import sys

T = Path(__file__).resolve().parents[1]


def witness_counts(raw, scope="witness"):
    pattern = scope + r' (\S+) (Manual|Query) (\d+\.\.\d+) exact=(\d+) covering=(\d+)'
    counts = {}
    for ident,route,owner,exact,cover in re.findall(pattern,raw):
        key = (ident,route,owner)
        if key in counts:
            raise ValueError('duplicate witness '+str(key))
        counts[key] = (int(exact),int(cover))
    return counts


def selections(raw, scope):
    result = {}
    for ident, route, owner, payload in re.findall(
            rf'\b{scope} (\S+) (Manual|Query) (\d+\.\.\d+) (\[.*\])$', raw, re.M):
        key = ident, route, owner
        if key in result:
            raise ValueError(f'duplicate {scope} {key}')
        spans = json.loads(payload)
        if any(len(span) != 8 for span in spans):
            raise ValueError(f'incomplete contribution identity {key}')
        result[key] = sorted(spans)
    return result


def baseline_digest(fixture, selected):
    payload = [[*key, spans] for key, spans in sorted(selected.items()) if key[0].split('@')[0] == fixture]
    return hashlib.sha256(json.dumps(payload, separators=(',', ':')).encode()).hexdigest()


def check_arm(raw, witnessed, inside, outside, regions):
    counts = witness_counts(raw)
    external = witness_counts(raw, 'outside')
    assert counts.keys() == inside and external.keys() == outside, 'witness owner coverage'
    counts.update(external)
    selected = selections(raw, 'selection')
    bundles = selections(raw, 'bundle')
    assert selected.keys() == counts.keys(), 'selection owner coverage'
    assert bundles.keys() == {k for k in counts if k[0] in regions}, 'bundle owner coverage'
    for key, spans in selected.items():
        ident = key[0]
        start = int(ident.split('@')[1])
        token = witnessed[ident][0]
        end = start + len(token.encode())
        assert all(a < end and start < b for a, b, *_ in spans), key
        exact = sum(s[:3] == [start, end, token] for s in spans)
        cover = sum(a <= start and end <= b for a, b, *_ in spans)
        assert counts[key] == (exact, cover), (key, counts[key], exact, cover)
        if key in bundles:
            lo, hi = regions[ident]
            assert lo <= start < end <= hi, key
            assert all(a < hi and lo < b for a, b, *_ in bundles[key]), key
            assert spans == [s for s in bundles[key] if s[0] < end and start < s[1]], key
    return counts, selected, bundles


def check(root, candidate=False):
    assigned = {i for i,s in json.loads((T/'slice_allocation.json').read_text())['allocations'].items() if s=='S4b'}
    additions = json.loads((T/'s4b/additions.json').read_text())
    controls = json.loads((T/'s4b/controls.json').read_text())
    witnessed = {**additions, **controls}
    assert len(assigned)==11 and len(assigned | witnessed.keys())==11+len(additions)+len(controls)
    frames = json.loads((T/'s4b/witness-owners.json').read_text())
    assert frames.keys() == {i.split('@')[0] for i in witnessed}
    for fixture, frame in frames.items():
        lang, stem = fixture.split('/')
        src = (T/'s4b'/f'{stem}.{lang}').read_bytes()
        assert hashlib.sha256(src).hexdigest() == frame['sha256'], fixture
    inside, outside = set(), set()
    for ident, row in witnessed.items():
        fixture, byte = ident.split('@')
        for owner in frames[fixture]['owners']:
            lo, hi = map(int, owner.split('..'))
            group = inside if lo <= int(byte) and int(byte) + len(row[0].encode()) <= hi else outside
            group.update((ident, route, owner) for route in ('Manual', 'Query'))
    regions = json.loads((T/'s4b/retain-regions.json').read_text())
    base = (root/'base-red.txt').read_text()
    assert '0 passed; 2 failed' in base
    counts, before, bundles = check_arm(base, witnessed, inside, outside, regions)
    for fixture, frame in frames.items():
        assert baseline_digest(fixture, before) == frame['base_selections_sha256'], fixture
    failures = set(re.findall(r'^((?:cpp|c)/\S+) (Manual|Query) (\d+\.\.\d+)$', base, re.M))
    carriers = {i: row[3] for i, row in controls.items() if row[1] == 'remove-type-carrier'}
    removed = additions.keys() | carriers.keys()
    assert {k for k in failures if k[0] not in assigned} == {k for k in inside if k[0] in removed}
    for route in ('Manual', 'Query'):
        assert {i for i,r,_ in failures if r == route} == assigned | removed
    for key in inside:
        ident = key[0]
        if ident in carriers:
            assert [span[:3] for span in before[key]] == [carriers[ident]] and counts[key] == (0, 1), key
        elif ident in additions or witnessed[ident][1] == 'present':
            assert counts[key][0] > 0, key
    if candidate:
        raw = (root/'candidate-witnesses.txt').read_text()
        assert '2 passed; 0 failed' in raw
        _, current, current_bundles = check_arm(raw, witnessed, inside, outside, regions)
        assert current_bundles == bundles, 'retained region changed'
        for key, spans in before.items():
            assert current[key] == ([] if key[0] in removed else spans), key
    print(f'{len(assigned)} frozen and {len(additions)} additional real-def failures per route; {len(controls)} controls')


if __name__=='__main__':
    check(Path(sys.argv[1]), len(sys.argv)>2 and sys.argv[2]=='candidate')
