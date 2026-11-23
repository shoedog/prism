"""Replay the pinned S2 round-1 refusals against the original draw. Diagnostic receipt only."""
import argparse
from collections import Counter
import hashlib
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import certify_families as cert
from corpus_manifest import digest
import oracle_cache
from sample_lock_guard import check_digest, spooled_lock, streamed_digest


# SHA-256 of the sorted original certificate_id strings joined with LF (no final LF).
REFUSED_IDS_SHA256 = '43e01194d5444ad5a37e82c896835b5bab156178ecbedc8ad34c2738c8670033'


def targets(lock, requests):
    ids = [r['certificate_id'] for r in requests]
    if (len(ids) != len(set(ids)) or
            hashlib.sha256('\n'.join(sorted(ids)).encode()).hexdigest() != REFUSED_IDS_SHA256):
        raise ValueError('different refused ID set')
    selected = {i: g['stratum'] for g in lock['groups'] for i in g['sample']}
    wanted = {r['certificate_id']: r for r in requests}
    rows = []
    for row in lock['rows']:
        if row['family'] != 'cpp-value' or not row['before'] or row['after'] is not None:
            continue
        ident = cert.identity(row)
        r = wanted.pop(ident, None)
        if r is None:
            continue
        key = row['key']
        if (selected.get(ident) != cert.group(row) or key['language'] != 'Cpp'
                or not lock['eligibility'][ident]['labellable'] or r['sample_id'] != lock['sha256']
                or r['token'] != row['before'] or any(r[k] != key[k] for k in ('lane', 'path', 'config'))):
            raise ValueError('refused ID does not match locked selection: ' + ident)
        rows.append(row)
    if wanted:
        raise ValueError('missing locked removal: ' + ', '.join(sorted(wanted)))
    return rows


def repair_status(observation, span):
    if not observation['valid']:
        return 'refusal'
    if not observation['ok']:
        return 'error'
    hits = observation['labels']
    expected = dict(start=span['start'], end=span['end'], text=span['path'],
                    label='NONVAR', role='other-name', basis='clang:namespace-qualifier')
    if len(hits) == 1 and all(hits[0].get(k) == v for k, v in expected.items()):
        return 'repaired'
    return 'unexpected-evidence'


def relabel(lock, requests, lanes, coverage, cache):
    if digest(lanes) != lock['frame'] or streamed_digest(coverage) != lock['coverage']:
        raise ValueError('frame or coverage differs from original sample lock')
    rows = targets(lock, requests)
    ids = [cert.identity(r) for r in rows]
    # selected_observations also includes every gain in rows. Pass only the
    # verified removals. Both its geometry check and its policy lookup run.
    subset = dict(rows=rows, groups=[dict(sample=ids)], sha256=lock['sha256'],
                  eligibility={i: lock['eligibility'][i] for i in ids})
    observations = cert.selected_observations(subset, lanes, coverage, cache=cache, fresh_sample=0)
    if observations.keys() != set(ids):
        raise ValueError('incomplete or extra observations')
    entries = []
    for r in requests:
        ident = r['certificate_id']
        o = observations[ident]
        status = repair_status(o, r['token'])
        entries.append(dict(r, status=status, labellability=subset['eligibility'][ident], oracle=o))
    counts = Counter(e['status'] for e in entries)
    return dict(diagnostic_only=True, prior_lock_sha256=lock['sha256'], prior_authority=lock['authority'],
                prior_oracle_identity=lock['oracle_identity'], authority=cert.authority(), oracle_identity=cache.identity,
                frame=lock['frame'], coverage=lock['coverage'], refused_ids_sha256=REFUSED_IDS_SHA256,
                files=len({(r['lane'], r['path']) for r in requests}), counts=counts, entries=entries)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('campaign', 'ids', 'oracle-cache', 'out'):
        parser.add_argument('--' + name, type=Path, required=True)
    parser.add_argument('--lock-sha256', required=True)
    a = parser.parse_args()
    population = a.campaign / 'population'
    lanes = json.loads((population / 'frame.json').read_bytes())['lanes']
    coverage = {l['lane']: json.loads((population / 'coverage' / (l['lane'] + '.json')).read_bytes())
                for l in lanes}
    requests = json.loads(a.ids.read_bytes())
    with cert.new_certificate(a.out) as stream:
        with (a.campaign / 'sample-lock.json').open() as saved, spooled_lock(saved) as lock:
            check_digest(lock, a.lock_sha256)
            receipt = relabel(lock, requests, lanes, coverage, oracle_cache.OracleCache(a.oracle_cache))
        json.dump(receipt, stream, indent=2, sort_keys=True)
        stream.write('\n')
    print(json.dumps(receipt['counts'], sort_keys=True))
    return int(receipt['counts'].get('repaired', 0) != len(requests))


if __name__ == '__main__':
    sys.exit(main())
