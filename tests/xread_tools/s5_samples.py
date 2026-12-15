"""Compare the S5 draw with the admitted S4b population and enumerate new gains."""
import argparse
from collections import Counter, defaultdict
from contextlib import nullcontext
import hashlib
from pathlib import Path

from certify_families import identity, sampling
from compare_layers import encoded, read, require
from corpus_manifest import write_new
from oracle_cache import identity as oracle_identity
from s3a_samples import Inventory, REFERENCE as CENSUS_REFERENCE
from s3a.oracle_refused_gains import Allowance, DEFAULT, pinned_oracle
from s4b_samples import historical_members, normalize
from sample_lock_guard import check_digest, spooled_lock

PIN = '85d9e0dd556818a34388fc21975f1f02bfa7a2829a894879a9a37beed64321a1'
REFERENCE = Path(__file__).parent / 's5/s4b-transition.json'


def transition(lock, campaign, disclosure):
    ref = read(REFERENCE)
    require(ref['lock'] == PIN and lock['seed'] == 818 and lock['algorithm'] == 'sha256-counter-rank-v1'
            and lock['oracle_identity'] == oracle_identity()
            and all(lock[k] == v for k,v in sampling(lock).items()), 'wrong S5 sample lineage')
    census = read(CENSUS_REFERENCE)['census']
    inventory = Inventory()
    gains, carried, java = defaultdict(Counter), defaultdict(Counter), defaultdict(Counter)
    allowance = Allowance(DEFAULT, pinned_oracle())
    for row in lock['rows']:
        key, before, after = row['key'], row['before'], row['after']
        lane, lang = key['lane'], key['language']
        receipt = lock['eligibility'][identity(row)]
        status = 'eligible' if receipt['labellable'] else receipt['reason']
        if before is None:
            require(lang in ('C','Cpp','Java') and after and after['duplicate'] == 0
                    and row['family'] == 'plain-update' and row['product'] == 'Resolved'
                    and row['emitter'] == lang.lower()+'.update-operand', 'unexpected S5 gain')
            gains[lane][status] += 1
            if disclosure:
                disclosure.write(encoded(dict(key=key, after=after, eligibility=receipt,
                                              contribution=row['candidate_trace']['baseline_id'],
                                              lock=lock['sha256']))+'\n')
            continue
        require(before == after, 'S5 removed or replaced a contribution')
        if lang == 'Java' and row['emitter'] == 'java.declared-name':
            require(before['duplicate'] == 0, 'duplicate carried Java declaration')
            carried[lane][status] += 1
            if not receipt['labellable']:
                old = dict(row, before=None, family='declaration', product='Resolved')
                require(allowance.match(old, receipt, identity(old)), 'unrecognized prior Java gain')
        elif lang == 'Java' and lane in ref['java_survivors']:
            java[lane]['eligible' if receipt['labellable'] else 'refused'] += 1
        else:
            inventory.add(key, normalize(key, before, census, campaign), receipt)
    require(carried == ref['gains'] and java == ref['java_survivors'] and allowance.seen == allowance.expected(),
            'carried Java population or decision-22 membership changed')
    groups = inventory.summary()
    changed = set()
    for lane, removals in ref['removals'].items():
        restored, counts = historical_members(lane, campaign, census, ('fixed-evaluation',))
        require(counts == removals, 'S4b removal inventory mismatch: '+lane)
        remaining, original = Counter(), Counter()
        for group, lost in restored.items():
            changed.add(group)
            prior = ref['groups'][group]
            members = inventory.members[group] + lost
            require(hashlib.sha256(b''.join(sorted(members))).hexdigest() == prior['members'],
                    'historical S4b member drift: '+group)
            remaining.update(inventory.counts[group])
            original.update(prior['counts'])
        require(remaining + Counter(ref['retired'][lane]) == original, 'historical eligibility drift: '+lane)
    require({k:v for k,v in groups.items() if k not in changed} ==
            {k:v for k,v in ref['groups'].items() if k not in changed}, 'unchanged group drift')
    require(gains, 'empty S5 gain population')
    return dict(accepted=True, previous=PIN, current=lock['sha256'], groups=groups,
                gains=gains, gains_carried=carried, java_survivors=java, removals={})


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('mode', choices=['check'])
    parser.add_argument('directory', type=Path)
    parser.add_argument('out', type=Path)
    parser.add_argument('--disclosure', type=Path)
    args = parser.parse_args()
    with (args.directory/'sample-lock.json').open() as stream, spooled_lock(stream) as lock:
        check_digest(lock, (args.directory/'lock.sha256').read_text().strip())
        with (args.disclosure.open('x') if args.disclosure else nullcontext()) as disclosure:
            write_new(args.out, transition(lock, args.directory, disclosure))
