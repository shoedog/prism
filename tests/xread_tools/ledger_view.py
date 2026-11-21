"""Expand a v2 or v3 edge ledger to the original ordered attribution records."""
import argparse
import json
from pathlib import Path

from stream_json import events


def encoded(value):
    return json.dumps(value, sort_keys=True, separators=(',', ':'))


def map_owners(entry, convert):
    result = dict(entry, owner_keys=[convert(key) for key in entry['owner_keys']])
    for side in ('before', 'after'):
        edge = entry[side]
        if edge is not None:
            result[side] = dict(edge, owners=[convert(key) for key in edge['owners']])
    return result


def expand(path):
    owners, certificate_ids, certificates = [], [], {}
    version = count = None
    entries = 0
    arrays = set()

    def resolve(index):
        if type(index) is not int or not 0 <= index < len(owners):
            raise ValueError(f'unknown owner index {index!r}')
        return owners[index]

    for key, kind, value in events(Path(path)):
        if kind == 'array':
            arrays.add(key)
        elif key == 'edge_owner_table' and kind == 'item':
            if owners and encoded(owners[-1]) >= encoded(value):
                raise ValueError('duplicate or unordered owner table')
            owners.append(value)
        elif key == 'certificate_table' and kind == 'item':
            cid = value['certificate_id']
            if cid in certificates:
                raise ValueError('duplicate certificate id')
            if certificate_ids and cid < certificate_ids[-1]:
                raise ValueError('unordered certificate table')
            certificate_ids.append(cid)
            certificates[cid] = value
        elif key == 'changes':
            count = value
        elif key == 'ledger_format':
            if type(value) is not int or value not in (2, 3) or (value == 3 and entries):
                raise ValueError('invalid ledger format')
            version = value
        elif key == 'ledger' and kind == 'item':
            entry = map_owners(value, resolve)
            if version == 3:
                refs = entry['certificates']
                if not isinstance(refs, list) or any(type(i) is not int or not 0 <= i < len(certificate_ids)
                                                     for i in refs):
                    raise ValueError('invalid certificate index')
                if len(set(refs)) != len(refs):
                    raise ValueError('duplicate certificate index')
                entry['certificates'] = [certificate_ids[i] for i in refs]
            try:
                entry['provenance'] = [certificates[cid] for cid in entry['certificates']]
            except KeyError as exc:
                raise ValueError(f'missing certificate id {exc}') from exc
            entries += 1
            yield entry
    if version is None or type(count) is not int or count != entries:
        raise ValueError('invalid ledger format or change count')
    if not {'edge_owner_table', 'certificate_table', 'ledger'} <= arrays:
        raise ValueError('missing ledger array or table')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('path', type=Path)
    for row in expand(parser.parse_args().path):
        print(encoded(row))
