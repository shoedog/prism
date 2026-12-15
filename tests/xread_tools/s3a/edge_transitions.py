"""Pair signed edge occurrences, preserving both full records and duplicate counts."""
from collections import Counter, defaultdict
import json

from ledger_view import encoded


def bucket(edge):
    # A moved definition may vary only in its two byte coordinates. Every
    # other endpoint/owner field stays in the key, including the full use.
    payload = dict(edge)
    del payload['label']
    node = payload['from_node']
    if 'Variable' in node:
        var = dict(node['Variable'])
        del var['start_byte'], var['end_byte']
        payload['from_node'] = dict(Variable=var)
    return encoded(payload)


def label_name(label):
    if isinstance(label, str):
        return label
    doubt = label['NameOnly']
    return next(iter(doubt)) if isinstance(doubt, dict) else doubt


def by_def(pool):
    result = defaultdict(list)
    for record in pool:
        result[encoded(json.loads(record)['from_node'])].append(record)
    return result


def edge_transitions(read_changes):
    # Read the signed attribution stream twice. Keep positive rows only for
    # buckets containing a negative row (298 negatives in attempt-03).
    removed, added = defaultdict(Counter), defaultdict(Counter)
    for change in read_changes():
        edge = change['before']
        if edge is not None:
            removed[bucket(edge)][encoded(edge)] += 1
    total_added = 0
    for change in read_changes():
        edge = change['after']
        if edge is not None:
            total_added += 1
            key = bucket(edge)
            if key in removed:
                added[key][encoded(edge)] += 1

    pairs, matrix = [], defaultdict(Counter)
    def pair(left, right, old, new, kind):
        count = min(left[old], right[new])
        before, after = json.loads(old), json.loads(new)
        pairs.append(dict(before=before, after=after, count=count))
        matrix[label_name(before['label']), label_name(after['label'])][kind] += count
        for pool, key in ((left, old), (right, new)):
            pool[key] -= count
            if not pool[key]:
                del pool[key]

    for key, left in removed.items():
        right = added[key]
        # Match exact endpoint bytes before attempting same-line replacements.
        # Keep ambiguous many-label or many-definition groups unpaired.
        old_defs, new_defs = by_def(left), by_def(right)
        for node, old in old_defs.items():
            new = new_defs[node]
            if len(old) == len(new) == 1:
                pair(left, right, old[0], new[0], 'same_endpoints')
        if len(left) == len(right) == 1:
            old, new = next(iter(left)), next(iter(right))
            pair(left, right, old, new, 'replaced_def')
    return dict(pairs=pairs, matrix=[
        dict(before=a, after=b, same_endpoints=n['same_endpoints'], replaced_def=n['replaced_def'])
        for (a,b),n in sorted(matrix.items())],
        unpaired_removed=sum(sum(pool.values()) for pool in removed.values()),
        unpaired_added=total_added-sum(p['count'] for p in pairs))
