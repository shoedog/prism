"""Enumerate and bind D1 changes. Never overwrite the committed golden."""
import argparse
from collections import Counter
import hashlib
import json
from pathlib import Path
import subprocess

BASE = '6cbea1844edd5e5e6e6203ed4186f66429d58988'
GOLDEN = 'tests/fixtures/alias_twin_receipt_diff/diff.jsonl'


def indexed(raw):
    rows = list(map(json.loads, raw.splitlines()))
    index = {r['file']: r for r in rows}
    if len(rows) != len(index):
        raise ValueError('duplicate file in receipt')
    return index


def endpoints(entry):
    if isinstance(entry, list):
        return entry
    if 'from' in entry:
        return [entry['from'], entry['to']]
    return [entry]


def endpoint_ranges(entry, changed):
    ranges = set()
    for loc in endpoints(entry):
        start, end = loc['bytes']
        hits = [o for o in changed if o['deltas'] and o['fn'] == loc['fn']
                and o['range'][0] <= start <= end <= o['range'][1]]
        # The receipt omits the owner's bytes. A template and its function can
        # both contain this occurrence, so preserve every compatible range.
        ranges.update(tuple(o['range']) for o in hits)
    return sorted(ranges)


def delta(base_raw, new_raw, trace_raw):
    base, new, traces = map(indexed, (base_raw, new_raw, trace_raw))
    def wire(raw):
        return {json.loads(line)['file']: line for line in raw.splitlines(keepends=True)}
    original, candidate = wire(base_raw), wire(new_raw)
    changed = []
    for case in sorted(base.keys() | new.keys()):
        before, after = base.get(case, {}), new.get(case, {})
        if before == after:
            if original[case] != candidate[case]:
                raise ValueError('unexpected byte-only change: '+case)
            continue
        if case not in traces:
            raise ValueError('delta without a C++ trace: '+case)
        local = traces[case]['owners']
        fields = {}
        for field in sorted((before.keys() | after.keys()) - {'file'}):
            off, on = (Counter(json.dumps(x, sort_keys=True) for x in r.get(field, []))
                       for r in (before, after))
            if off == on:
                if before.get(field, []) != after.get(field, []):
                    raise ValueError('unexpected order-only change: '+case+'/'+field)
                continue
            effects = []
            for sign, values in [('removed', off-on), ('added', on-off)]:
                for encoded, count in values.items():
                    entry = json.loads(encoded)
                    matching = endpoint_ranges(entry, local)
                    if not matching:
                        raise ValueError(f'{case}/{field} has no changed endpoint owner: {entry}')
                    effects.append(dict(change=sign, multiplicity=count, entry=entry,
                                        endpoint_owner_ranges=matching))
            fields[field] = effects
        changed.append(dict(file=case, population='changed' if before and after else
                            ('added' if after else 'deleted'), fields=fields, owners=local))
    return dict(base=BASE, before=len(base), after=len(new), changed=changed,
                base_sha256=hashlib.sha256(base_raw).hexdigest(),
                candidate_sha256=hashlib.sha256(new_raw).hexdigest())


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('receipts', type=Path)
    a = p.parse_args().receipts
    base = (a/'alias-base.jsonl').read_bytes()
    if base != subprocess.check_output(['git', 'show', BASE+':'+GOLDEN]):
        raise ValueError('native base did not reproduce the committed receipt')
    report = delta(base, (a/'alias-candidate.jsonl').read_bytes(), (a/'alias-owners.jsonl').read_bytes())
    with (a/'alias-attribution.json').open('x') as out:
        json.dump(report, out, indent=2)
        out.write('\n')
    print(f"{report['before']} base files, {report['after']} candidate, {len(report['changed'])} changed")


def prune_delta(base_raw, candidate_raw, allocation_raw):
    def collect(raw):
        result = {}
        for record in map(json.loads, raw.splitlines()):
            k = json.dumps(record['row'], sort_keys=True)
            if k in result:
                raise ValueError('duplicate prune obligation: '+k)
            result[k] = record
        return result
    base, candidate = map(collect, (base_raw,candidate_raw))
    rows = [json.dumps(r,sort_keys=True) for r in map(json.loads,allocation_raw.splitlines())]
    if len(set(rows)) != len(rows) or set(rows) != base.keys() or base.keys() != candidate.keys():
        raise ValueError('prune obligation population mismatch')
    changes=[]
    for k in rows:
        old,new=base[k],candidate[k]
        if not old['before_prune']:
            raise ValueError('missing pre-slice origin: '+k)
        if old != new:
            changes.append(dict(row=old['row'], base=old, candidate=new))
    return dict(total=len(rows),unchanged=len(rows)-len(changes),changed=changes)
