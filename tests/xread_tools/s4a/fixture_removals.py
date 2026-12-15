"""Decision 29's per-owner L2 coverage for fixture-certified definition removals."""
from pathlib import Path

from verify_rows import EXT


# These six association labels have no published span row. Author the exact
# absent spans here and require the enclosing fixture's staged edge obligation.
# The W003 labels and selected read already have published fixed span rows.
ASSOCIATION_LABELS = {
    ('c/s04_forms', 'S071'): ('fixed', 49, 1243, 1251),
    ('c/s04_forms', 'S071B'): ('fixed', 54, 1437, 1445),
    ('c/w04_generic_update_pinned', 'W004'): ('main', 2, 62, 70),
}


def check_fixture_removals(case, removals, files, edge_rows, span_rows, route, failed, receipts, errors):
    expected = {}
    for row in span_rows:
        ident = row['id']
        if row['case'] == case and route['spans'].get(ident) == 'fixed' and ident not in failed:
            expected[row['line'], row['start_byte'], row['end_byte'], row['path_text']] = (ident, None, 'fixed span')
    for row in edge_rows:
        ident = row['id']
        labels = ASSOCIATION_LABELS.get((case, ident))
        if not labels or case != row['lang']+'/'+row['case'] or ident in failed:
            continue
        stage, line, int_start, default_start = labels
        marker_lines = {row['kill_line'], row.get('historical_control', {}).get('def', {}).get('line')}
        marker_lines.update(read['line'] for read in row['xread'])
        if route['rows'].get(ident) != stage or line not in marker_lines:
            continue
        for start, text in ((int_start, 'int'), (default_start, 'default')):
            expected[line, start, start+len(text), text] = (ident, row['owner'], 'supplemental label span')

    path = Path(case).name + '.' + EXT[case.split('/')[0]]
    owners = {tuple(owner['owner']):owner for file in files if file['path'] == path
              for owner in file['owners'] or []}
    for r in removals:
        key, before, ident = r['key'], r['before'], r['certificate_id']
        token = tuple(before[k] for k in ('line','start','end','path'))
        obligation = expected.get(token)
        owner = owners.get(tuple(key['owner']))
        if (key['lane'] != case or key['path'] != path or owner is None or not obligation
                or obligation[1] and not owner['root'] and key['owner'][3] != obligation[1]):
            errors.append([ident, ['uncovered fixture removal', case, key['owner'], token]])
            continue
        if any(tuple(s[k] for k in ('line','start','end','path')) == token for s in owner['spans']):
            errors.append([ident, ['fixture still defines span', case, key['owner'], token]])
            continue
        receipts.append(dict(certificate_id=ident, case=case, owner=key['owner'], before=before,
                             obligation=obligation[0], check=obligation[2]))
