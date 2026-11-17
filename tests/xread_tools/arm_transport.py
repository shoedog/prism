#!/usr/bin/env python3
"""Survey v1 whole-file transport. Observations are FILES_DUMP file records, not span-only JSONL."""
import argparse
import copy
import json
from pathlib import Path


def same(a, b):
    return json.dumps(a, sort_keys=True) == json.dumps(b, sort_keys=True)


def unique(rows, key):
    out = {}
    for row in rows:
        k = key(row)
        if k in out:
            raise ValueError('duplicate/conflicting record: ' + str(k))
        out[k] = row
    return out


def validate(doc, observations):
    try:
        records = unique(doc['files'], lambda r: r['file'])
        expected = unique(observations, lambda r: r['file'])
        if not same(doc, dict(schema=1, mode='replace-files', selected=list(records), files=list(records.values()))):
            raise ValueError('schema/mode/selection')
        for name, record in records.items():
            canonical = copy.deepcopy(expected[name])
            unique(record['owners'], lambda o: tuple(o['owner']))
            if len(record['owners']) != len(canonical['owners']):
                raise ValueError('incomplete owner list')
            for owner, baseline in zip(record['owners'], canonical['owners']):
                if not isinstance(owner['spans'], list) or any(not any(same(s,b) for b in baseline['allowed']) for s in owner['spans']):
                    raise ValueError('unknown owner/range/path/bytes')
                baseline['spans'] = owner['spans']
            if not same(record, canonical):
                raise ValueError('stale source/parser/census or owner identity')
    except (KeyError, TypeError, IndexError) as e:
        raise ValueError('malformed/missing record') from e
    return doc


def build(owners, base, certificates):
    files = copy.deepcopy(list(unique(owners, lambda r: r['file']).values()))
    observed = unique(base, lambda r: r['file'])
    # Owners are an independent, complete selection. Baseline cannot omit a selected file.
    for f in files:
        if not same(f, observed.get(f['file'])):
            raise ValueError('owner/baseline observation mismatch')
    changes = unique(certificates, lambda c: (c['file'], tuple(c['owner'])))
    for (name, identity), change in changes.items():
        try:
            f = next(f for f in files if f['file'] == name)
            owner = next(o for o in f['owners'] if tuple(o['owner']) == identity)
        except StopIteration as e:
            raise ValueError('unknown file/owner certificate') from e
        if not same(change['before'], owner['spans']):
            raise ValueError('stale certificate before multiset')
        owner['spans'] = change['after']
    return validate(dict(schema=1, mode='replace-files', selected=[f['file'] for f in files], files=files), owners)


def read(path):
    return [json.loads(line) for line in path.read_text(encoding='utf-8').splitlines()]


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    for flag in ('owners', 'base', 'certificates', 'out'):
        p.add_argument('--' + flag, type=Path, required=True)
    a = p.parse_args()
    result = build(read(a.owners), read(a.base), read(a.certificates))
    with a.out.open('x', encoding='utf-8') as out:
        json.dump(result, out, ensure_ascii=True, separators=(',', ':'))
