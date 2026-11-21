"""Measure full Fold 4 v3 ledgers from evidence and check the archived Redis prefix."""
import argparse
from contextlib import closing
import json
from pathlib import Path
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from ledger_view import encoded, expand
from ledger_writer import LedgerWriter, sidecar
from stream_json import array_items, events
from stream_layers import file_hash

FOLD = Path('/private/tmp/xread-s1a/fold4')
SCRATCH = FOLD.parent/'fold4f'
COUNT = 20_000
# Captured with stat and head before the Fold 4 CPython body was removed.
# Keyed by the archived replay.json digest to bind these historical scalars.
ARCHIVED_V1 = {
    '6677fb682cf660c340a1a0b7ed46b7f65ef0e662050b326db9e445af8f4641a0':
        (90_296_046_226, dict(cross_owner_edges=92_856, exact_call_parity='pass'))
}


def entries(path):
    for key, kind, row in events(path):
        if key == 'ledger' and kind == 'item':
            yield row


def encode_evidence(evidence, path, metadata):
    causes = evidence/'attributions.json'
    cited = {cid for cause in array_items(causes) for cid in cause['certificates']}
    receipts = {}
    for receipt in entries(evidence/'certificates.json'):
        cid = receipt['certificate_id']
        if cid in cited:
            if cid in receipts:
                raise ValueError(f'duplicate cited certificate {cid}')
            receipts[cid] = receipt
    if receipts.keys() != cited:
        raise ValueError('missing cited certificate')

    fields = {}
    with tempfile.TemporaryFile(dir=path.parent) as spool:
        writer = LedgerWriter(spool)
        for index, cause in enumerate(array_items(causes)):
            before, after = cause['before'], cause['after']
            keys = {encoded(k): k for edge in (before, after) if edge for k in edge['owners']}
            writer.append(dict(cause, duplicate_ordinal=index,
                               change='relabelled' if before and after else 'removed' if before else 'added',
                               owner_keys=[keys[k] for k in sorted(keys)],
                               provenance=[receipts[cid] for cid in cause['certificates']]))
        result = writer.write(path, metadata, field_bytes=fields)
    return dict(changes=result['changes'], ledger_sha256=result['ledger_sha256'],
                v3_bytes=path.stat().st_size, field_value_bytes=fields)


def verify_prefix(old, new, count):
    # Read only the requested part of v1. The v3 entries were independently
    # reconstructed from evidence and use the dictionaries of the complete lane.
    with closing(entries(old)) as original, closing(expand(new)) as expanded:
        for i in range(count):
            a, b = next(original, None), next(expanded, None)
            if a is None or b is None or encoded(a) != encoded(b):
                raise ValueError(f'v1/v3 prefix differs at entry {i}')
    return count


def v1_metadata(old, replay_path):
    if not old.is_file():
        snapshot = ARCHIVED_V1.get(file_hash(replay_path))
        if snapshot is None:
            raise ValueError(f'missing archived v1 metadata for {old}')
        return snapshot
    # Fold 4 stores these scalar fields ahead of the large v1 array.
    header = {}
    with closing(events(old)) as fields:
        for key, kind, value in fields:
            if key == 'ledger' and kind == 'array':
                break
            header[key] = value
    return old.stat().st_size, header


def measure(lane, folder):
    old = FOLD/'replays'/lane/'ledger.json'
    evidence = FOLD/'evidence'/lane
    replay = json.loads((evidence/'replay.json').read_bytes())
    summary = json.loads((FOLD/f'l3-{lane}'/'summary.json').read_bytes())['lanes'][lane]
    v1_bytes, header = v1_metadata(old, evidence/'replay.json')
    metadata = dict(cross_owner_edges=header['cross_owner_edges'], exact_call_parity=header['exact_call_parity'],
                    owners=summary['owners'], unsampled=replay['unsampled'], owner_ledger=sidecar(old).name,
                    owner_ledger_sha256=file_hash(sidecar(old)))
    new = folder/'ledger.json'
    measured = encode_evidence(evidence, new, metadata)
    # Fold 4 called this count signed_deltas. Later receipts also publish changes.
    counts = [replay['signed_deltas'], summary['changes']]
    if 'changes' in replay:
        counts.append(replay['changes'])
    if any(type(count) is not int or count != measured['changes'] for count in counts):
        raise ValueError(f'{lane}: incomplete attribution population')
    measured['v1_bytes'] = v1_bytes
    if lane == 'redis':
        measured['verified_v1_prefix'] = verify_prefix(old, new, COUNT)
    return measured


def report_sample(lanes, report):
    lines = ['| Lane | Changes | v1 ledger bytes | v3 ledger bytes | v3 entry array bytes |',
             '|---|---:|---:|---:|---:|']
    for lane, r in lanes.items():
        lines.append(f"| {lane} | {r['changes']:,} | {r['v1_bytes']:,} | {r['v3_bytes']:,} | "
                     f"{r['field_value_bytes']['ledger']:,} |")
    lines += ['', f"Expanded Redis entries matched the archived v1 ledger through the first "
                  f"{lanes['redis']['verified_v1_prefix']:,} entries."]
    text = report.read_text()
    begin = '<!-- fold4f-sample-begin -->'
    end = '<!-- fold4f-sample-end -->'
    if text.count(begin) != 1 or text.count(end) != 1:
        raise ValueError('missing or ambiguous sample markers')
    head, body = text.split(begin)
    _, tail = body.split(end)
    report.write_text(head + begin + '\n' + '\n'.join(lines) + '\n' + end + tail)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--update-report', action='store_true', help='fill the Fold 4f measurement table')
    args = parser.parse_args()
    SCRATCH.mkdir(exist_ok=True)
    lanes = {}
    for lane in ('redis', 'cpython'):
        with tempfile.TemporaryDirectory(dir=SCRATCH) as folder:
            lanes[lane] = measure(lane, Path(folder))
    if args.update_report:
        report_sample(lanes, Path(__file__).resolve().parents[1]/'S1A-REPORT.md')
    print(json.dumps(lanes, indent=2, sort_keys=True))
