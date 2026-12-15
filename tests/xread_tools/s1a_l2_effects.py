"""Project versioned L2 decisions onto the historical row inventory."""
import hashlib
import json
from collections import Counter
from pathlib import Path
from s0b_locks import validate_lock

DECISION = 's1a_l2_decision19.v1.json'
S3B_IDS = frozenset({'S178', 'S179'})
S4A_IDS = frozenset({'S071', 'W032'})
S4B_IDS = frozenset({'S073B'})
STAGED_EFFECT_SLICE = {
    'T064': 'S5',
    **dict.fromkeys(S3B_IDS, 'S3b'),
    **dict.fromkeys(S4A_IDS, 'S4a'),
    **dict.fromkeys(S4B_IDS, 'S4b'),
}


def decision_number(rid):
    if rid == 'T064':
        return 32
    if rid in ('S071', 'S073B'):
        return 28
    if rid == 'W032':
        return '11.3'
    return 25 if rid in S3B_IDS else 19


def load_decision(root, number, filename, ids, subset_ids):
    path = root / filename
    if not path.is_file():
        # Isolated synthetic inventories can exercise unrelated rows without the decision.
        if subset_ids is not None and subset_ids.isdisjoint(ids):
            return {}
        raise ValueError(f'missing decision {number}: {path}')
    entries = validate_lock(filename, path.read_bytes())['rows']
    for rid, entry in entries.items():
        if subset_ids is not None and rid not in subset_ids:
            continue
        row = entry['annotation']
        source = (root / row['lang'] / f"{row['case']}.{row['lang']}").read_bytes()
        if hashlib.sha256(source).hexdigest() != entry['source_sha256']:
            raise ValueError(f'{rid}: decision {number} fixture bytes changed')
    return entries


def load_effects(root, *, completed=(), subset_ids=None):
    entries = load_decision(root, 19, DECISION, {'S066', 'W015', 'W015B'}, subset_ids)
    if 'S3b' in completed:
        entries.update(load_decision(root, 25, 's3b_l2_decision25.v1.json', S3B_IDS, subset_ids))
    if 'S4a' in completed:
        entries.update(load_decision(root, 28, 's4a_l2_decision28.v1.json', {'S071'}, subset_ids))
        entries.update(load_decision(root, '11.3', 's4a_l2_w032.v1.json', {'W032'}, subset_ids))
    if 'S4b' in completed:
        entries.update(load_decision(root, 28, 's4b_l2_s073b.v1.json', S4B_IDS, subset_ids))
    if 'S5' in completed:
        entries.update(load_decision(root, 32, 's5_l2_t064.v1.json', {'T064'}, subset_ids))
    return entries


def fixed_row(entry):
    row = entry['annotation']
    historical = dict(label=row['expect_provisional'], kill_line=row['kill_line'])
    if row['id'] == 'T064':
        parameter = entry['historical_control']
        historical.update(parameter, def_line=row['def']['line'])
        fixed = entry['fixed']
        return dict(row, tag='EFFECT', kind='control', historical_control=historical,
                    **(fixed | {'def': {'line': parameter['kill_line'], 'start_byte': fixed['endpoint_bytes']['from'][0]}}))
    if 'def' in entry['fixed']:
        historical['def'] = row['def']
    return dict(row, tag='EFFECT', kind='control', historical_control=historical, **entry['fixed'])


def check_rows(rows, entries, *, authored=False, published=False, complete=True):
    """Validate generated rows, or check and project original PINs into the requested slice."""
    result = []
    seen = set()
    for row in rows:
        rid = row['id']
        if rid not in entries:
            if row['tag'] == 'EFFECT' or 'historical_control' in row:
                raise ValueError(f'{rid}: unapproved decision {decision_number(rid)} effect')
            result.append(row)
            continue
        fixed = fixed_row(entries[rid])
        number = decision_number(rid)
        staged_pin = published and rid in STAGED_EFFECT_SLICE and row['tag'] == 'PIN'
        expected = entries[rid]['annotation'] if authored or staged_pin else fixed
        if authored:
            expected = entries[rid].get('authored', expected)
        if row != expected or rid in seen:
            raise ValueError(f'{rid}: decision {number} row mismatch')
        seen.add(rid)
        result.append(fixed)
    if complete and seen != entries.keys():
        missing = sorted(entries.keys() - seen)
        raise ValueError(f'missing decision {decision_number(missing[0])} rows: {missing}')
    return result


def check_removals(entry, base, candidate, *, already_fixed=False):
    """Bind the observed multiset delta within the named function, excluding its file root."""
    row = entry['annotation']
    number = decision_number(row['id'])
    filename = f"{row['case']}.{row.get('lang', 'c')}"

    def spans(doc):
        owners = [o for f in doc['files'] if f['path'] == filename
                  and f['sha256'] == entry['source_sha256'] for o in f['owners']
                  if not o['root'] and o['owner'][-1] == row['owner']]
        if len(owners) != 1:
            raise ValueError(f"{row['id']}: decision {number} owner mismatch")
        return owners[0]['owner'], Counter((s['start'], s['end'], s['path'], s['line'], s['text']) for s in owners[0]['spans'])

    owner, before = spans(base)
    after_owner, after = spans(candidate)
    dropped = before - after
    name = row['path']
    if number == 32:
        gain = Counter((b, b + len(name.encode()), name, entry['historical_control']['kill_line'], name)
                       for b in entry['gain_bytes'])
        if owner != after_owner or dropped or after - before != gain:
            raise ValueError(f"{row['id']}: decision 32 owner gain mismatch")
        return
    if number == 25 and not already_fixed:
        # These methods also lose unrelated S3b spans (e.g. src on line 8).
        # Check the full owner delta before checking the decision's RHS multiplicity.
        inventory = json.loads((Path(__file__).parent / 's3b/java-fixture-removals.json').read_text())
        key = ':'.join(map(str, owner[:3]))
        approved = Counter(tuple(span) for k, span in inventory['java/' + row['case']] if k == key)
        if dropped != approved:
            raise ValueError(f"{row['id']}: decision 25 owner removal inventory mismatch")
        dropped = Counter({span: n for span, n in dropped.items() if span[2] == name})
    if row['id'] in S4A_IDS or row['id'] in S4B_IDS:
        if owner != after_owner:
            raise ValueError(f"{row['id']}: decision {number} owner mismatch")
        # Operator/type text can also disappear. Bind every removal of the named path.
        dropped = Counter({s: n for s, n in dropped.items() if s[2] == name})
    rhs_text = entry.get('rhs_text', name)
    expected = Counter((b, b + len(rhs_text.encode()), name, rhs_text) for b in entry['rhs_removal_bytes'])
    actual = Counter((s, e, path, text) for s, e, path, line, text in dropped.elements())
    surviving_rhs = any(span[0] in entry['rhs_removal_bytes'] for span in after)
    if already_fixed:
        expected.clear()  # An admitted base has already removed these RHS definitions.
    if (number == 25 and owner != after_owner) or after - before or surviving_rhs or actual != expected:
        raise ValueError(f"{row['id']}: decision {number} owner RHS removal mismatch")
