"""Generate and verify decision 22's occurrence allowance from an S3a sample lock."""
import argparse
from functools import lru_cache
from collections import Counter, defaultdict
import hashlib
import json
from pathlib import Path
import sys

if __name__ == '__main__':
    sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from certify_families import identity, strict_java_write
from oracle_cache import JAVA_HELPER
from java_inspection import consistent, matches
import reader_custody
from reader_custody import LaneProjection
from sample_lock_guard import check_digest, spooled_lock
from stream_json import events

DEFAULT = Path(__file__).with_suffix('.json')
REASONS = {'unsupported Java or missing syntactic oracle': None, 'invalid Java syntax/oracle': JAVA_HELPER}
REFUSED = ('invalid-oracle', 'UNVERIFIED')


def pinned_oracle():
    return json.loads(DEFAULT.read_bytes())['oracle_identity']


def header(oracle):
    return dict(decision=22, oracle_identity=oracle, java_helper_sha256=JAVA_HELPER)


def entry(row, receipt, ident):
    key, span = row['key'], row['after']
    reason = receipt['reason']
    if (row['before'] is None and span and span['duplicate'] == 0 and key['language'] == 'Java'
            and row['family'] == 'declaration' and row['product'] == 'Resolved'
            and row['emitter'] == 'java.declared-name' and receipt['labellable'] is False
            and reason in REASONS and receipt['oracle_binary'] == REASONS[reason]):
        return dict(id=ident, lane=key['lane'], path=key['path'], sha256=key['sha256'],
                    span={k: span[k] for k in ('start', 'end', 'line', 'path')}, reason=reason)


class Allowance:
    """Match each refused occurrence once. Retain the observed subset for reporting."""
    contract = 'decision-22'

    def claims(self, row):
        return row['certificate_id'] in self.entries

    def complete(self):
        return self.seen == self.entries.keys()

    def __init__(self, path, oracle):
        raw = path.read_bytes()
        if path != DEFAULT and raw != DEFAULT.read_bytes():
            raise ValueError('decision 22 requires the committed allowance bytes')
        self.sha256 = hashlib.sha256(raw).hexdigest()
        doc = json.loads(raw)
        if not oracle or oracle != doc.get('oracle_identity'):
            raise ValueError('wrong decision 22 oracle identity')
        self.oracle = oracle
        entries = doc.pop('entries')
        self.entries = {e['id']: e for e in entries}
        if doc != header(oracle) or len(self.entries) != len(entries):
            raise ValueError('invalid decision 22 authority or duplicate allowance ID')
        self.seen = set()

    def match(self, row, receipt, ident):
        if ident not in self.entries or entry(row, receipt, ident) != self.entries[ident]:
            return False
        if ident in self.seen:
            raise ValueError('duplicate disclosed gain: ' + ident)
        self.seen.add(ident)
        return True

    def certificate(self, row):
        ident = row['certificate_id']
        observation = row['oracle']
        return (row['disposition'] == 'invalid-oracle'
                and ident == identity(row)
                and observation and observation.get('valid') is False and observation['ok'] is False
                and observation.get('status') == 'invalid-oracle' and observation.get('labels') == []
                and 'oracle_binary' in observation
                and observation['oracle_binary'] == row['labellability']['oracle_binary']
                and observation['reason'] == row['labellability']['reason']
                and row['after'] is not None
                and matches(row['key'],observation.get('inspection'),observation['oracle_binary'],'--strict')
                and matches(row['key'],row['labellability'].get('inspection'),observation['oracle_binary'],'--geometry')
                and observation['inspection'].get('binary_sha256') == JAVA_HELPER
                and row['labellability']['inspection'].get('binary_sha256') == JAVA_HELPER
                and observation['configuration'] == row['key']['config']
                and observation['inspection']['source_path']==row['labellability']['inspection']['source_path']
                and row['labellability'].get('token') == [row['after']['start'],row['after']['end'],row['after']['line']]
                and self.match(row, row['labellability'], ident))

    def expected(self, lane=None):
        return {i for i,e in self.entries.items() if lane is None or e['lane'] == lane}

    def summary(self, lane=None, *, files=False):
        counts = defaultdict(Counter)
        by_file = defaultdict(lambda: defaultdict(Counter))
        for ident in self.seen:
            e = self.entries[ident]
            if lane is None or lane == e['lane']:
                counts[e['lane']][e['reason']] += 1
                if files:
                    by_file[e['lane']][e['reason']][e['path']] += 1
        result = dict(count=sum(sum(c.values()) for c in counts.values()),
                      allowance_sha256=self.sha256, by_lane_reason=dict(counts))
        if files:
            result['by_lane_reason_file'] = dict(by_file)
        return result

    def verify_summary(self, cert, lane=None):
        if (cert.get('oracle_identity') != self.oracle or self.seen != self.expected(lane)
                or cert.get('disclosed') != self.summary()):
            raise ValueError('stale or inconsistent decision 22 disclosure')


def certified_gain(row):
    span = row['after']
    receipt, proof = row['labellability'], row.get('oracle') or {}
    labels = proof.get('labels', [])
    if len(labels) != 1 or not span:
        return False
    label = labels[0]
    if (row['family'], row['emitter']) == ('plain-update', 'java.update-operand'):
        write = (label.get('label') == 'WRITE' and label.get('role') == 'update-nested-init'
                 and label.get('basis') == 'java-rule:update-operand' and label.get('text') == span['path']
                 and all(label.get(k) == span[k] for k in ('start','end','line')))
    else:
        write = (row['family'] == 'declaration' and row['emitter'] == 'java.declared-name'
                 and strict_java_write(span, label))
    return (write and row['key']['language'] == 'Java' and row['product'] == 'Resolved'
            and span and span['duplicate'] == 0 and row['certificate_id'] == identity(row)
            and row['disposition'] == 'certified' and receipt['labellable'] is True
            and receipt['oracle_binary'] == JAVA_HELPER and proof.get('oracle_binary') == JAVA_HELPER
            and proof.get('status') == 'valid' and proof.get('valid') is True and proof.get('ok') is True
            and consistent(row,receipt,proof,JAVA_HELPER))


def validate_sample(active):
    if not isinstance(active, str) or len(active) != 64 or any(c not in '0123456789abcdef' for c in active):
        raise ValueError('missing or invalid active sample digest')


@lru_cache(maxsize=1)
def java_policy():
    from verdict import load_policy
    return load_policy()


def check_sample(observed, active):
    validate_sample(active)
    if observed != active:
        raise ValueError('certificate does not match active sample digest')


def reader_allowance(contract, oracle=None):
    if contract == 'decision-22':
        return Allowance(DEFAULT, pinned_oracle() if oracle is None else oracle)
    if contract == reader_custody.S5_CONTRACT:
        from s5_frame_allowance import FrameAllowance
        return FrameAllowance()


def admitted_row(allowance, row):
    if row['disposition'] in REFUSED or allowance.claims(row):
        return allowance.certificate(row)
    if row['before'] is None:
        if allowance.contract == reader_custody.S5_CONTRACT and row['key']['language'] != 'Java':
            return row['disposition'] == 'certified'
        return certified_gain(row)
    return row['disposition'] != 'rule-certified, unsampled' or row['after'] is None


def check_certificate_row(allowance, row, projection):
    check_sample(row.get('sample_id'), projection.sample)
    projection.consume(row)
    if allowance is None:
        admitted = (row['disposition'] not in REFUSED and
                    (row['before'] is not None or row['key']['language'] != 'Java' or certified_gain(row)))
    else:
        admitted = admitted_row(allowance,row)
    if (admitted and row['key']['language']=='Java' and row['before'] and row['after'] is None):
        receipt, proof, span = row['labellability'],row.get('oracle'),row['before']
        if receipt['labellable']:
            from verdict import decision, policy_key
            labels = (proof or {}).get('labels',[])
            admitted = (row['disposition']=='certified' and proof and proof.get('ok') is True
                        and proof.get('valid') is True and proof.get('status')=='valid'
                        and proof.get('oracle_binary')==JAVA_HELPER and len(labels)==1
                        and consistent(row,receipt,proof,JAVA_HELPER))
            if admitted:
                label = labels[0]
                admitted = (all(label.get(k)==span[k] for k in ('start','end','line'))
                            and decision(java_policy(),policy_key(label['label'],label['role'],label.get('sub'),
                                context=label.get('context')))=='must-not-define')
        else:
            admitted = row['disposition']=='rule-certified, unsampled' and proof is None
    if not admitted:
        contract = 'decision 33' if projection.contract == reader_custody.S5_CONTRACT else 'decision 22'
        raise ValueError(f'unverified change outside {contract}: ' + row['certificate_id'])


HEADER_TYPES = dict(sample_id=str, contract=str, oracle_identity=str, accepted=bool,
                    disclosed=dict, control_only=bool)


def decode_field(key, value, kind='value'):
    if kind != 'value' or type(value) is not HEADER_TYPES[key]:
        raise ValueError('invalid certificate header field: '+key)
    if key == 'accepted' and value is not True:
        raise ValueError('unaccepted certificate')
    return value


def check_header(cert, active_sample):
    for key in HEADER_TYPES.keys() & cert.keys():
        decode_field(key, cert[key])
    check_sample(cert.get('sample_id'),active_sample)
    if cert.get('accepted') is not True or 'oracle_identity' not in cert or cert.get('control_only'):
        raise ValueError('invalid or control-only production certificate header')
    contract = cert.get('contract')
    if (contract not in ('strict-only','decision-22',reader_custody.S4A_CONTRACT,reader_custody.S5_CONTRACT)
            or reader_custody.index(active_sample)[1]['contract'] != contract
            or ('disclosed' in cert) != (contract in ('decision-22',reader_custody.S5_CONTRACT))):
        raise ValueError('wrong certificate reader contract')
    if contract in reader_custody.ALL_CHANGES_CONTRACTS or reader_custody.all_changes_custody_supplied():
        reader_custody.held_proofs(active_sample, contract)


def java_change(row):
    return row['key']['language'] == 'Java' and row['before'] != row['after']


def has_reader_header(doc):
    return any(field in doc for field in ('contract', 'sample_id', 'disclosed'))


def verified_lane(cert, lane, active_sample=None, *, sensitivity_control=False):
    contract = cert.get('contract')
    if contract is None:
        # The disabled-arm equality check has a caller-created empty ledger.
        # A production reader with custody must check its independently held contract.
        equality_control = sensitivity_control and cert == dict(accepted=True, ledger=[], control_only=True)
        if reader_custody.all_changes_custody_supplied() and not equality_control:
            raise ValueError('missing certificate reader contract for supplied custody')
        if active_sample is not None or has_reader_header(cert) or any(
                row['disposition'] in REFUSED or java_change(row) for row in cert['ledger']):
            raise ValueError('missing certificate reader contract')
        for key in HEADER_TYPES.keys() & cert.keys():
            decode_field(key, cert[key])
        if cert.get('accepted') is not True or (cert.get('control_only') and not sensitivity_control):
            raise ValueError('unaccepted or control-only certificate')
        return set()
    check_header(cert, active_sample)
    projection = LaneProjection(lane, active_sample)
    allowance = reader_allowance(contract, cert['oracle_identity'])
    if not isinstance(cert.get('ledger'), list):
        raise ValueError('missing certificate ledger array')
    for row in cert['ledger']:
        check_certificate_row(allowance, row, projection)
    projection.finish()
    if allowance:
        allowance.verify_summary(cert, lane)
        return allowance.seen
    return set()


def record_metadata(header, key, kind, value):
    if key in HEADER_TYPES:
        header[key] = decode_field(key, value, kind)
    elif kind == 'array':
        header[key] = []
    elif kind == 'item':
        header[key].append(value)
    else:
        header[key] = value


def read_metadata(path, *, skip=()):
    header = {}
    for key, kind, value in events(path):
        if key not in skip:
            record_metadata(header, key, kind, value)
    return header


def certificate_rows(path, header, *, keep_metadata=False):
    found = False
    for key, kind, value in events(path):
        if key == 'ledger':
            if kind == 'array':
                found = True
            elif kind == 'item':
                yield value
        elif keep_metadata or key in HEADER_TYPES:
            record_metadata(header, key, kind, value)
    if not found:
        raise ValueError('missing certificate ledger array')


def read_certificate(path):
    doc = {}
    doc['ledger'] = list(certificate_rows(path, doc, keep_metadata=True))
    return doc


def verify_reuse(path, lane, active_sample):
    header = {}
    if active_sample is None:
        for row in certificate_rows(path, header):
            if row['disposition'] in REFUSED or java_change(row):
                raise ValueError('missing certificate reader contract')
        verified_lane(dict(header, ledger=[]), lane)
        return
    projection = LaneProjection(lane, active_sample)
    allowance = reader_allowance(projection.contract)
    for row in certificate_rows(path, header):
        check_certificate_row(allowance,row,projection)
    projection.finish()
    check_header(header,active_sample)
    if allowance:
        allowance.verify_summary(header,lane)
        return header['disclosed']


def lock_entries(path):
    with path.open() as stream, spooled_lock(stream) as lock:
        check_digest(lock, lock['sha256'])
        if lock['oracle_identity'] != pinned_oracle():
            raise ValueError('wrong decision 22 oracle identity')
        entries = {}
        for row in lock['rows']:
            if row['before'] is not None:
                continue
            ident = identity(row)
            receipt = lock['eligibility'][ident]
            if receipt['labellable']:
                if row['key']['language'] == 'Java' and receipt['oracle_binary'] != JAVA_HELPER:
                    raise ValueError('foreign Java helper: ' + ident)
                continue
            item = entry(row, receipt, ident)
            if not item or ident in entries:
                raise ValueError('unexpected or duplicate refused gain: ' + ident)
            entries[ident] = item
        return entries


def generate(path):
    entries = lock_entries(path)
    if len(entries) != 1984:
        raise ValueError('wrong decision 22 population')
    ordered = sorted(entries.values(), key=lambda e: (e['lane'], e['path'], e['span']['start'], e['id']))
    return json.dumps(header(pinned_oracle()), indent=2)[:-2] + ',\n  "entries": [\n' + ',\n'.join(
        '    ' + json.dumps(e, separators=(',', ':')) for e in ordered) + '\n  ]\n}\n'


def check(path):
    expected = Allowance(DEFAULT, pinned_oracle()).entries
    actual = lock_entries(path)
    missing = sorted(expected.keys() - actual.keys())
    extra = sorted(actual.keys() - expected.keys())
    changed = {i: dict(expected=expected[i], actual=actual[i]) for i in sorted(expected.keys() & actual.keys())
               if actual[i] != expected[i]}
    return dict(equal=not (missing or extra or changed), expected=len(expected), actual=len(actual),
                missing=missing, extra=extra, changed=changed)


def main(argv):
    parser = argparse.ArgumentParser(description=__doc__, usage='%(prog)s LOCK OUT | %(prog)s check LOCK')
    if argv[:1] == ['check']:
        parser.add_argument('lock', type=Path)
        args = parser.parse_args(argv[1:])
        try:
            result = check(args.lock)
        except ValueError as exc:
            result = dict(equal=False, error=str(exc))
        print(json.dumps(result, sort_keys=True))
        return 0 if result['equal'] else 1
    parser.add_argument('lock', type=Path)
    parser.add_argument('out', type=Path)
    args = parser.parse_args(argv)
    payload = generate(args.lock)
    with args.out.open('x') as out:
        out.write(payload)
    return 0


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
