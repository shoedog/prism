"""Compact reader projections derived independently from a canonically verified sample lock."""
import argparse
from functools import lru_cache
from itertools import groupby
import hashlib
import json
import os
from pathlib import Path

from corpus_manifest import KEY, digest, sha
from sample_lock_guard import check_digest, spooled_lock


S4A_CONTRACT = 's4a-all-changes-v1'
S5_CONTRACT = 'decision-33'
ALL_CHANGES_CONTRACTS = (S4A_CONTRACT, S5_CONTRACT)


def all_changes_custody_supplied():
    for source, digest_var in [('XREAD_READER_INDEX', 'XREAD_READER_SHA256'),
                               ('XREAD_STRICT_PROOFS', 'XREAD_STRICT_PROOFS_SHA256')]:
        path, pin = os.environ.get(source), os.environ.get(digest_var)
        if path is None and pin is None:
            continue
        if not path or not pin:
            raise ValueError('incomplete certificate reader custody')
        contract = checked(Path(path), pin)['contract']
        if contract in ALL_CHANGES_CONTRACTS:
            return True
        if contract not in ('strict-only', 'decision-22'):
            raise ValueError('unknown held certificate contract')
    return False


def disabled_arm_certificate():
    # The observer equality control has no issued changes. Mark it explicitly
    # under all-change contracts so production readers always require custody.
    cert = dict(accepted=True, ledger=[])
    if all_changes_custody_supplied():
        cert['control_only'] = True
    return cert


def occurrence(row):
    return digest({k: row[k] for k in ('key', 'before', 'after')})


def membership(row, eligibility):
    fields = [eligibility, row['family'], row['product'], row.get('emitter')]
    if row['before'] != row['after'] and 'candidate_trace' in row:
        fields.extend([row['candidate_trace'], row.get('capture'), row.get('lexical_owner', row['key']['owner'])])
    return digest(fields)


def file_inventory(file):
    """Identity of one selected file, even when unparsed or its owner list is empty."""
    owners = file['owners']
    identities = None if owners is None else [o['owner'] for o in owners]
    if 'owner' in file and file['owner'] != identities:
        raise ValueError('incomplete owner inventory')
    members = None if owners is None else sorted(digest([o['owner'], o['root']]) for o in owners)
    return digest([[file[k] for k in KEY if k != 'owner'], file['status'], members])


def baseline_inventories(lock, files, lanes):
    # Reproduce bind_base's canonical baseline SHA while projecting the same stream.
    # Keep one hash per file, including files that contributed no occurrence IDs.
    per_lane = {lane: [] for lane in lanes}
    body = hashlib.sha256(b'[')
    for i, file in enumerate(files):
        if file['lane'] not in per_lane:
            raise ValueError('baseline file outside locked lanes')
        per_lane[file['lane']].append(file_inventory(file))
        if i:
            body.update(b',')
        body.update(json.dumps(file, sort_keys=True, separators=(',', ':')).encode())
    body.update(b']')
    if body.hexdigest() != lock.get('baseline_binding', {}).get('sha256'):
        raise ValueError('baseline does not match locked inventory')
    return {lane: digest(sorted(members)) for lane, members in per_lane.items()}


def check_inventory(files, lane, sample):
    expected = index(sample)[1].get('inventories', {}).get(lane)
    if digest(sorted(file_inventory(file) for file in files)) != expected:
        raise ValueError(f'file/owner inventory differs from locked baseline: {lane}')


def publish(lock, folder, contract=None, *, baseline=None, frame=None):
    # Read the sample, never the certificate. The controller carries this digest
    # separately into every reader, just as it carries the active sample digest.
    check_digest(lock, lock['sha256'])
    if 'reader_contract' in lock and contract not in (None, lock['reader_contract']):
        raise ValueError('reader contract differs from lock')
    contract = contract or lock.get('reader_contract', 'strict-only')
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
    if baseline is None:
        # A verified frame with no files in any lane already proves an empty
        # inventory. A frozen-only draw with files still needs its baseline.
        empty = digest([])
        if (frame is None or any(lane.get('files') != [] for lane in frame) or len(lock['rows'])
                or lock.get('baseline_binding', {'sha256': empty}).get('sha256') != empty):
            raise ValueError('missing verified baseline inventory')
        inventories = dict.fromkeys(lanes, empty)
    else:
        inventories = baseline_inventories(lock, baseline, lanes)
    raw = json.dumps(dict(sample_id=lock['sha256'], contract=contract, lanes=lanes,
                          inventories=inventories, population_sha256=lock.get('population_sha256')), sort_keys=True).encode()
    (folder/'index.json').write_bytes(raw)
    return sha(raw)


def proof_digest(row, contract=None):
    if contract in ALL_CHANGES_CONTRACTS or row['disposition'] == 'rule-certified, fixture':
        return dict(disposition=row['disposition'], sha256=digest(row))
    return digest([row['disposition'], row['oracle']])


def publish_proofs(path, sample, contract, proofs):
    # Called with the writer's own observations before publishing the certificate.
    raw = json.dumps(dict(sample_id=sample,contract=contract,proofs=proofs),separators=(',',':')).encode()
    with path.open('xb') as stream:
        stream.write(raw)
    with path.with_suffix('.sha256').open('x') as stream:
        stream.write(sha(raw)+'\n')


def held_proofs(sample, contract):
    path, pin = (os.environ.get(v) for v in ('XREAD_STRICT_PROOFS', 'XREAD_STRICT_PROOFS_SHA256'))
    if not path or not pin:
        raise ValueError('missing independently held certification proofs')
    index = checked(Path(path), pin)
    if index['sample_id'] != sample or index['contract'] != contract:
        raise ValueError('wrong sample or contract in held certification proofs')
    return index['proofs']


def check_proof(row, sample, contract, *, required=True):
    proofs = held_proofs(sample, contract)
    ident = row['certificate_id']
    if (required or ident in proofs) and proofs.get(ident) != proof_digest(row, contract):
        raise ValueError('strict evidence differs from certification proof: ' + ident)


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
        self.population_bound = doc.get('population_sha256') is not None
        self.remaining = checked(folder/pin, pin).copy()

    def consume(self, row):
        ident = row['certificate_id']
        if (row['key']['lane'] != self.lane or ident != occurrence(row) or
                self.remaining.pop(ident, None) != membership(row, row['labellability'])):
            raise ValueError('duplicate or mismatched occurrence in active lock: '+ident)
        if row['before'] != row['after']:
            required = (self.contract in ALL_CHANGES_CONTRACTS or row['key']['language'] == 'Java'
                        or row['disposition'] == 'rule-certified, fixture')
            if required or self.population_bound or os.environ.get('XREAD_STRICT_PROOFS'):
                check_proof(row,self.sample,self.contract,required=required)

    def finish(self):
        if self.remaining:
            raise ValueError(f'missing {len(self.remaining)} locked occurrences in {self.lane}')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('lock', type=Path)
    parser.add_argument('sample')
    parser.add_argument('folder', type=Path)
    parser.add_argument('contract', choices=['strict-only','decision-22', S4A_CONTRACT, S5_CONTRACT])
    parser.add_argument('--frame', type=Path, help='locked frame, required to project lanes with zero rows')
    parser.add_argument('--base', required=True, type=Path, help='baseline JSONL verified against the sample lock')
    args = parser.parse_args()
    with args.lock.open() as stream, spooled_lock(stream) as lock:
        if lock['sha256'] != args.sample:
            raise ValueError('wrong active lock')
        frame = json.loads(args.frame.read_bytes())['lanes'] if args.frame else None
        with args.base.open() as base:
            print(publish(lock, args.folder, args.contract, baseline=map(json.loads, base), frame=frame))
