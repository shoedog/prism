"""Require behavioral base failures and compare every retained owner/token count."""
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


def check(root, candidate=False):
    assigned = {i for i,s in json.loads((T/'slice_allocation.json').read_text())['allocations'].items() if s=='S4a'}
    additions = json.loads((T/'s4a/additions.json').read_text())
    controls = json.loads((T/'s4a/controls.json').read_text())
    assert len(assigned)==13 and len(set(assigned)|set(additions)|set(controls))==13+len(additions)+len(controls)
    base = (root/'base-red.txt').read_text()
    assert '0 passed; 2 failed' in base
    failures = re.findall(r'^((?:cpp|c)/\S+) (Manual|Query) \d+\.\.\d+$',base,re.M)
    counts = witness_counts(base)
    for route in ('Manual','Query'):
        expected = assigned|set(additions)
        found = {i for i,r in failures if r==route}
        assert found==expected, (route,'missing/extra base failures',sorted(expected^found))
        exact = {i for (i,r,owner),v in counts.items() if r==route and owner.startswith('0..') and v[0]>0}
        assert set(additions)<=exact,(route,'missing exact base contributions',sorted(set(additions)-exact))
        killer = [v for (i,r,owner),v in counts.items() if i=='cpp/w32_noexcept_update@60' and r==route]
        assert killer and all(exact>0 for exact,_ in killer), (route,'missing W032 baseline emitter',killer)
        if route=='Query':
            assert all(exact==2 for exact,_ in killer), (route,'W032 historical multiplicity',killer)
        local = {owner for (i,r,owner) in counts if i=='cpp/contexts@324' and r==route}
        assert len(local)>=3, (route,'local-class method owner omitted',local)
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
        for (ident,route,owner),v in after.items():
            if ident in additions:
                assert v==(0,0),(ident,route,owner,v)
            else:
                assert v==counts[ident,route,owner],(ident,route,owner,'control multiplicity changed')
    print(f'{len(assigned)} frozen and {len(additions)} additional real-def failures per route; {len(controls)} controls')


if __name__=='__main__':
    check(Path(sys.argv[1]), len(sys.argv)>2 and sys.argv[2]=='candidate')
