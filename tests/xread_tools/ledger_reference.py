"""Compare independently generated L3 ledger bytes with a replay and retain mismatches."""
from itertools import zip_longest
import json
from contextlib import contextmanager, closing

from corpus_manifest import write_new
from ledger_view import encoded, expand
from ledger_writer import sidecar
from s3a.oracle_refused_gains import read_metadata
from stream_json import events
from stream_layers import file_hash


def stored_entries(path):
    for field, kind, value in events(path):
        if field == 'ledger' and kind == 'item':
            yield value


def owner_rows(path):
    with path.open() as source:
        for line in source:
            yield json.loads(line)


def first_difference(actual, reference, reader):
    with_missing = object()
    for i, (a, r) in enumerate(zip_longest(reader(actual), reader(reference), fillvalue=with_missing)):
        if a is with_missing or r is with_missing or encoded(a) != encoded(r):
            return dict(entry_index=i, actual_entry=None if a is with_missing else a,
                        reference_entry=None if r is with_missing else r)
    return None


def diagnosis(actual, reference, owners):
    if not reference.is_file():
        return dict(entry_index=None, reason='reference missing')
    # Compare expanded values first, so a changed receipt shared by multiple
    # attributions points to the first edge it affects.
    try:
        if not owners:
            try:
                difference = first_difference(actual, reference, expand)
                if difference:
                    return difference
            except (KeyError, TypeError, ValueError):
                pass  # A v1 or malformed reference can still have readable stored rows.
        difference = first_difference(actual, reference, owner_rows if owners else stored_entries)
        return difference or dict(entry_index=None, reason='only metadata, tables or encoding differs')
    except (KeyError, TypeError, ValueError) as exc:
        return dict(entry_index=None, reason=f'invalid reference: {exc}')


LEDGERS = ('ledger.json', 'disabled-ledger.json')
SIDES = ('base', 'candidate', 'arm')
OBSERVATION_FILES = ('run.json', 'owners.jsonl', 'flow.jsonl', 'exact-calls.json')


def observation_hashes(folder):
    return {side: {name: file_hash(folder/side/name) for name in OBSERVATION_FILES}
            for side in (*SIDES, 'disabled')}


def preflight(root, lanes, evidence):
    if not root.is_dir():
        raise ValueError(f'missing reference root: {root}')
    receipts = {}
    for lane in lanes:
        for name in LEDGERS:
            path = root/lane/name
            if not path.is_file():
                raise ValueError(f'missing reference: {path}')
            with closing(events(path)) as fields:
                key, kind, version = next(fields, (None, None, None))
            if (key, kind) != ('ledger_format', 'value') or type(version) is not int or version not in (2, 3):
                raise ValueError(f'reference requires v2 or v3 header: {path}')
            if not sidecar(path).is_file():
                raise ValueError(f'missing reference: {sidecar(path)}')
        path = evidence/lane/'replay.json'
        # A missing or unusable receipt cannot authorize reuse. Run G3 and
        # retain its outputs and the round-1 diagnostics in that case.
        try:
            receipt = read_metadata(path)
        except (FileNotFoundError, ValueError):
            receipt = {}
        receipts[lane] = receipt if isinstance(receipt, dict) else {}
    return receipts


def hash_pair(actual, expected):
    return dict(actual_sha256=actual, replay_sha256=expected)


def input_checks(folder, evidence, replay):
    expected = replay.get('observations', {})
    checks = {}
    for side in SIDES:
        side_hashes = expected.get(side) if isinstance(expected, dict) else None
        for name in OBSERVATION_FILES:
            path = folder/side/name
            digest = side_hashes.get(name) if isinstance(side_hashes, dict) else None
            checks[f'{side}/{name}'] = hash_pair(file_hash(path) if path.is_file() else None, digest)
    for stem in ('attributions', 'certificates'):
        path = evidence/(stem + '.json')
        checks[path.name] = hash_pair(file_hash(path) if path.is_file() else None, replay.get(stem + '_sha256'))
    return checks


def mismatches(checks):
    return {k: v for k, v in checks.items()
            if not v['actual_sha256'] or v['actual_sha256'] != v['replay_sha256']}


@contextmanager
def record_input_refusal(folder, checks):
    """Preserve the input diagnosis even when G3 also rejects the changed inputs."""
    try:
        yield
    except (ValueError, KeyError, OSError) as exc:
        differences = mismatches(checks)
        if differences:
            path = folder/'ledger-diff.json'
            write_new(path, dict(differences=differences, comparison_error=str(exc)))
            raise ValueError(f'replay/L3 ledger mismatch: {path}') from exc
        raise


def compare_reference(folder, reference, replay, checks, results, lane):
    """Return pending receipts, retaining all outputs on a mismatch."""
    receipts = {}
    failures = []
    for name, result in results.items():
        ledger = folder/name
        bindings = dict(checks)
        prefix = 'disabled_' if name == 'disabled-ledger.json' else ''
        bindings['ledger_sha256'] = hash_pair(result['ledger_sha256'], replay.get(prefix + 'ledger_sha256'))
        if not prefix or 'disabled_owner_ledger_sha256' in replay:
            bindings['owner_ledger_sha256'] = hash_pair(result['owner_ledger_sha256'],
                                                       replay.get(prefix + 'owner_ledger_sha256'))
        differences = mismatches(bindings)
        if replay.get('accepted') is not True or replay.get('lane') != lane:
            differences['replay.json'] = dict(reason='foreign or unaccepted replay receipt')
        artifacts = {}
        for local, ref in ((ledger, reference/name), (sidecar(ledger), sidecar(reference/name))):
            owners = local != ledger
            local_hash = file_hash(local) if owners else result['ledger_sha256']
            ref_hash = file_hash(ref) if ref.is_file() else None
            record = dict(reference_path=str(ref.absolute()), reference_sha256=ref_hash,
                          reference_size=ref.stat().st_size if ref_hash else None,
                          actual_sha256=local_hash, actual_size=local.stat().st_size)
            artifacts[local.name] = record
            if local_hash != ref_hash or record['actual_size'] != record['reference_size']:
                differences[local.name] = diagnosis(local, ref, owners)
            elif owners and local_hash != result['owner_ledger_sha256']:
                differences[local.name] = dict(reason='sidecar differs from ledger metadata')
        receipt = dict(encoder_version=result['ledger_format'], changes=result['changes'],
                       artifacts=artifacts, replay_checks=bindings)
        if differences:
            path = ledger.with_name(ledger.stem + '-diff.json')
            write_new(path, dict(receipt, differences=differences))
            failures.append(str(path))
        receipts[ledger] = receipt
    if failures:
        raise ValueError('replay/L3 ledger mismatch: ' + ', '.join(failures))
    return receipts


def publish_equality(receipts):
    for ledger, receipt in receipts.items():
        write_new(ledger.with_name(ledger.stem + '-equality.json'), receipt)
    for ledger in receipts:
        sidecar(ledger).unlink()
        ledger.unlink()
