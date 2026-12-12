"""Authenticate the RED and candidate witness inventories, including S6 carryover."""
import argparse
from collections import Counter, defaultdict
from hashlib import sha256
import json
from pathlib import Path
import re

HERE = Path(__file__).resolve().parent
ROUTES = ('Query', 'Manual')
PLAN = 'abf027d9c0a3c37fba3e9fb66613a3b95675ba6bee811a7b3b79881dcd089461'
RED_LIB = {'file_scope_proof', 'value_and_list', 'stop_reasons',
           'parameter_lists', 'recovered_header', 'lookup_isolation'}


def read(name):
    return json.loads((HERE/name).read_bytes())


def require(condition, message):
    if not condition:
        raise ValueError(message)


def source(fixture):
    lang, stem = fixture.split('/')
    folder = HERE.parent/'s6' if stem in ('builtin', 'imports') else HERE
    return folder/f'{stem}.{lang}'


def inventory():
    names = ['additions.json','controls.json','verdicts.json','witness-owners.json','member.h','widen_types.h']
    require(sha256(b''.join((HERE/n).read_bytes() for n in names)).hexdigest() == PLAN, 'plan drift')
    gains, controls = read(names[0]), read(names[1])
    verdicts, frames = read(names[2]), read(names[3])
    require(len(gains) == 15 and len(controls) == 55 and len(verdicts) == 70
            and gains.keys() | controls.keys() == verdicts.keys(), 'incomplete S6w witness list')
    require(set(frames) == {i.split('@')[0] for i in verdicts}, 'owner list differs from witnesses')
    require({p.stem for p in HERE.glob('*.cpp')} | {'builtin','imports'} ==
            {f.split('/')[1] for f in frames}, 'unregistered fixture')
    previous = read('../s6/additions.json')
    previous.update(read('../s6/unmarked.json'))
    keys = {}
    for fixture, frame in frames.items():
        src = source(fixture).read_bytes()
        require(sha256(src).hexdigest() == frame['sha256'], fixture)
        owners = frame['owners']
        require(owners[0] == f'0..{len(src)}' and len(set(owners)) == len(owners), fixture)
        for group, rows in [('additions', gains), ('controls', controls)]:
            if not any(i.startswith(fixture+'@') for i in rows):
                continue
            for ident, (token, state) in {**previous, **rows}.items():
                stem, byte = ident.split('@')
                if stem != fixture:
                    continue
                start, end = int(byte), int(byte)+len(token.encode())
                require(src[start:end] == token.encode(), ident)
                for owner in owners:
                    lo, hi = map(int, owner.split('..'))
                    if lo <= start and end <= hi:
                        for route in ROUTES:
                            keys[group, ident, route, owner] = 'carried' if ident in previous else state
    return keys


def events(raw, tag):
    for m in re.finditer(r'\bS6W'+tag+r' (\{.*\})$', raw, re.M):
        yield json.loads(m[1])


def observations(raw, expected, candidate):
    frames = read('witness-owners.json')
    passes = {(group, ident.split('@')[0]) for group, ident, _, _ in expected}
    observed = [(row['group'],row['fixture']) for row in events(raw,'FRAME')
                if row['owners'] == frames[row['fixture']]['owners']]
    require(Counter(observed) == Counter(passes), 'native owner census drift')
    full = {(g, f, route, o) for g,f in passes for route in ROUTES for o in frames[f]['owners']}
    rows = {}
    gains = defaultdict(Counter)
    errors = []
    for row in events(raw,'ROW'):
        key = tuple(row[k] for k in ('group','id','route','owner'))
        require(key in expected and key not in rows, f'duplicate or unexpected {key}')
        rows[key] = row
        state = expected[key]
        present = state == 'carried' or (candidate and state == 'gain')
        if (type(row['count']) is not int or row['count'] != int(present)
                or row['valid'] is not present or row['ok'] is not (state != 'gain' or candidate)):
            errors.append((key, row))
        if candidate and state == 'gain':
            _, ident, route, owner = key
            gains[ident.split('@')[0], route, owner][ident] += 1
    require(rows.keys() == expected.keys(), f'missing observations {expected.keys()-rows.keys()}')
    results = {}
    additions = {}
    for row in events(raw,'FULL'):
        key = tuple(row[k] for k in ('group','fixture','route','owner'))
        require(key in full and key not in results, f'duplicate or unexpected full observation {key}')
        if Counter(row['gains']) != gains[key[1:]]:
            errors.append((key, row['gains']))
        # The additions pass checks exact fields. Bind every repeated gain to
        # that same ordered contribution, including captures and ordinals.
        records = row.get('records')
        require(isinstance(records, list) and len(records) == len(row['gains'])
                and additions.setdefault(key[1:], records) == records,
                f'added records differ across passes {key}')
        if row['route'] == 'Query':
            require(isinstance(row['live'], list) and row['live']==row['projected'], f'live drift {key}')
        require(len(row['projected']) == len(row['retained']) + len(row['gains']), f'projection count {key}')
        results[key] = (Counter(row['retained']), Counter(row['removed']))
    require(results.keys() == full, f'missing owners {full-results.keys()}')
    require(not errors, f'witness discrepancies: {errors}')
    return results


def failures(raw):
    return set(re.findall(r'^    [\w:]+::(xread_s6w_\w+)$', raw, re.M))


def check(folder, candidate=False):
    expected = inventory()
    base = (folder/'base-red.txt').read_text()
    before = observations(base,expected,False)
    require(failures(base) == {'xread_s6w_additions'}, 'wrong AST RED set')
    require(failures((folder/'base-lib-red.txt').read_text()) == {'xread_s6w_'+n for n in RED_LIB},
            'wrong lib RED set')
    if candidate:
        after = observations((folder/'candidate-witnesses.txt').read_text(),expected,True)
        drift = [k for k in before if before[k] != after[k]]
        require(not drift, f'prior contribution or removal drift: {drift}')
    else:
        with (folder/'base-witness-owners.json').open('x') as out:
            json.dump(read('witness-owners.json'),out,indent=2,sort_keys=True)
    return dict(candidate=candidate, full=len(before), rows=Counter(expected.values()),
                failed_base_rows=sorted(k for k,state in expected.items() if state=='gain'))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('directory',type=Path)
    parser.add_argument('--candidate',action='store_true')
    args = parser.parse_args()
    print(json.dumps(check(args.directory,args.candidate),indent=2))
