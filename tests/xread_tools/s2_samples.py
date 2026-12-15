"""Check population continuity across the S1a -> S2 semantic transition.

Within a repair round check-samples still requires identical populations and draws.
Across product slices S1a's output becomes S2's input, including duplicate ordinals.
"""
from collections import Counter
from contextlib import ExitStack
from pathlib import Path
from certify_families import identity, sampling
from corpus_manifest import digest, write_new
from sample_lock_guard import check_digest, spooled_lock


def continuity(old, new):
    for key in ('schema', 'algorithm', 'seed', 'rules', 'max_error'):
        if old[key] != new[key]:
            raise ValueError('sample contract drift: '+key)
    if old['seed'] != 818 or old['algorithm'] != 'sha256-counter-rank-v1':
        raise ValueError('unexpected campaign sampling contract')
    for lock in (old,new):
        if any(lock[k] != v for k,v in sampling(lock).items()):
            raise ValueError('draw differs from deterministic selection')
    def inventory(lock, side, allowed):
        counts, changes = Counter(), Counter()
        for row in lock['rows']:
            if row['before'] != row['after']:
                if row['key']['language'] != allowed:
                    raise ValueError('change to foreign parser')
                changes[row['family']] += 1
            if row[side] is not None:
                counts[digest([row['key'], row[side], lock['eligibility'][identity(row)]])] += 1
        return counts,changes
    prior,c = inventory(old,'after','C')
    current,cpp = inventory(new,'before','Cpp')
    if prior != current:
        raise ValueError(f'pre-slice contribution drift: {sum((prior-current).values())} missing, '
                         f'{sum((current-prior).values())} extra')
    if not c['c-value'] or not cpp['cpp-value'] or not cpp['declaration']:
        raise ValueError('incomplete S1a/S2 change populations')
    return dict(accepted=True, previous=old['sha256'], current=new['sha256'],
                carried=sum(current.values()), s1a_changes=c, s2_changes=cpp,
                previous_groups=old['groups'], current_groups=new['groups'])


if __name__ == '__main__':
    import argparse
    p = argparse.ArgumentParser(description=__doc__)
    for name in ('previous','previous_pin','current','current_pin','out'):
        p.add_argument(name,type=Path)
    args = p.parse_args()
    with ExitStack() as stack:
        locks=[]
        for path,pin in ((args.previous,args.previous_pin),(args.current,args.current_pin)):
            lock=stack.enter_context(spooled_lock(stack.enter_context(path.open())))
            check_digest(lock,pin.read_text().strip())
            locks.append(lock)
        write_new(args.out,continuity(*locks))
