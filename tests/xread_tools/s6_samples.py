"""Bind the S6 draw to the admitted S5 members and its per-owner gain receipts."""
import argparse
from collections import Counter, defaultdict
from contextlib import nullcontext
import json
from pathlib import Path

from certify_families import identity, sampling
from compare_layers import encoded, read, require
from corpus_manifest import digest, sha, write_new
from oracle_cache import identity as oracle_identity
from s3a.oracle_refused_gains import Allowance, DEFAULT, pinned_oracle
from s3a_samples import Inventory, REFERENCE as CENSUS_REFERENCE, fixture_config
from s4b_samples import normalize
from sample_lock_guard import check_digest, spooled_lock

PIN = '4adbdbf7d8e324146c8fc2935cd3432e8fae03d8d2050bda21019df88c59f425'
REFERENCE = Path(__file__).parent / 's6/s5-transition.json'


def update_member(key, span, trace, receipt, campaign):
    # The S5 disclosure stores the contribution ID. The remaining fields are
    # constant on that pinned producer (32984cc96, updates::collect and
    # Request::binding_write), so check them before comparing the historical ID.
    require(trace.get('rule') == 'plain-update' and type(trace.get('version')) is int
            and trace['version'] == 1 and trace.get('disposition') == 'binding-write'
            and trace.get('macro_calls') == [], 'carried update trace drift')
    return member_digest(key, span, trace['baseline_id'], receipt, campaign)


def member_digest(key, span, capture, receipt, campaign):
    """A member's identity, free of the campaign directory: a fixture lane's configuration digest
    and the strict oracle's inspection receipt (its configuration and source path) name the
    campaign's own copy of the fixture, so both are replaced by campaign-independent spellings."""
    key, receipt = dict(key), dict(receipt)
    if '/' in key['lane']:
        config = fixture_config(key['lane'], campaign, key['language'])
        require(key['config'] == config, 'wrong fixture include root')
        key['config'] = 'single fixture include directory'
        if 'inspection' in receipt:
            inspection = dict(receipt['inspection'])
            prefix = str(campaign/'captures/l2/sources') + '/'
            require(inspection['configuration'] == config and inspection['source_path'].startswith(prefix),
                    'fixture inspection outside the campaign')
            inspection['configuration'] = key['config']
            inspection['source_path'] = inspection['source_path'][len(prefix):]
            receipt['inspection'] = inspection
    return digest([key, span, capture, receipt])


def reference(history):
    transition = read(history/'transition.json')
    require(transition == read(history/'sample-equality.json') and transition['accepted']
            and transition['current'] == PIN == (history/'lock.sha256').read_text().strip(),
            'wrong S5 reference')
    counts, members = defaultdict(Counter), []
    for line in (history/'changed-gains.jsonl').read_text().splitlines():
        row = json.loads(line)
        require(row['lock'] == PIN, 'S5 gain from another draw')
        key, receipt = row['key'], row['eligibility']
        counts[key['lane']]['eligible' if receipt['labellable'] else receipt['reason']] += 1
        members.append(member_digest(key, row['after'], row['contribution'], receipt,
                                     Path('/private/tmp/xread-s5/attempt-08')))
    require(counts == transition['gains'] and len(members) == len(set(members)),
            'incomplete S5 gain disclosure')
    return dict(lock=PIN, sources={f:sha((history/f).read_bytes()) for f in
                ('transition.json','sample-equality.json','lock.sha256','changed-gains.jsonl')},
                groups=transition['groups'], updates=counts, update_members=digest(sorted(members)),
                declarations=transition['gains_carried'], java_survivors=transition['java_survivors'])


def transition(lock, campaign, disclosure, *, s6w=False):
    ref = read(REFERENCE)
    require(ref['lock'] == PIN and lock['seed'] == 818 and lock['algorithm'] == 'sha256-counter-rank-v1'
            and lock['oracle_identity'] == oracle_identity() and
            all(lock[k] == v for k,v in sampling(lock).items()), 'wrong S6 draw or lineage')
    census = read(CENSUS_REFERENCE)['census']
    inv, members = Inventory(), []
    updates, declarations, java = defaultdict(Counter), defaultdict(Counter), defaultdict(Counter)
    gains = []
    if s6w:
        from s6w.carried import check_sample, is_builtin, member
        carried = []
    allowance = Allowance(DEFAULT, pinned_oracle())
    for row in lock['rows']:
        key, before, after = row['key'], row['before'], row['after']
        lane, lang = key['lane'], key['language']
        receipt = lock['eligibility'][identity(row)]
        status = 'eligible' if receipt['labellable'] else receipt['reason']
        if s6w:
            require(before is not None and before == after, 'S6w requires zero changes')
            if is_builtin(row):
                carried.append(dict(member(row), eligibility=receipt))
                continue
        if before is None:
            require(lane == 'cpp/w31_reference_to_array' and lang == 'Cpp' and
                    after == dict(start=43,end=44,line=3,path='r',duplicate=0)
                    and row['family'] == 'builtin-recovery' and row['emitter'] == 'cpp.builtin-declarator'
                    and row['product'] == 'Resolved' and receipt['labellable'], 'unexpected S6 gain')
            gains.append(key['owner'])
            if disclosure:
                disclosure.write(encoded(dict(key=key, after=after, eligibility=receipt,
                            contribution=row['candidate_trace']['baseline_id'], lock=lock['sha256']))+'\n')
            continue
        require(before == after, 'S6 removed or replaced a contribution')
        if row['emitter'] == lang.lower()+'.update-operand':
            members.append(update_member(key, before, row['candidate_trace'], receipt, campaign))
            updates[lane][status] += 1
        elif lang == 'Java' and row['emitter'] == 'java.declared-name':
            declarations[lane][status] += 1
            if not receipt['labellable']:
                old = dict(row, before=None, family='declaration', product='Resolved')
                require(allowance.match(old, receipt, identity(old)), 'unrecognized carried Java gain')
        elif lang == 'Java' and lane in ref['java_survivors']:
            java[lane]['eligible' if receipt['labellable'] else 'refused'] += 1
        else:
            inv.add(key, normalize(key, before, census, campaign), receipt)
    require(inv.summary() == ref['groups'] and java == ref['java_survivors']
            and declarations == ref['declarations'] and allowance.seen == allowance.expected(),
            'pre-S5 inventory or decision-22 membership changed')
    require(updates == ref['updates'] and digest(sorted(members)) == ref['update_members'],
            'S5 update population, geometry or eligibility changed')
    if s6w:
        lineage = check_sample(carried, campaign)
    else:
        frame = read(REFERENCE.with_name('witness-owners.json'))['cpp/w31_reference_to_array']
        require(sorted(f'{a}..{b}' for _,a,b,_ in gains) == sorted(frame['owners']), 'assigned owner drift')
        lineage = dict(previous=PIN, gains={'cpp/w31_reference_to_array':sorted(gains)})
    return dict(accepted=True, current=lock['sha256'], groups=ref['groups'], **lineage,
                updates_carried=updates,
                update_members=ref['update_members'], declarations_carried=declarations, java_survivors=java)


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('mode', choices=['reference','check'])
    p.add_argument('directory', type=Path)
    p.add_argument('out', type=Path)
    p.add_argument('--disclosure', type=Path)
    p.add_argument('--s6w', action='store_true', help='require the retained S6 population')
    args = p.parse_args()
    if args.mode == 'reference':
        # One row per stratum, in the same reviewable layout as the S5 reference.
        fields = []
        for name,value in sorted(reference(args.directory).items()):
            body = json.dumps(value)
            if isinstance(value,dict):
                entries = [json.dumps(k)+': '+json.dumps(v,sort_keys=True) for k,v in sorted(value.items())]
                body = '{\n    '+',\n    '.join(entries)+'\n  }'
            fields.append('  '+json.dumps(name)+': '+body)
        with args.out.open('x') as out:
            out.write('{\n'+',\n'.join(fields)+'\n}\n')
    else:
        with (args.directory/'sample-lock.json').open() as stream, spooled_lock(stream) as lock:
            check_digest(lock, (args.directory/'lock.sha256').read_text().strip())
            with (args.disclosure.open('x') if args.disclosure else nullcontext()) as disclosure:
                write_new(args.out, transition(lock,args.directory,disclosure,s6w=args.s6w))
