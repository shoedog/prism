"""Frozen independent L1 token labels for the separate L2 fixture population.

The frozen index supplies historical token labels. S5 can additionally bind
three unmarked updates to direct libclang observations on the original files.
Wide spans and unlisted geometry remain outside the labellable population.
"""
import json
from collections import defaultdict
from corpus_manifest import sha
from fixture_root import fixture_root


def token_index():
    raw = (fixture_root()/'positions.jsonl').read_bytes()
    by_case = defaultdict(list)
    for row in map(json.loads, raw.splitlines()):
        if row['kind']=='token' and row.get('basis'):
            by_case[row['fixture']].append(row)
    return by_case, sha(raw)


def inspect(lane,file,classify=False,*,index=None):
    from pathlib import Path
    case=file['frozen_l1_fixture']
    root=fixture_root();paths=[root/(case+ext) for ext in ('.c','.cpp','.java')]
    original=[p for p in paths if p.is_file()]
    if len(original)!=1 or sha(original[0].read_bytes())!=file['sha256']:
        raise ValueError('frozen L1 fixture source mismatch')
    if (Path(lane['root'])/file['path']).read_bytes()!=original[0].read_bytes():
        raise ValueError('L2 observation source mismatch')
    by_case, binary = token_index() if index is None else index
    tokens = by_case.get(case, ())
    labels=[];source=original[0].read_bytes()
    for r in tokens:
        if source[r['start']:r['end']].decode()!=r['text']:raise ValueError('stale L1 token bytes')
        if not classify:continue
        sub=r['policy_key'].split('|',2)[2] if r['policy_key'].count('|')==2 else None
        label=dict(start=r['start'],end=r['end'],line=r['line'],text=r['text'],label=r['truth'],
                   role=r['role'],context=r.get('policy_context',{}),sub=sub)
        if r['truth']=='UNEVAL':
            label['uneval'],_,label['inner']=(sub or '').partition(':')
        labels.append(label)
    mapped = [(r['start'],r['end']) for r in tokens]
    if file.get('s5_fixture_update'):
        from s5_fixture_oracle import inspect as update
        extra = update(original[0], case)
        geometry = extra['start'], extra['end']
        if geometry in mapped:
            raise ValueError('supplement overlaps frozen L1 token')
        mapped.append(geometry)
        if classify:
            labels.append(extra)
    return dict(status='valid',mapped=mapped,
                labels=labels if classify else [],oracle_binary=binary,
                reason='frozen independent L1 token mapping; wide/unlisted geometry excluded')
