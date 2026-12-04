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
        if scope == 'selection' and any(len(span) != 8 for span in spans):
            raise ValueError(f'incomplete contribution identity {key}')
        result[key] = sorted(spans)
    return result


def check(root, candidate=False):
    assigned = {i for i,s in json.loads((T/'slice_allocation.json').read_text())['allocations'].items() if s=='S4b'}
    additions = json.loads((T/'s4b/additions.json').read_text())
    controls = json.loads((T/'s4b/controls.json').read_text())
    assert len(assigned)==11 and len(set(assigned)|set(additions)|set(controls))==11+len(additions)+len(controls)
    base = (root/'base-red.txt').read_text()
    assert '0 passed; 2 failed' in base
    failures = re.findall(r'^((?:cpp|c)/\S+) (Manual|Query) \d+\.\.\d+$',base,re.M)
    counts = witness_counts(base)
    carriers = {i: row[3] for i, row in controls.items() if row[1] == 'remove-type-carrier'}
    # A zero exact count alone cannot distinguish a fabricated descriptor
    # from a real write at wider geometry. Bind every historical selection.
    seen = set()
    for ident, route, owner, payload in re.findall(
            r'\bselection (\S+) (Manual|Query) (\d+\.\.\d+) (\[.*\])$', base, re.M):
        key = (ident, route, owner)
        if ident in carriers and key in counts:
            assert key not in seen, key
            seen.add(key)
            assert [span[:3] for span in json.loads(payload)] == [carriers[ident]], key
            assert counts[key] == (0, 1), key
    assert seen == {key for key in counts if key[0] in carriers}
    for (ident, route, owner), (exact_count, _) in counts.items():
        if ident in controls and controls[ident][1] == 'present':
            assert exact_count > 0, (ident, route, owner, 'missing historical write')
    for route in ('Manual','Query'):
        expected = assigned|set(additions)|carriers.keys()
        found = {i for i,r in failures if r==route}
        assert found==expected, (route,'missing/extra base failures',sorted(expected^found))
        exact = {i for (i,r,owner),v in counts.items() if r==route and owner.startswith('0..') and v[0]>0}
        assert set(additions)<=exact,(route,'missing exact base contributions',sorted(set(additions)-exact))
        assert {i for i,r,_ in counts if r==route}==set(additions)|set(controls)
    if candidate:
        raw = (root/'candidate-witnesses.txt').read_text()
        assert '2 passed; 0 failed' in raw
        outside = witness_counts(base, "outside")
        observed = witness_counts(raw, "outside")
        assert outside.keys() == observed.keys(), 'out-of-owner inventory changed'
        for key, value in observed.items():
            assert value == ((0, 0) if key[0] in additions else outside[key]), key
        after = witness_counts(raw)
        assert after.keys()==counts.keys(), 'owner membership changed'
        assert counts.keys().isdisjoint(outside), 'owner counted both inside and outside'
        keys = counts.keys() | outside.keys()
        frames = json.loads((T/'s4b/witness-owners.json').read_text())
        witnessed = {**additions, **controls}
        assert frames.keys() == {ident.split('@')[0] for ident in witnessed}
        for fixture, frame in frames.items():
            lang, stem = fixture.split('/')
            src = (T/'s4b'/f'{stem}.{lang}').read_bytes()
            assert hashlib.sha256(src).hexdigest() == frame['sha256'], fixture
        for ident, row in witnessed.items():
            fixture, byte = ident.split('@')
            for route in ('Manual', 'Query'):
                for owner in frames[fixture]['owners']:
                    lo, hi = map(int, owner.split('..'))
                    inside = lo <= int(byte) and int(byte) + len(row[0].encode()) <= hi
                    assert (ident, route, owner) in (counts if inside else outside), (ident, route, owner)
        assert len(keys) == sum(2 * len(frames[i.split('@')[0]]['owners']) for i in witnessed)
        regions = json.loads((T/'s4b/retain-regions.json').read_text())
        for scope, expected in [('selection', keys), ('bundle', {k for k in keys if k[0] in regions})]:
            before, current = selections(base, scope), selections(raw, scope)
            assert before.keys() == current.keys() == expected, f'{scope} owner coverage changed'
            for key, spans in before.items():
                removed = scope == 'selection' and (key[0] in additions or key[0] in carriers)
                assert current[key] == ([] if removed else spans), (scope, key)
        for (ident,route,owner),v in after.items():
            if ident in additions or ident in carriers:
                assert v==(0,0),(ident,route,owner,v)
            else:
                assert v==counts[ident,route,owner],(ident,route,owner,'control multiplicity changed')
    print(f'{len(assigned)} frozen and {len(additions)} additional real-def failures per route; {len(controls)} controls')


if __name__=='__main__':
    check(Path(sys.argv[1]), len(sys.argv)>2 and sys.argv[2]=='candidate')
