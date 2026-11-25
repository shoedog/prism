"""Compare carried occurrences, including duplicate ordinals, across the merged S2/S1m base."""
import argparse
from collections import Counter, defaultdict
from functools import lru_cache
import hashlib
import json
from pathlib import Path

from certify_families import identity, sampling
from compare_layers import read, require
from corpus_manifest import configuration, digest, write_new
from oracle_cache import JAVA_HELPER
from sample_lock_guard import check_digest, spooled_lock
import s3a.oracle_refused_gains as decision
from stream_json import events
from stream_layers import file_hash

S2 = 'edecc109d71081e3b3ce646d375ba08adb06061e06acd2bbecb2ebd314661fd5'
S1M = 'ee27a4470e11d7fdd95e2ee90edc072ab164cc079bd8f564cd5fd4c2dbf03713'
REFERENCE = Path(__file__).parent / 's3a' / 's2-transition.json'


@lru_cache(None)
def fixture_config(lane, campaign, language):
    return digest(configuration(lane, campaign/'captures/l2/sources'/lane, language))


def carried_key(key, span, campaign, census, schema):
    key = dict(key)
    lane = key['lane']
    require(key['census_digest'] == census[lane][schema], 'unexpected census identity: '+lane)
    key['census_digest'] = census[lane]['merged']
    if '/' in lane:
        require(key['config'] == fixture_config(lane, campaign, key['language']), 'fixture config drift: '+lane)
        key['config'] = 'single fixture include directory'
    return bytes.fromhex(digest([key, span]))


class Inventory:
    def __init__(self):
        self.members = defaultdict(list)
        self.eligibility = defaultdict(list)
        self.counts = defaultdict(Counter)
        self.java_eligible = defaultdict(set)

    def add(self, key, ident, receipt):
        group = key['lane'] + ':' + key['language']
        self.members[group].append(ident)
        self.counts[group]['eligible' if receipt['labellable'] else 'refused'] += 1
        if key['language'] == 'Java' and receipt['labellable']:
            self.java_eligible[group].add(ident.hex())
        if key['language'] != 'Java':
            self.eligibility[group].append(ident + bytes.fromhex(digest(receipt)))

    def summary(self):
        def fingerprint(population):
            return hashlib.sha256(b''.join(sorted(population))).hexdigest()
        return {g: dict(counts=self.counts[g], members=fingerprint(m),
                        eligibility=fingerprint(self.eligibility[g])) for g,m in self.members.items()}


def certified(campaign, lane, pin):
    folder = campaign/'evidence'/lane
    path = folder/'certificates.json'
    replay = read(folder/'replay.json')
    require(replay['accepted'] and replay['certificates_sha256'] == file_hash(path), 'invalid historical replay')
    accepted = False
    for field, kind, value in events(path):
        if field == 'ledger' and kind == 'item':
            require(value['sample_id'] == pin and value['key']['lane'] == lane, 'wrong historical draw')
            yield value
        if field == 'accepted':
            accepted = value
    require(accepted, 'unaccepted historical certificate')


def census_key(campaign, lane):
    folder = campaign/'captures'/('l2/observations' if '/' in lane else lane)/lane/'candidate'
    observation = read(folder/'census.json')
    return [observation['scope_digest'], observation['digest']]


def historical(s2, s1m):
    # S2 branched before S1m. Apply only certified c-pure-macro removals when
    # projecting its output onto the merged base. Preserve every other member.
    lanes = read(s2/'population/population.json')['lanes']
    require(len(lanes) == 147, 'incomplete history')
    census = {l: dict(s2=census_key(s2,l), merged=census_key(s1m,l)) for l in lanes}
    retired = set()
    for lane in ('redis','cpython','c/t07_forms','c/s04_forms'):
        for r in certified(s1m, lane, S1M):
            if r['before'] == r['after']:
                continue
            require(r['family'] == 'c-pure-macro' and r['after'] is None, 'unexpected S1m change')
            retired.add(carried_key(r['key'], r['before'], s1m, census, 'merged'))
    require(len(retired) == 4738, 'S1m retirement population')
    inv = Inventory()
    total = 0
    with (s2/'sample-lock.json').open() as stream, spooled_lock(stream) as lock:
        check_digest(lock, S2)
        for lane in lanes:
            for r in certified(s2, lane, S2):
                total += 1
                receipt = lock['eligibility'][identity(r)]
                require(receipt == r['labellability'], 'historical certificate eligibility drift')
                if r['after'] is None:
                    continue
                ident = carried_key(r['key'], r['after'], s2, census, 's2')
                if ident in retired:
                    retired.remove(ident)
                else:
                    inv.add(r['key'], ident, receipt)
    require(total == 990321 and not retired, 'historical lock population mismatch')
    return dict(s2=S2, s1m=S1M, s1m_retired=4738, s2_rows=total, census=census, groups=inv.summary(),
                java_eligible={k:sorted(v) for k,v in inv.java_eligible.items()})


def transition(lock, campaign, reference):
    require(reference['s2'] == S2 and reference['s1m'] == S1M, 'wrong reference lineage')
    require(lock['seed'] == 818 and lock['algorithm'] == 'sha256-counter-rank-v1' and
            all(lock[k] == v for k,v in sampling(lock).items()), 'altered campaign sampling')
    inv = Inventory()
    gains = Counter()
    errors = []
    allowance = decision.Allowance(decision.DEFAULT, lock.get('oracle_identity'))
    gain_eligibility = defaultdict(Counter)
    for r in lock['rows']:
        key = r['key']
        receipt = lock['eligibility'][identity(r)]
        if r['before'] != r['after']:
            require(r['before'] is None and r['after']['duplicate'] == 0 and
                    key['language'] == 'Java' and r['family'] == 'declaration', 'foreign or duplicate change')
            gains[key['lane']] += 1
            status = 'eligible' if receipt['labellable'] else receipt['reason']
            gain_eligibility[key['lane']][status] += 1
            if not receipt['labellable'] or receipt['oracle_binary'] != JAVA_HELPER:
                if allowance.match(r, receipt, identity(r)):
                    continue
                errors.append(dict(family=r['family'], reason='uncertifiable gain', key=key,
                                   span=r['after'], eligibility=receipt, id=identity(r)))
        else:
            ident = carried_key(key, r['before'], campaign, reference['census'], 'merged')
            inv.add(key, ident, receipt)
            if key['language']=='Java' and receipt['labellable'] and receipt['oracle_binary'] != JAVA_HELPER:
                errors.append('foreign Java oracle: '+identity(r))
    stale = allowance.entries.keys() - allowance.seen
    if stale:
        errors.append(dict(reason='stale disclosure allowance', ids=sorted(stale)))
    current = inv.summary()
    old = reference['groups']
    groups = {}
    for group in sorted(old.keys() | current.keys()):
        a,b = old.get(group,{}),current.get(group,{})
        language = group.rsplit(':',1)[1]
        family = {'Java':'java-value','Cpp':'cpp-value'}.get(language,'c-value')
        groups[group] = dict(family=family, previous=a, current=b)
        if language == 'Java':
            prior = set(reference['java_eligible'].get(group, ()))
            now = inv.java_eligible[group]
            groups[group].update(became_eligible=len(now-prior), became_refused=len(prior-now))
        if not a or not b or a['members'] != b['members'] or a['eligibility'] != b['eligibility']:
            errors.append('carried population or non-Java eligibility drift: '+group)
    if not gains or not current.get('guava:Java',{}).get('counts',{}).get('eligible'):
        errors.append('empty Java evidence')
    return dict(previous=S2, current=lock['sha256'], accepted=not errors, groups=groups,
                disclosed=allowance.summary(files=True), gains=dict(declaration=gains), gain_eligibility=dict(declaration=gain_eligibility), errors=errors)


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('mode',choices=['reference','check'])
    p.add_argument('out',type=Path)
    p.add_argument('--campaign',type=Path,required=True)
    p.add_argument('--s1m',type=Path)
    a = p.parse_args()
    if a.mode == 'reference':
        ref = historical(a.campaign,a.s1m)
        with a.out.open('x') as out:
            out.write('{\n')
            for k in ('s2','s1m','s1m_retired','s2_rows'):
                out.write(f'  "{k}": '+json.dumps(ref[k])+',\n')
            sections = ('census','groups','java_eligible')
            for k in sections:
                out.write(f'  "{k}": {{\n'+',\n'.join('    '+json.dumps(lane)+': '+
                    json.dumps(v,sort_keys=True) for lane,v in sorted(ref[k].items()))+
                    ('\n  },\n' if k != sections[-1] else '\n  }\n'))
            out.write('}\n')
    else:
        with (a.campaign/'sample-lock.json').open() as stream, spooled_lock(stream) as lock:
            check_digest(lock,(a.campaign/'lock.sha256').read_text().strip())
            result = transition(lock,a.campaign,read(REFERENCE))
        write_new(a.out,result)
        require(result['accepted'], 'transition refused; see family counts and errors in '+str(a.out))
