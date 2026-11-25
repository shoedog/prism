"""Generate and verify decision 22's occurrence allowance from an S3a sample lock."""
import argparse
from collections import Counter, defaultdict
import hashlib
import json
from pathlib import Path
import sys

if __name__ == '__main__':
    sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from certify_families import identity, strict_java_write
from oracle_cache import JAVA_HELPER
from sample_lock_guard import check_digest, spooled_lock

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
    return (row['key']['language'] == 'Java' and row['family'] == 'declaration'
            and row['emitter'] == 'java.declared-name' and row['product'] == 'Resolved'
            and span and span['duplicate'] == 0 and row['certificate_id'] == identity(row)
            and row['disposition'] == 'certified' and receipt['labellable'] is True
            and receipt['oracle_binary'] == JAVA_HELPER and proof.get('oracle_binary') == JAVA_HELPER
            and proof.get('status') == 'valid' and proof.get('valid') is True and proof.get('ok') is True
            and any(strict_java_write(span, label) for label in proof.get('labels', [])))


def validate_sample(active):
    if not isinstance(active, str) or len(active) != 64 or any(c not in '0123456789abcdef' for c in active):
        raise ValueError('missing or invalid active sample digest')


def check_sample(observed, active):
    validate_sample(active)
    if observed != active:
        raise ValueError('certificate does not match active sample digest')


def admitted_row(allowance, row):
    ident = row['certificate_id']
    if row['disposition'] in REFUSED or ident in allowance.entries:
        return allowance.certificate(row)
    if row['before'] is None:
        return certified_gain(row)
    return row['disposition'] != 'rule-certified, unsampled' or row['after'] is None


def check_certificate_row(allowance, row, active_sample):
    check_sample(row.get('sample_id'), active_sample)
    if not admitted_row(allowance, row):
        raise ValueError('unverified change outside decision 22: ' + row['certificate_id'])


def verified_lane(cert, lane, active_sample=None):
    if 'disclosed' not in cert:
        if active_sample is not None or any(
                row['disposition'] in REFUSED or
                (row['before'] is None and row['key']['language'] == 'Java')
                for row in cert['ledger']):
            raise ValueError('missing decision 22 disclosure')
        return set()
    if not lane:
        raise ValueError('missing disclosed lane')
    check_sample(cert.get('sample_id'), active_sample)
    allowance = Allowance(DEFAULT, cert['oracle_identity'])
    for row in cert['ledger']:
        check_certificate_row(allowance, row, active_sample)
    allowance.verify_summary(cert, lane)
    return allowance.seen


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
