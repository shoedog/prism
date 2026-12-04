"""Inputs and published outputs bound by a replay comparison."""
import ast
from pathlib import Path

from compare_layers import comparison_authority
from corpus_manifest import sha
from ledger_reference import LEDGERS, OBSERVATION_FILES, SIDES, hash_pair, mismatches
from ledger_writer import sidecar
from reader_custody import S4A_CONTRACT, check_inventory
from s3a.oracle_refused_gains import check_header, has_reader_header, read_metadata, verify_reuse
from stream_layers import file_hash, rows


HERE = Path(__file__).resolve().parent
# ingest(), project(), validate_disk() and lane_scope() can consume these files.
OPTIONAL_FILES = ('owner-table.jsonl', 'intervention.json', 'catalogue.json', 'family-files.jsonl',
                  'family-scope.json', 'observer-scope.json')


def comparator_hashes(directory=HERE):
    """Walk both entry points and their transitive local imports, including function-local imports."""
    pending = ['compare_layers', 'stream_layers']
    hashes = {}
    while pending:
        name = pending.pop().replace('.', '/') + '.py'
        path = directory/name
        if name in hashes:
            continue
        source = path.read_bytes()
        hashes[name] = sha(source)
        for node in ast.walk(ast.parse(source, filename=str(path))):
            if isinstance(node, ast.ImportFrom):
                names = [node.module] if node.module else []
            elif isinstance(node, ast.Import):
                names = [alias.name for alias in node.names]
            else:
                continue
            pending.extend(name for name in names if (directory/(name.replace('.', '/') + '.py')).is_file())
    return hashes


def comparison_inputs(folder, manifest):
    inputs = {'manifest': file_hash(manifest), 'certificate-authority': comparison_authority(),
              'rule_families.json': file_hash(HERE/'rule_families.json')}
    for side in (*SIDES, 'disabled'):
        for name in OPTIONAL_FILES:
            path = folder/side/name
            if path.exists():
                inputs[f'{side}/{name}'] = file_hash(path)
    return inputs


def reusable_comparison(folder, reference, replay, checks, manifest, identity, lane, mode, scope, active_sample=None, *, certificates=None):
    """Both compares must qualify. Return summary fields from the hash-verified ordinary ledger."""
    if (mismatches(checks) or replay.get('accepted') is not True
            or replay.get('written_ledgers') != list(LEDGERS) or type(replay.get('changes')) is not int
            or not identity.get('frame') or not identity.get('scope') or identity.get('lane') != lane):
        return None
    binding = dict(lane=lane, mode=mode, frame=identity['frame'], scope=scope)
    if any(k not in replay or replay[k] != value for k, value in binding.items()):
        return None
    checks = dict(checks, frame=hash_pair(identity['frame'], replay['frame']))
    observations = replay['observations']
    if set(observations) != {*SIDES, 'disabled'} or any(
            not isinstance(v, dict) or set(v) != set(OBSERVATION_FILES) for v in observations.values()):
        return None
    for name in OBSERVATION_FILES:
        path = folder/'disabled'/name
        checks['disabled/'+name] = hash_pair(file_hash(path) if path.is_file() else None, observations['disabled'][name])
    for field, prefix, values in [('comparator_sha256', 'code/', comparator_hashes()),
                                  ('comparison_inputs', 'input/', comparison_inputs(folder, manifest))]:
        expected = replay.get(field)
        if not isinstance(expected, dict) or expected.keys() != values.keys():
            return None
        checks.update({prefix+k: hash_pair(v, expected[k]) for k, v in values.items()})
    checks['intervention.json'] = hash_pair(checks['input/arm/intervention.json']['actual_sha256'],
                                            replay.get('intervention_sha256'))
    if mismatches(checks):
        return None

    ledgers = {}
    for name in LEDGERS:
        path = reference/name
        prefix = 'disabled_' if name == 'disabled-ledger.json' else ''
        ledger_hash = file_hash(path)
        owner_hash = file_hash(sidecar(path))
        checks[name] = hash_pair(ledger_hash, replay.get(prefix+'ledger_sha256'))
        checks[sidecar(path).name] = hash_pair(owner_hash, replay.get(prefix+'owner_ledger_sha256'))
        if mismatches(checks):
            return None
        try:
            header = read_metadata(path, skip=('edge_owner_table','certificate_table','ledger'))
        except ValueError:
            return None
        disabled_control = prefix and active_sample is not None and replay.get('contract') == S4A_CONTRACT
        if (header.get('control_only') and not disabled_control or header.get('ledger_format') != 3 or header.get('owner_ledger') != sidecar(path).name
                or header.get('owner_ledger_sha256') != owner_hash or header.get('exact_call_parity') != 'pass'
                or type(header.get('owners')) is not int or type(header.get('changes')) is not int
                or header['changes'] != (0 if prefix else replay.get('changes'))):
            return None
        ledgers[name] = dict(path=str(path.resolve()), ledger_sha256=ledger_hash, owner_ledger_sha256=owner_hash)
        if not prefix:
            if replay.get('control_only') or header.get('disclosed') != replay.get('disclosed'):
                return None
            try:
                if active_sample is not None or has_reader_header(header) or has_reader_header(replay):
                    check_header(header,active_sample)
                    check_header(replay,active_sample)
                    for side in SIDES:
                        check_inventory(rows(folder/side/'owners.jsonl'), lane, active_sample)
                if certificates is None or file_hash(certificates) != replay.get('certificates_sha256'):
                    return None
                verify_reuse(certificates, lane, active_sample)
            except ValueError:
                return None
            if 'disclosed' in header:
                from s3a.oracle_refused_gains import DEFAULT
                if header['disclosed'].get('allowance_sha256') != file_hash(DEFAULT):
                    return None
            summary = dict(header, ledger_sha256=ledger_hash)
    receipt = dict(reason='Fresh observations, evidence, comparator and replay artifacts match',
                   identity=binding, checks=checks, ledgers=ledgers)
    return summary, receipt
