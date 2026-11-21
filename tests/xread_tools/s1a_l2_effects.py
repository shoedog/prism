"""Decision 19 releases three L2 PINs for the specified S1a RHS removals."""
import hashlib
from collections import Counter
from s0b_locks import validate_lock

DECISION = 's1a_l2_decision19.v1.json'


def load_effects(root, *, subset_ids=None):
    path = root / DECISION
    if not path.is_file():
        # Isolated synthetic inventories can exercise unrelated rows without the decision.
        if subset_ids is not None and subset_ids.isdisjoint({'S066', 'W015', 'W015B'}):
            return {}
        raise ValueError(f'missing decision 19: {path}')
    entries = validate_lock(DECISION, path.read_bytes())['rows']
    for rid, entry in entries.items():
        if subset_ids is not None and rid not in subset_ids:
            continue
        row = entry['annotation']
        source = (root / row['lang'] / (row['case'] + '.c')).read_bytes()
        if hashlib.sha256(source).hexdigest() != entry['source_sha256']:
            raise ValueError(f'{rid}: decision 19 fixture bytes changed')
    return entries


def fixed_row(entry):
    row = entry['annotation']
    historical = dict(label=row['expect_provisional'], kill_line=row['kill_line'])
    return dict(row, tag='EFFECT', kind='control', historical_control=historical, **entry['fixed'])


def check_rows(rows, entries, *, authored=False, complete=True):
    seen = set()
    for row in rows:
        rid = row['id']
        if rid not in entries:
            if row['tag'] == 'EFFECT' or 'historical_control' in row:
                raise ValueError(f'{rid}: unapproved decision 19 effect')
            continue
        expected = entries[rid]['annotation'] if authored else fixed_row(entries[rid])
        if row != expected or rid in seen:
            raise ValueError(f'{rid}: decision 19 row mismatch')
        seen.add(rid)
    if complete and seen != entries.keys():
        raise ValueError(f'missing decision 19 rows: {sorted(entries.keys() - seen)}')


def check_removals(entry, base, candidate, *, already_fixed=False):
    """Bind the observed multiset delta within the named function, excluding its file root."""
    row = entry['annotation']

    def spans(doc):
        owners = [o for f in doc['files'] if f['path'] == row['case'] + '.c'
                  and f['sha256'] == entry['source_sha256'] for o in f['owners']
                  if not o['root'] and o['owner'][-1] == row['owner']]
        if len(owners) != 1:
            raise ValueError(f"{row['id']}: decision 19 owner mismatch")
        return Counter((s['start'], s['end'], s['path'], s['text'], s['line']) for s in owners[0]['spans'])

    before, after = spans(base), spans(candidate)
    dropped = before - after
    name = row['path']
    expected = Counter((b, b + len(name), name, name) for b in entry['rhs_removal_bytes'])
    actual = Counter(span[:4] for span in dropped.elements())
    surviving_rhs = any(span[0] in entry['rhs_removal_bytes'] for span in after)
    if already_fixed:
        expected.clear()  # The S1a base already removed these RHS definitions.
    if after - before or surviving_rhs or actual != expected:
        raise ValueError(f"{row['id']}: decision 19 owner RHS removal mismatch")
