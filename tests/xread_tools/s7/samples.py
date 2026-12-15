"""Reconcile the actual pre-removal draw, including S6w's two carried W31 records."""
import argparse
from collections import Counter, defaultdict
from contextlib import nullcontext
from pathlib import Path
import sys

if not __package__:
    sys.path.insert(0,str(Path(__file__).resolve().parents[1]))
from certify_families import identity, sampling
from compare_layers import encoded, read, require
from corpus_manifest import digest, write_new
from oracle_cache import identity as oracle_identity
from s3a.oracle_refused_gains import Allowance, DEFAULT, pinned_oracle
from s3a_samples import Inventory, REFERENCE as CENSUS_REFERENCE
from s4b_samples import normalize
from s6_samples import PIN, REFERENCE, update_member
from s6w.carried import check_sample, is_builtin, member
from s7.population import CASE, OWNERS, SPAN
from sample_lock_guard import check_digest, spooled_lock


def transition(lock,campaign,disclosure):
    ref=read(REFERENCE)
    require(ref['lock']==PIN and lock['seed']==818 and lock['algorithm']=='sha256-counter-rank-v1'
            and lock['oracle_identity']==oracle_identity() and
            all(lock[k]==v for k,v in sampling(lock).items()),'wrong S7 draw')
    group,=lock['groups']
    require(group['stratum']==['builtin-conditional','Cpp',CASE,False] and
            group['total']==group['N']==group['n']==2, 'S135 fixture truth required')
    census=read(CENSUS_REFERENCE)['census']
    inv, members = Inventory(), []
    carried, lost = [], []
    updates, declarations, java = defaultdict(Counter), defaultdict(Counter), defaultdict(Counter)
    allowance=Allowance(DEFAULT,pinned_oracle())
    for row in lock['rows']:
        key,before,after=row['key'],row['before'],row['after']
        lane,lang=key['lane'],key['language']
        receipt=lock['eligibility'][identity(row)]
        status='eligible' if receipt['labellable'] else receipt['reason']
        require(before is not None, 'S7 gain')
        if before!=after:
            require(after is None and before==dict(SPAN,duplicate=0) and lane==CASE and lang=='Cpp'
                    and row['family']=='builtin-conditional' and row['product']=='Resolved'
                    and receipt['labellable'] and identity(row) in group['sample'], 'S7 removal drift')
            lost.append(tuple(key['owner']))
            if disclosure:
                disclosure.write(encoded(dict(key=key,before=before,eligibility=receipt,
                                 contribution=row['candidate_trace']['baseline_id'],lock=lock['sha256']))+'\n')
        if is_builtin(row):
            carried.append(dict(member(row),eligibility=receipt))
        elif row['emitter']==lang.lower()+'.update-operand':
            members.append(update_member(key,before,row['candidate_trace'],receipt,campaign))
            updates[lane][status]+=1
        elif lang=='Java' and row['emitter']=='java.declared-name':
            declarations[lane][status]+=1
            if not receipt['labellable']:
                old=dict(row,before=None,family='declaration',product='Resolved')
                require(allowance.match(old,receipt,identity(old)),'unrecognized carried Java gain')
        elif lang=='Java' and lane in ref['java_survivors']:
            java[lane]['eligible' if receipt['labellable'] else 'refused']+=1
        else:
            inv.add(key,normalize(key,before,census,campaign),receipt)
    require(inv.summary()==ref['groups'] and java==ref['java_survivors'] and
            declarations==ref['declarations'] and allowance.seen==allowance.expected(),
            'pre-S5 inventory or decision-22 membership changed')
    require(updates==ref['updates'] and digest(sorted(members))==ref['update_members'],
            'S5 update population, geometry or eligibility changed')
    require(Counter(lost)==Counter(OWNERS),'S135 owner drift')
    return dict(accepted=True,current=lock['sha256'],groups=ref['groups'],**check_sample(carried,campaign),
                updates_carried=updates,update_members=ref['update_members'],
                declarations_carried=declarations,java_survivors=java,removals={CASE:lost})


if __name__=='__main__':
    p=argparse.ArgumentParser()
    p.add_argument('directory',type=Path)
    p.add_argument('out',type=Path)
    p.add_argument('--disclosure',type=Path)
    args=p.parse_args()
    with (args.directory/'sample-lock.json').open() as stream, spooled_lock(stream) as lock:
        check_digest(lock,(args.directory/'lock.sha256').read_text().strip())
        with (args.disclosure.open('x') if args.disclosure else nullcontext()) as disclosure:
            write_new(args.out,transition(lock,args.directory,disclosure))
