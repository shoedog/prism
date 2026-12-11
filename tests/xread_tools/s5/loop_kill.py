"""Join the frozen CPython loop-kill pairs to their four observed captures."""
from collections import Counter, defaultdict
from pathlib import Path

from ledger_view import encoded
from s0b_locks import validate_lock
from stream_layers import rows


LOCK = Path(__file__).with_name('loop_kill_witnesses.v1.json')


def load_witnesses():
    return validate_lock(LOCK.name, LOCK.read_bytes())


def capture_labels(folder, spec):
    """Read multiplicity and every label at each target using this side's owner table."""
    key = spec['owner_key']
    refs = []
    seen = set()
    for row in rows(folder / 'owner-table.jsonl'):
        if row['id'] in seen:
            raise ValueError('duplicate capture owner index')
        seen.add(row['id'])
        if row['key'] == key:
            refs.append(row['id'])
    labels = defaultdict(Counter)
    if len(refs) != 1:
        return labels
    owners = [refs[0], refs[0]]
    targets = {encoded(pair['to_node']) for pair in spec['pairs']}
    for edge in rows(folder / 'flow.jsonl'):
        if edge['owners'] == owners and edge['from_node'] == spec['from_node']:
            target = encoded(edge['to_node'])
            if target in targets:
                labels[target][encoded(edge['label'])] += 1
    return labels


def witnessed_pairs(spec, folder, old, new, arm, by_owner):
    key = spec['owner_key']
    binding = spec['from_node']['Variable']['path']['base']
    local = by_owner.get((key['path'], tuple(key['owner'])), {})
    gains = spec['gain_sites']
    expected_gains = {
        (g['start_byte'], g['end_byte'], binding): {k: g[k] for k in ('line', 'certificate', 'refused_shape')}
        for g in gains
    }
    if local != expected_gains:
        return set()

    disabled = [r for r in rows(folder / 'disabled/s5-profile.jsonl') if r['path'] == key['path']]
    if len(disabled) != 1:
        return set()
    captures = dict(base=old, disabled=disabled[0], candidate=new, arm=arm)
    defs, members = {}, {}
    function = spec['preexisting_write'][:2]
    for side, capture in captures.items():
        if (capture['sha256'], capture['language']) != (key['sha256'], key['language']):
            return set()
        # Graph definitions carry the function name and start line. Refuse ambiguous joins.
        matches = [o for o in capture['owners'] if [o['owner'][3], o['line']] == function]
        if len(matches) != 1 or matches[0]['owner'] != key['owner']:
            return set()
        members[side] = matches[0]
        defs[side] = Counter(tuple(d) for d in capture['defs'] if d[:2] == function)
    base, candidate = defs['base'], defs['candidate']
    if (defs['disabled'] != base or defs['arm'] != candidate or members['disabled'] != members['base']
            or candidate - base != Counter(map(tuple, spec['added_defs']))
            or base - candidate != Counter(map(tuple, spec['removed_defs']))
            or base[tuple(spec['preexisting_write'])] != 1):
        return set()

    def decisions(side):
        return Counter(map(encoded, members[side]['aliases']['decisions']))

    twins = Counter(encoded(dict(spec['twin_decision'], path=binding, line=g['line'],
                                 start=g['start_byte'], end=g['end_byte'])) for g in gains)
    if decisions('candidate') != decisions('base') + twins:
        return set()

    return captured_pairs(folder, spec)


def frozen_pairs(spec):
    key = spec['owner_key']
    for pair in spec['pairs']:
        edge = dict(owners=[key, key], from_node=spec['from_node'], to_node=pair['to_node'])
        yield dict(before=dict(edge, label=spec['old_label']),
                   after=dict(edge, label=spec['new_label']), count=pair['count'])


def expected_witnesses(spec, capture):
    """The source and owner trigger the obligation even if the signed delta is empty."""
    key = spec['owner_key']
    expected = Counter()
    if (all(capture[k] == key[k] for k in ('path', 'sha256', 'language'))
            and any(o['owner'] == key['owner'] for o in capture['owners'])):
        for pair in frozen_pairs(spec):
            expected[encoded(pair)] += pair['count']
    return expected


def captured_pairs(folder, spec):
    sides = dict(base='before', disabled='before', candidate='after', arm='after')
    observed = {side: capture_labels(folder / side, spec) for side in sides}
    admitted = set()
    for pair in frozen_pairs(spec):
        target = encoded(pair['before']['to_node'])
        if all(observed[side][target] == {encoded(pair[state]['label']): pair['count']}
               for side, state in sides.items()):
            admitted.add(encoded(pair))
    return admitted
