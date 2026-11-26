"""Compact reader projections derived independently from a canonically verified sample lock."""
import argparse
from functools import lru_cache
from itertools import groupby
import json
import os
from pathlib import Path

from corpus_manifest import digest, sha
from sample_lock_guard import check_digest, spooled_lock


def occurrence(row):
    return digest({k: row[k] for k in ('key', 'before', 'after')})


def membership(row, eligibility):
    return digest([eligibility, row['family'], row['product'], row.get('emitter')])


def publish(lock, folder, contract='strict-only', *, frame=None):
    # Read the sample, never the certificate. The controller carries this digest
    # separately into every reader, just as it carries the active sample digest.
    check_digest(lock, lock['sha256'])
    # An empty lane has no occurrence from which to infer its name. Only a
    # frame bound by the lock can authorize additional empty projections.
    names = None
    if frame is not None:
        names = {lane['lane'] for lane in frame}
        if digest(frame) != lock['frame'] or len(names) != len(frame):
            raise ValueError('wrong or duplicate lane in locked frame')
    folder.mkdir()
    lanes = {}
    for lane, rows in groupby(lock['rows'], key=lambda r: r['key']['lane']):
        if names is not None and lane not in names:
            raise ValueError('unknown locked lane')
        if lane in lanes:
            raise ValueError('split lock lane')
        members = {}
        for row in rows:
            ident = occurrence(row)
            if ident in members:
                raise ValueError('duplicate locked occurrence')
            members[ident] = membership(row, lock['eligibility'][ident])
        raw = json.dumps(members, separators=(',', ':')).encode()
        lanes[lane] = sha(raw)
        (folder/lanes[lane]).write_bytes(raw)
    for lane in (names or set()) - lanes.keys():
        lanes[lane] = sha(b'{}')
        (folder/lanes[lane]).write_bytes(b'{}')
    raw = json.dumps(dict(sample_id=lock['sha256'], contract=contract, lanes=lanes),sort_keys=True).encode()
    (folder/'index.json').write_bytes(raw)
    return sha(raw)


def proof_digest(row):
    return digest([row['disposition'], row['oracle']])


def publish_proofs(path, sample, contract, proofs):
    # Called with the writer's own observations before publishing the certificate.
    raw = json.dumps(dict(sample_id=sample,contract=contract,proofs=proofs),separators=(',',':')).encode()
    with path.open('xb') as stream:
        stream.write(raw)
    with path.with_suffix('.sha256').open('x') as stream:
        stream.write(sha(raw)+'\n')


def check_proof(row, sample, contract):
    path,pin = (os.environ.get(v) for v in ('XREAD_STRICT_PROOFS','XREAD_STRICT_PROOFS_SHA256'))
    if not path or not pin:
        raise ValueError('missing independently held certification proofs')
    proofs = checked(Path(path),pin)
    if (proofs['sample_id']!=sample or proofs['contract']!=contract
            or proofs['proofs'].get(row['certificate_id']) != proof_digest(row)):
        raise ValueError('strict evidence differs from certification: '+row['certificate_id'])


@lru_cache(maxsize=4)
def checked(path, pin):
    raw = path.read_bytes()
    if sha(raw) != pin:
        raise ValueError('reader custody hash mismatch')
    return json.loads(raw)


def index(sample):
    path = os.environ.get('XREAD_READER_INDEX')
    pin = os.environ.get('XREAD_READER_SHA256')
    if not path or not pin:
        raise ValueError('missing independently pinned active lock eligibility')
    path = Path(path)
    doc = checked(path, pin)
    if doc.get('sample_id') != sample:
        raise ValueError('wrong active eligibility lock')
    return path.parent, doc


class LaneProjection:
    """One reader's consumable copy of the independently pinned occurrence map."""
    def __init__(self, lane, sample):
        folder, doc = index(sample)
        if lane not in doc['lanes']:
            raise ValueError(f'unknown active lock lane: {lane}')
        pin = doc['lanes'][lane]
        self.lane = lane
        self.sample = sample
        self.contract = doc['contract']
        self.remaining = checked(folder/pin, pin).copy()

    def consume(self, row):
        ident = row['certificate_id']
        if (row['key']['lane'] != self.lane or ident != occurrence(row) or
                self.remaining.pop(ident, None) != membership(row, row['labellability'])):
            raise ValueError('duplicate or mismatched occurrence in active lock: '+ident)
        if row['key']['language']=='Java' and row['before']!=row['after']:
            check_proof(row,self.sample,self.contract)

    def finish(self):
        if self.remaining:
            raise ValueError(f'missing {len(self.remaining)} locked occurrences in {self.lane}')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('lock', type=Path)
    parser.add_argument('sample')
    parser.add_argument('folder', type=Path)
    parser.add_argument('contract', choices=['strict-only','decision-22'])
    parser.add_argument('--frame', type=Path, help='locked frame, required to project lanes with zero rows')
    args = parser.parse_args()
    with args.lock.open() as stream, spooled_lock(stream) as lock:
        if lock['sha256'] != args.sample:
            raise ValueError('wrong active lock')
        frame = json.loads(args.frame.read_bytes())['lanes'] if args.frame else None
        print(publish(lock, args.folder, args.contract, frame=frame))
