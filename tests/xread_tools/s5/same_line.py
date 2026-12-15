"""Bind SameLine transitions to observed definitions in their own function."""
from collections import defaultdict
from pathlib import Path

from s0b_locks import validate_lock
from s5.loop_kill import captured_pairs


def use_line_witnesses():
    path = Path(__file__).with_name('use_line_witnesses.v1.json')
    return {s['owner_key']['path']: s for s in validate_lock(path.name, path.read_bytes())['witnesses']}


def guava_pairs(folder, spec, by_owner, candidate):
    key = spec['owner_key']
    local = by_owner.get((key['path'], tuple(key['owner'])), {})
    wanted = {(g['start_byte'], g['end_byte'], g['path']): g['line'] for g in spec['gain_sites']}
    if {k: v['line'] for k, v in local.items()} != wanted:
        return set()
    function = spec['from_node']['Variable']
    owner_id = [function['function'], function['function_start_line']]
    owners = [o['owner'] for o in candidate['owners'] if [o['owner'][3], o['line']] == owner_id]
    if (owners != [key['owner']] or candidate['sha256'] != key['sha256']
            or candidate['language'] != key['language']):
        return set()
    defs = {tuple(d[2:]) for d in candidate['defs'] if d[:2] == owner_id}
    if any((line, *site) not in defs for site, line in wanted.items()):
        return set()
    return captured_pairs(folder, spec)


def new_collapses(owners, old_defs, new_defs, added):
    """One old byte plus a distinct gain can collapse a line. Repeated bytes cannot."""
    def starts(defs):
        groups = defaultdict(set)
        for function, first, line, start, end, path in defs:
            groups[function, first, line, path].add(start)
        return groups

    before, after = starts(old_defs), starts(new_defs)
    identities = defaultdict(list)
    for member in owners:
        owner = tuple(member['owner'])
        identities[owner[3], member['line']].append(owner)
    groups = defaultdict(set)
    for function, first, line, start, end, path in added:
        key = function, first, line, path
        matches = identities[function, first]
        if len(matches) == 1 and len(before[key]) < 2 <= len(after[key]) and start not in before[key]:
            groups[matches[0]].add((line, path))
    return groups
