"""S0e locked occurrence certificates. Inputs are explicit before/after contribution observations."""
import argparse
from collections import Counter, defaultdict
from contextlib import contextmanager
from functools import partial
import hashlib
import json
import math
import os
from pathlib import Path
from tempfile import NamedTemporaryFile
from corpus_manifest import digest, sha, verify_lane, write_new, KEY
from coverage_accounting import verify_coverage
from fixture_root import fixture_root
import frame_labeller
import oracle_pool
import oracle_cache
from reader_custody import ALL_CHANGES_CONTRACTS, S4A_CONTRACT
from sample_lock_guard import check_digest, spooled_lock, streamed_digest
from stream_json import array_items
from occurrence_store import Occurrences, spool_rows, wire_lock

RULES=json.loads(Path(__file__).with_name('rule_families.json').read_text())
FIXTURE_DISPOSITION = 'rule-certified, fixture'
S4A_ATTEMPT_02_LOCK = '12e0f05eb0b7f09a6233ae90c89512bf02bf40f027ee84f0f6b3107c6ebb9b89'
PRE_DECISION_29_CERTIFIER = 'bcaf96bad3cab54ae80820390ccbfa7d8cdfa70cdd21e05dfc1484a2ab59118b'
S5_ATTEMPT_03_LOCK = '77963f7f9818eca31696a0808a65516cca0e8b40e33cdf6f2e4c5d210462c166'


def identity(row):
    return digest({k:row[k] for k in ('key','before','after')})


def authority(*, attempt_02=False, s5_attempt_03=False):
    from truth_cindex import library_identity
    paths=[fixture_root()/n for n in ('positions.jsonl','span_rows.jsonl','policy.json')]
    paths+=list(Path(__file__).parent.glob('truth*'))+[Path(__file__),Path(__file__).with_name('policy_context.py'),Path(frame_labeller.__file__),Path(__file__).with_name('fixture_oracle.py')]
    paths += [Path(__file__).with_name(name) for name in ('sample_lock_guard.py', 'stream_json.py', 'oracle_pool.py',
              'occurrence_store.py', 'oracle_cache.py', 'java_inspection.py', 'reader_custody.py')]
    bindings={str(p):sha(p.read_bytes()) for p in paths if p.is_file()}
    if attempt_02:
        # Reconstruct the certifier and reader components of the historical authority.
        bindings[str(Path(__file__))] = PRE_DECISION_29_CERTIFIER
        bindings[str(Path(__file__).with_name('reader_custody.py'))] = '02c3d902627508d3e261cf06decb9f3ba16135f4ee85f74828748f8f77d46787'
    disclosure = Path(__file__).parent/'s3a/oracle_refused_gains.py'
    bindings[str(disclosure)] = ('fdf9aa15b0ffd1c9bfcf422f7be32e6d8c7bb61420facecefce923509a6c22c2'
                                 if attempt_02 else sha(disclosure.read_bytes()))
    if s5_attempt_03:
        # Only these three authority components changed for decision 33.
        bindings[str(Path(__file__))] = 'c2cc45ccacba1bd67dbd574e2a944ec413ea3fade4e596a69b20e0489c56d0b6'
        bindings[str(disclosure)] = '016dd3836a83a0d33fa73f4f596a01fb4d462733e3d61f9c3c0177aef9ee3c17'
        bindings[str(Path(__file__).with_name('reader_custody.py'))] = '332b7458d691dcc915ef3e84c6dbadf8867f370215415d225832b4df5466fd23'
    elif not attempt_02:
        for name in ('s5_frame_allowance.py','s5_c_frame_allowance.v1.json','s0b_locks.py'):
            path = Path(__file__).with_name(name)
            bindings[str(path)] = sha(path.read_bytes())
    bindings['libclang-runtime']=library_identity()
    bindings['oracle-identity']=oracle_cache.identity(bindings['libclang-runtime'])
    return digest(bindings)


def bind_base(rows,base,expected_files=None):
    expected=Counter(); owners=set(); seen=set()
    body=hashlib.sha256(b'['); files=contributions=0
    for file in base:
        if expected_files is not None:
            path = (file['lane'], file['path'])
            if path in seen:
                raise ValueError('incomplete selected file inventory')
            seen.add(path)
        if files:
            body.update(b',')
        body.update(json.dumps(file,sort_keys=True,separators=(',',':')).encode())
        files+=1
        for owner in file['owners'] or []:
            duplicates=Counter()
            key={k:(owner['owner'] if k=='owner' else file[k]) for k in KEY}
            if digest(key) in owners: raise ValueError('duplicate baseline owner')
            owners.add(digest(key))
            for span in owner['spans']:
                s={k:span[k] for k in ('start','end','line','path')}; signature=digest(s)
                s['duplicate']=duplicates[signature]; duplicates[signature]+=1
                expected[digest([key,s])]+=1
                contributions+=1
    if expected_files is not None and seen!=expected_files:
        raise ValueError('incomplete selected file inventory')
    for r in rows:
        if digest(r['key']) not in owners: raise ValueError('unknown baseline owner')
        if r['before']:
            ident=digest([r['key'],r['before']])
            if not expected[ident]: raise ValueError('baseline contributions do not reconcile')
            expected[ident]-=1
            if not expected[ident]: del expected[ident]
    if expected: raise ValueError('baseline contributions do not reconcile')
    body.update(b']')
    return dict(sha256=body.hexdigest(),files=files,owners=len(owners),contributions=contributions)


def group(row):
    k=row['key']
    return [row['family'],k['language'],k['lane'],row['census_incomplete']]


def l1_evidence(fixture_families=()):
    from verdict import derive, expected_after, load_policy
    rows={r['id']:r for name in ('positions.jsonl','span_rows.jsonl') for r in map(json.loads,(fixture_root()/name).read_text().splitlines())}
    policy = load_policy()
    for family, rule in RULES.items():
        if not rule['positive'] or not rule['negative']: raise ValueError('no L1 evidence')
        for id in rule['positive']+rule['negative']:
            if id not in rows or not rows[id].get('basis') and rows[id]['kind']=='token': raise ValueError('invalid L1 witness')
        if any(derive(policy,rows[id]) not in ('GREEN','PIN') for id in rule['negative']): raise ValueError('invalid negative control')
        if family in fixture_families:
            for ident in rule['positive']:
                row = rows[ident]
                if derive(policy, row) != 'RED' or expected_after(policy, row) not in ('absent', 'no-span'):
                    raise ValueError('invalid positive L1 removal control: ' + ident)
    return digest(rows)


def file_inspections(rows, lanes, coverage, classify, inspect_file, *, cached=False):
    frozen = None
    if isinstance(rows, Occurrences):
        by_file = rows.by_file()
    else:
        by_file = defaultdict(list)
        for row in rows:
            by_file[row['key']['lane'], row['key']['path']].append(row)
    for lane in lanes:
        name = lane['lane']
        covered = {r['path']: r for r in coverage[name].get('files', [])}
        for file in lane['files']:
            local = by_file.pop((name, file['path']), None)
            if local is None:
                continue
            if cached:
                receipt = inspect_file(lane, file, coverage[name], classify, covered.get(file['path']))
            elif file.get('frozen_l1_fixture'):
                try:
                    from fixture_oracle import inspect, token_index
                    if frozen is None: frozen = token_index()
                    receipt = inspect(lane, file, classify, index=frozen)
                except (ValueError, OSError, KeyError) as error:
                    receipt = oracle_pool.invalid_receipt(error)
            else:
                try:
                    coverage_row = covered[file['path']]
                except KeyError as error:
                    receipt = oracle_pool.invalid_receipt(error)
                else:
                    receipt = inspect_file(lane, file, coverage[name], classify, coverage_row)
            yield local, receipt
            del receipt
    if by_file:
        raise ValueError('unknown occurrence file')


def oracle(rows, lanes, coverage, classify, *, jobs=1, cache=None):
    inspections = partial(file_inspections, rows, lanes, coverage, classify, cached=cache is not None)
    worker = cache.inspect if cache is not None else oracle_pool.inspect_file
    results = inspections(worker) if jobs == 1 else oracle_pool.ordered_parallel(inspections, jobs, worker)
    for local, receipt in results:
        if cache is not None:
            receipt, event = receipt
            cache.count('labels' if classify else 'geometry', event)
        yield local, receipt


def oracle_for(jobs, cache=None):
    # Keep the serial, four-argument oracle boundary for existing instrumentation.
    if cache is not None:
        return partial(oracle, jobs=jobs, cache=cache)
    return oracle if jobs == 1 else partial(oracle, jobs=jobs)


def eligibility(row, receipt, mapped):
    span = row['before'] or row['after']
    active = (span['start'], span['end']) in mapped
    binding = {}
    if 'inspection' in receipt:
        from bisect import bisect_left
        line = 1 + bisect_left(receipt['line_breaks'], span['start'])
        binding = dict(inspection=receipt['inspection'], token=[span['start'], span['end'], line])
    return dict(**binding, labellable=receipt['status']=='valid' and active,
                oracle_binary=receipt.get('oracle_binary'),
                reason=receipt.get('reason', 'active original-byte mapping' if active else 'inactive/unsupported mapping'))


def validate_rows(rows, lanes, full, escalation_of, recorded=None):
    files = {(l['lane'], f['path']): (l['grammar'], f['sha256'], f['language'], digest(f['config']))
             for l in lanes for f in l['files']}
    # Decision 29. The sole S7 token is already labellable by the frozen
    # fixture oracle. Never let a corpus member borrow its certificate.
    conditional = {(l['lane'], f['path']) for l in lanes for f in l['files']
                   if l['lane'] == f.get('frozen_l1_fixture') == 'cpp/s02_scope'}
    ids = set()
    removals = set()
    for r in rows:
        ident = identity(r)
        if ident in ids: raise ValueError('duplicate occurrence')
        ids.add(ident)
        if recorded is not None:
            entry = recorded.get(ident)
            if (not isinstance(entry,dict) or entry.keys() not in ({'labellable','reason','oracle_binary'}, {'labellable','reason','oracle_binary','inspection','token'})
                    or type(entry['labellable']) is not bool or not isinstance(entry['reason'],str)
                    or entry['oracle_binary'] is not None and not isinstance(entry['oracle_binary'],str)):
                raise ValueError('missing/invalid recorded eligibility')
        k=r['key']; rule=RULES[r['family']]
        if any(name not in k for name in KEY): raise ValueError('incomplete comparison key')
        file = files.get((k['lane'], k['path']))
        if file is None: raise ValueError('unknown occurrence file')
        if k['grammar']!=file[0]: raise ValueError('stale grammar')
        if (k['sha256'],k['language'],k['config'])!=file[1:]: raise ValueError('frame identity mismatch')
        if r['premise']!=rule['premise'] or r['version']!=rule['version']: raise ValueError('wrong rule certificate')
        if r['product'] in ('Unresolved','PIN') and r['before']!=r['after']: raise ValueError('frozen contribution changed')
        if r['before'] and r['after'] and r['before']!=r['after']: raise ValueError('split replacement into removal and gain')
        if r['before']!=r['after'] and rule['kind']!=('removal' if r['before'] else 'gain'): raise ValueError('wrong family kind')
        span=r['before'] or r['after']; owner=k['owner']
        # Unchanged JS/TS inferred-name bindings can precede their callable.
        if r['before']!=r['after'] and (not owner[1]<=span['start']<span['end']<=owner[2] or span['duplicate']<0): raise ValueError('wrong owner geometry')
        if r['family'] == 'builtin-conditional' and (
                (k['lane'],k['path']) not in conditional or k['language'] != 'Cpp'
                or r['before'] != dict(start=206,end=207,line=10,path='o',duplicate=0)
                or r['after'] is not None):
            raise ValueError('builtin-conditional requires the assigned S7 fixture removal')
        if r['before'] and not r['after']: removals.add(r['family'])
    if recorded is not None and len(ids) != len(recorded): raise ValueError('extra recorded eligibility')
    if full:
        if not isinstance(escalation_of,str) or len(escalation_of)!=64 or any(c not in '0123456789abcdef' for c in escalation_of): raise ValueError('full certification requires prior lock sha256 as escalation_of')
        if set(full) - removals: raise ValueError('full family must name a present removal family')
    elif escalation_of is not None: raise ValueError('escalation_of requires full family')


def population_bytes(population):
    # The CLI supplies the bytes it actually read. Dictionary callers use
    # write_new's serialization, preserving the in-process API.
    if isinstance(population, bytes):
        return population
    return (json.dumps(population, sort_keys=True, indent=2) + '\n').encode()


def prepare(rows, lanes, coverage, seed, full=(), escalation_of=None, *, baseline_binding=None, jobs=1,
            cache=None, oracle_identity=None, population=None):
    validate_rows(rows, lanes, full, escalation_of)
    recorded = {}
    inspect = oracle_for(jobs, cache)
    for local, receipt in inspect(rows, lanes, coverage, False):
        mapped = set(map(tuple, receipt['mapped']))
        by_activity = {}
        for r in local:
            span = r['before'] or r['after']
            active = (span['start'], span['end']) in mapped
            if 'inspection' in receipt:
                recorded[identity(r)] = eligibility(r,receipt,mapped)
                continue
            if active not in by_activity:
                by_activity[active] = eligibility(r, receipt, mapped)
            # In-process callers own mutable eligibility dictionaries.
            recorded[identity(r)] = by_activity[active] if isinstance(rows, Occurrences) else dict(by_activity[active])
        del receipt, mapped
    lock = dict(schema=2, rows=rows, eligibility=recorded, seed=seed, full=sorted(set(full)),
                escalation_of=escalation_of, algorithm='sha256-counter-rank-v1', authority=authority(),
                rules=digest(RULES), frame=digest(lanes), coverage=streamed_digest(coverage))
    if population is not None:
        raw = population_bytes(population)
        lock['population_sha256'] = sha(raw)
        if json.loads(raw).get('product_slice') in ('S4a','S4b'):
            lock['reader_contract'] = S4A_CONTRACT
    if baseline_binding is not None:
        lock['baseline_binding'] = baseline_binding
    if oracle_identity is not None or cache is not None:
        lock['oracle_identity'] = oracle_identity or cache.identity
    return select(lock)


def sampling(lock):
    totals = Counter()
    eligible = defaultdict(list)
    for r in lock['rows']:
        if r['before'] and not r['after']:
            g = json.dumps(group(r))
            totals[g] += 1
            i = identity(r)
            if lock['eligibility'][i]['labellable']: eligible[g].append(i)
    M = sum(bool(ids) and json.loads(g)[1] != 'Java' for g, ids in eligible.items())
    alpha = .05 / max(1, M)
    groups = []
    for g, total in sorted(totals.items()):
        stratum = json.loads(g)
        ids = eligible[g]
        N = len(ids)
        n = N if stratum[1]=='Java' or stratum[0] in lock.get('full',[]) else min(N,math.ceil(math.log(alpha)/math.log(.99)))
        ids.sort(key=lambda i: (digest([lock['seed'],g,i]), i))
        groups.append(dict(stratum=stratum, total=total, N=N, n=n, excluded=total-N, sample=ids[:n],
                           upper_bound=0 if n==N and N else 1-alpha**(1/n) if n else None))
    return dict(M=M, alpha=alpha, max_error=.01, groups=groups)


def select(lock):
    body = {k: v for k, v in lock.items() if k != 'sha256'}
    body.update(sampling(lock))
    body['sha256'] = streamed_digest(wire_lock(body))
    return body


def strict_java_write(span, label):
    return (label.get('label') == 'WRITE' and label.get('role') == 'decl-name'
            and label.get('basis') == 'java-rule:declarator-with-value'
            and label.get('text') == span['path'] and label.get('start') == span['start']
            and label.get('end') == span['end'] and label.get('line') == span['line'])


def observe(r, o, hits, recorded, policy):
    from verdict import decision, policy_key
    span = r['before'] or r['after']
    valid = o['status']=='valid' and bool(hits) and o.get('oracle_binary')==recorded['oracle_binary']
    roles = RULES[r['family']].get('roles', [])

    def removal_ok(label):
        sub = label.get('sub')
        if label['label'] == 'UNEVAL':
            sub = f"{label['uneval']}:{label.get('inner')}"
        key = policy_key(label['label'], label['role'], sub, context=label.get('context'))
        return decision(policy, key) == 'must-not-define'

    def gain_ok(label):
        if r.get('emitter') == 'java.declared-name':
            return o.get('oracle_binary') == oracle_cache.JAVA_HELPER and strict_java_write(span, label)
        return (label['label'] == 'WRITE' and label['role'] in roles
                and label['text'] == span['path']
                and (label['start'], label['end']) == (span['start'], span['end'])
                and (r['family'] != 'builtin-recovery' or label.get('context', {}).get('decl_type') == 'builtin'))

    ok = valid and (all(map(removal_ok, hits)) if r['before'] else any(map(gain_ok, hits)))
    inspection = {}
    if 'inspection' in o or r.get('emitter') == 'java.declared-name':
        from java_inspection import consistent
        inspection = dict(status=o['status'],oracle_binary=o.get('oracle_binary'),inspection=o.get('inspection'))
        if valid:
            bound = dict(inspection, command=o.get('argv'),configuration=o.get('configuration'),reason=o.get('reason',''))
            ok = (ok and len(hits)==1 and consistent(r,recorded,bound,oracle_cache.JAVA_HELPER)
                  and hits[0].get('line')==span['line'] and hits[0]['start']==span['start']
                  and hits[0]['end']==span['end'])
    return dict(**inspection,valid=valid,ok=ok,labels=hits,command=o.get('argv'),configuration=o.get('configuration'),diagnostics=o.get('diagnostics',''),reason=o.get('nonvariable_refusal',o.get('conditional_refusal',o.get('reason',''))),constant_command=o.get('constant_argv'),constant_diagnostics=o.get('constant_diagnostics',''),nonvariable_oracle=o.get('nonvariable_oracle'))


def selected_observations(lock, lanes, coverage, jobs=1, cache=None, fresh_sample=oracle_cache.DEFAULT_FRESH_SAMPLE):
    from bisect import bisect_left, bisect_right
    from verdict import load_policy
    sample = {i for g in lock['groups'] for i in g['sample']}
    selected = [r for r in lock['rows'] if (not r['before'] and r['after']) or
                (r['before'] and not r['after'] and identity(r) in sample)]
    if cache is not None:
        cache.verify_selected(selected, lanes, coverage, lock['sha256'], fresh_sample)
    inspect = oracle_for(jobs, cache)
    for local, receipt in inspect(selected, lanes, coverage, False):
        mapped = set(map(tuple, receipt['mapped']))
        for r in local:
            i = identity(r)
            if eligibility(r, receipt, mapped) != lock['eligibility'][i]:
                raise ValueError(f'sampled eligibility drift (geometry): {i}')
        del receipt, mapped
    observations = {}
    policy = load_policy()
    for local, receipt in inspect(selected, lanes, coverage, True):
        # Range query by start, then restore original label order for the ledger.
        labels = receipt['labels']
        order = sorted(range(len(labels)), key=lambda j: labels[j]['start'])
        starts = [labels[j]['start'] for j in order]
        for r in local:
            i = identity(r)
            span = r['before'] or r['after']
            within = order[bisect_left(starts, span['start']):bisect_right(starts, span['end'])]
            hits = [labels[j] for j in sorted(within) if labels[j]['end'] <= span['end']]
            observations[i] = observe(r, receipt, hits, lock['eligibility'][i], policy)
        del receipt, labels, order, starts
    return observations


def fixture_only_families(groups, lanes, coverage, population):
    if not population or population.get('product_slice') not in ('S4a','S4b'):
        return set()
    # prepare() identifies fixtures from fixtures.lock.json. Join its capture mode
    # to the lock-verified frame and its independent fixture coverage receipt.
    fixtures = set()
    for lane in lanes:
        name = lane['lane']
        binding = population['lanes'].get(name, {})
        if (binding.get('scope') == 'fixture-observe' and binding.get('certification_frame') == lane['sha256']
                and coverage[name].get('compiler') == 'frozen L1 independent labels'):
            fixtures.add(name)
    # sampling() forms strata from every removal, including each zero-N stratum.
    excluded = {g['stratum'][0] for g in groups
                if g['gate'] != 'no-labellable-evidence' or g['stratum'][2] not in fixtures}
    return {g['stratum'][0] for g in groups} - excluded


def inspect_fixture_members(lock, families, lanes, coverage):
    """Authenticate every excluded member directly against current frozen bytes."""
    if not families:
        return {}
    members = [r for r in lock['rows'] if r['family'] in families and r['before'] and not r['after']]
    valid = {}
    # Same independently frozen token-map digest as the S0h wrong-design controls.
    token_map = 'bb5e52424f553b46e367c5c76432387562a511864e8d4b6c7eb89fccb61b0e2d'
    locations = {(l['lane'], f['path']): f for l in lanes for f in l['files']}
    for local, receipt in file_inspections(members, lanes, coverage, False, oracle_pool.inspect_file):
        file = locations[local[0]['key']['lane'], local[0]['key']['path']]
        mapped = set(map(tuple, receipt['mapped']))
        for r in local:
            ident = identity(r)
            if (file.get('frozen_l1_fixture') != r['key']['lane'] or receipt['status'] != 'valid'
                    or receipt.get('oracle_binary') != token_map or eligibility(r,receipt,mapped) != lock['eligibility'][ident]):
                families.discard(r['family'])
            else:
                valid[ident] = dict(status='valid', fixture=file['frozen_l1_fixture'],
                                    source_sha256=file['sha256'], token_map_sha256=receipt['oracle_binary'])
    return valid


def check_fixture_certificate(row, fixture, sample):
    from reader_custody import check_proof
    if (not fixture or not sample or row['sample_id'] != sample or row['product'] != 'Resolved'
            or not row['before'] or row['after'] is not None or row['labellability']['labellable'] is not False
            or row['oracle'] is not None or row['reason'] != FIXTURE_DISPOSITION):
        raise ValueError('invalid fixture removal certificate')
    check_proof(row, sample, S4A_CONTRACT)


def fixture_proof_ids(sample):
    from reader_custody import held_proofs
    proofs = held_proofs(sample, S4A_CONTRACT)
    return {ident for ident, proof in proofs.items()
            if isinstance(proof, dict) and proof.get('disposition') == FIXTURE_DISPOSITION}


def certify(lock, lanes, coverage, lock_sha256=None, *, stream=None, jobs=1, cache=None, fresh_sample=oracle_cache.DEFAULT_FRESH_SAMPLE, disclosed_gains=None, s5_frame_allowance=None, proof_index=None, active_sample=None, population=None, attempt_02=False):
    check_digest(lock, lock_sha256)
    population_pin = sha(population_bytes(population)) if population is not None else None
    if isinstance(population, bytes):
        population = json.loads(population)
    if active_sample is not None and active_sample != lock_sha256:
        raise ValueError('active sample differs from certification lock')
    allowance = None
    if disclosed_gains is not None:
        from s3a.oracle_refused_gains import Allowance
        allowance = Allowance(disclosed_gains, lock.get('oracle_identity'))
    if s5_frame_allowance is not None:
        from s5_frame_allowance import FrameAllowance
        if (allowance or attempt_02 or not population or population.get('product_slice') != 'S5'
                or population_pin != lock.get('population_sha256') or proof_index is None):
            raise ValueError('decision 33 requires a locked S5 population and held proof index')
        allowance = FrameAllowance(s5_frame_allowance)
    fields = {'schema','rows','eligibility','seed','full','escalation_of','algorithm','authority',
              'rules','frame','coverage','M','alpha','max_error','groups','sha256'}
    if lock.keys() - {'baseline_binding','oracle_identity','population_sha256','reader_contract'} != fields:
        raise ValueError('unexpected/missing sample lock fields')
    if 'oracle_identity' in lock or cache is not None:
        if lock.get('oracle_identity') != (cache.identity if cache else oracle_cache.identity()):
            raise ValueError('changed oracle identity')
    if lock['rules']!=digest(RULES) or lock['frame']!=digest(lanes) or lock['coverage']!=streamed_digest(coverage): raise ValueError('stale/altered sample lock')
    policy_version = authority()
    if attempt_02:
        if not (lock_sha256 == S4A_ATTEMPT_02_LOCK and population and population.get('product_slice') == 'S4a'
                and lock['authority'] == authority(attempt_02=True)):
            raise ValueError('wrong S4a attempt-02 diagnostic lock or authority')
    elif s5_frame_allowance is not None and lock_sha256 == S5_ATTEMPT_03_LOCK:
        if lock['authority'] != authority(s5_attempt_03=True):
            raise ValueError('changed S5 attempt-03 truth/policy authority')
    elif lock['authority'] != policy_version:
        raise ValueError('changed truth/policy authority')
    if lock['schema']!=2 or lock['algorithm']!='sha256-counter-rank-v1' or lock['full']!=sorted(set(lock['full'])):
        raise ValueError('invalid lock schema/algorithm/full family')
    validate_rows(lock['rows'], lanes, lock['full'], lock['escalation_of'], lock['eligibility'])
    expected = sampling(lock)
    if digest(expected) != digest({k:lock[k] for k in expected}):
        raise ValueError('stale/altered sample lock: recorded eligibility yields different sampling')
    observations = selected_observations(lock, lanes, coverage, jobs, cache, fresh_sample)
    groups=[]
    for g in lock['groups']:
        errors=sum(observations[i]['valid'] and not observations[i]['ok'] for i in g['sample'])
        successes=sum(observations[i]['ok'] for i in g['sample']); refusals=g['n']-successes-errors
        gate=('full-certification-failed' if g['stratum'][0] in lock['full'] else 'full-certification-required') if errors else 'unmet' if refusals else 'pass' if g['N'] else 'no-labellable-evidence'
        groups.append(dict(g,errors=errors,successes=successes,refusals=refusals,gate=gate,upper_bound=None if errors or refusals else g['upper_bound']))
    passing={g['stratum'][0] for g in groups if g['gate']=='pass'}
    failed={g['stratum'][0] for g in groups if g['gate'] not in ('pass','no-labellable-evidence') or g['stratum'][0] not in passing}
    if 'population_sha256' in lock or population and population.get('product_slice') in ('S4a','S4b') and not attempt_02:
        if not population or lock.get('population_sha256') != population_pin:
            raise ValueError('sibling population differs from locked population')
    s4a = population and population.get('product_slice') in ('S4a','S4b') and not attempt_02
    if not attempt_02 and lock.get('reader_contract') != (S4A_CONTRACT if s4a else None):
        raise ValueError('wrong locked reader contract')
    if s4a and (allowance is not None or proof_index is None):
        raise ValueError('S4a certification requires its own held proof index')
    fixture_families = fixture_only_families(groups, lanes, coverage, population)
    inspections = inspect_fixture_members(lock, fixture_families, lanes, coverage)
    l1 = l1_evidence(fixture_families)
    # Legacy non-Java campaigns requested no active reader contract. Keep their
    # wire format; proof-index campaigns bind even wholly frozen or empty draws.
    from s3a.oracle_refused_gains import java_change
    if active_sample is None and (proof_index is not None or allowance is not None or any(java_change(r) for r in lock['rows'])):
        active_sample = lock['sha256']
    rows = ledger_rows(lock, observations, failed, l1, fixture_families, policy_version, inspections)
    return emit_certificate(groups, rows, stream,
                            oracle_identity=lock.get('oracle_identity'), allowance=allowance,
                            active_sample=active_sample, proof_index=proof_index, control_only=attempt_02, s4a=bool(s4a))


def ledger_rows(lock, observations, failed, l1, fixture_families, policy_version, inspections):
    for r in lock['rows']:
        i=identity(r); disposition='certified'
        if r['product'] in ('PIN','Unresolved'): disposition='PIN' if r['product']=='PIN' else 'unresolved-frozen'
        elif r['before'] and not r['after']:
            if r['family'] in fixture_families and r['product'] == 'Resolved': disposition=FIXTURE_DISPOSITION
            elif r['family'] in failed: disposition='UNVERIFIED'
            elif not lock['eligibility'][i]['labellable']: disposition='rule-certified, unsampled'
            if i in observations and not observations[i]['valid']: disposition='invalid-oracle'
        elif not r['before'] and not observations[i]['ok']: disposition='invalid-oracle' if not observations[i]['valid'] else 'UNVERIFIED'
        extra = {}
        if disposition == FIXTURE_DISPOSITION:
            trace = r.get('candidate_trace', {})
            baseline = trace.get('baseline_id', {})
            expected = r['family'] if r['family'] in ('never-evaluated','fixed-evaluation') else 'evaluation-value'
            if (trace.get('rule') != expected or trace.get('version') != 1
                    or baseline.get('owner') != r['key']['owner'][1:3]
                    or baseline.get('emitter') != r.get('emitter') or baseline.get('capture') != r.get('capture')
                    or not all(type(baseline.get(k)) is int and baseline[k] >= 0 for k in ('discovery','emission'))):
                raise ValueError('incomplete fixture contribution trace')
            extra['fixture_inspection'] = inspections[i]
        yield dict(r,**extra,certificate_id=i,sample_id=lock['sha256'],policy_version=policy_version,lexical_owner=r.get('lexical_owner',r['key']['owner']),current_owner=r['key']['owner'],emitter=r.get('emitter'),capture=r.get('capture'),multiplicity=1,reason=disposition,baseline_contribution_ids=[digest([r['key'],r['before']])] if r['before'] else [],l1=RULES[r['family']],l1_digest=l1,labellability=lock['eligibility'][i],oracle=observations.get(i),disposition=disposition)


def emit_certificate(groups, rows, stream, *, oracle_identity=None, allowance=None, active_sample=None, proof_index=None, control_only=False, s4a=False):
    from s3a.oracle_refused_gains import admitted_row, certified_gain, java_change, validate_sample
    if allowance is not None or active_sample is not None or proof_index is not None:
        validate_sample(active_sample)
    contract = allowance.contract if allowance is not None else (
        S4A_CONTRACT if s4a else 'strict-only' if active_sample is not None else None)
    proofs = {}
    accepted = True
    unsampled = Counter()
    if stream is None:
        ledger = []  # In-process fixture callers use the original dictionary API.
    else:
        stream.write('{"ledger":[')
    for index, row in enumerate(rows):
        if proof_index is not None and (contract in ALL_CHANGES_CONTRACTS and row['before'] != row['after'] or java_change(row)
                                        or row['disposition'] == FIXTURE_DISPOSITION):
            from reader_custody import proof_digest
            proofs[row['certificate_id']] = proof_digest(row, contract)
        if allowance is not None:
            if row['sample_id'] != active_sample or not admitted_row(allowance, row):
                accepted = False
        elif row['before'] is None and row.get('emitter') == 'java.declared-name':
            if not certified_gain(row):
                accepted = False
        elif row['disposition'] in ('UNVERIFIED', 'invalid-oracle'):
            accepted = False
        if row['disposition'] == 'rule-certified, unsampled':
            if row['before'] is None or row['after'] is not None:
                accepted = False
            unsampled[row['family']+'/'+row['key']['lane']] += 1
        if stream is None:
            ledger.append(row)
        else:
            if index: stream.write(',\n')
            stream.write(json.dumps(row, sort_keys=True, separators=(',', ':')))
    result = dict(accepted=accepted, groups=groups, unsampled=dict(unsampled))
    if control_only:
        result['control_only'] = True
    if allowance is not None:
        result['accepted'] = accepted and allowance.complete()
        result['disclosed'] = allowance.summary()
        result['sample_id'] = active_sample
    if proof_index is not None:
        from reader_custody import publish_proofs
        publish_proofs(proof_index,active_sample,contract,proofs)
    if contract:
        result.update(contract=contract,sample_id=active_sample)
        if oracle_identity is None:
            oracle_identity = oracle_cache.identity()
    if oracle_identity is not None:
        result['oracle_identity'] = oracle_identity
    if stream is None:
        result['ledger'] = ledger
    else:
        stream.write('],'+json.dumps(result, sort_keys=True, separators=(',', ':'))[1:]+'\n')
    return result


@contextmanager
def new_certificate(path):
    path.parent.mkdir(parents=True, exist_ok=True)
    if path.exists(): raise FileExistsError(path)
    with NamedTemporaryFile(mode='w', dir=path.parent) as scratch:
        yield scratch
        scratch.flush()
        os.link(scratch.name, path)  # Atomic, exclusive publication of a complete receipt.


def refresh(lock):
    result={}
    for row in lock['rows']:
        lane = row['key']['lane']
        if lane not in result:
            result[lane] = dict(changed=0, labellable=0, excluded=Counter())
        if row['before'] == row['after']: continue
        summary = result[lane]
        entry = lock['eligibility'][identity(row)]
        summary['changed'] += 1
        if entry['labellable']: summary['labellable'] += 1
        else: summary['excluded'][entry['reason']] += 1
    return result


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('command',choices=['lock','certify','refresh','dry-run','custody','check-samples','cache-verify'])
    for name in ('frame','coverage','base','candidate','samples','out','reference-samples','oracle-cache'):
        p.add_argument('--'+name,type=Path)
    p.add_argument('--fresh-sample', type=int, help='key-completeness sample of selected files (default 16)')
    p.add_argument('--sample', help='positive entry count or all for cache-verify')
    p.add_argument('--reference-sha256')
    p.add_argument('--lane'); p.add_argument('--seed',type=int,default=818)
    p.add_argument('--jobs', type=oracle_pool.positive_jobs, help='parallel file inspections for lock/certify (default: 1)')
    p.add_argument('--lock-sha256'); p.add_argument('--full',action='append',default=[]); p.add_argument('--escalation-of')
    p.add_argument('--proof-index', type=Path, help='publish independently held Java and fixture proof digests')
    p.add_argument('--population-sha256', help='held sibling file digest for the historical attempt-02 diagnostic')
    p.add_argument('--s4a-attempt-02', action='store_true', help='diagnose the pinned pre-decision-29 lock')
    p.add_argument('--disclosed-gains', type=Path, help='pinned S3a decision 22 allowance')
    p.add_argument('--s5-frame-allowance', type=Path, help='pinned S5 decision 33 allowance')
    a=p.parse_args()
    if a.s5_frame_allowance and (a.command != 'certify' or a.disclosed_gains or a.s4a_attempt_02):
        p.error('--s5-frame-allowance applies only to S5 certification')
    if a.s4a_attempt_02 and a.command != 'certify':
        p.error('--s4a-attempt-02 applies only to certify')
    if a.proof_index and a.command != 'certify':
        p.error('--proof-index applies only to certify')
    if a.disclosed_gains and a.command != 'certify':
        p.error('--disclosed-gains is a certify option')
    if a.jobs is not None and a.command not in ('lock', 'certify'):
        p.error('--jobs is a lock/certify option')
    if a.oracle_cache and a.command not in ('lock', 'certify', 'cache-verify'):
        p.error('--oracle-cache is a lock/certify/cache-verify option')
    if a.fresh_sample is not None and (a.command != 'certify' or a.fresh_sample < 0):
        p.error('--fresh-sample is a nonnegative certify option')
    if a.sample is not None and a.command != 'cache-verify':
        p.error('--sample is a cache-verify option')
    if a.command == 'cache-verify':
        if not a.oracle_cache or not a.sample:
            p.error('cache-verify requires --oracle-cache and --sample K|all')
        result = oracle_cache.OracleCache(a.oracle_cache).verify_directory(a.sample)
        if a.out: write_new(a.out, result)
        else: print(json.dumps(result, sort_keys=True))
        return
    if not a.out: p.error('--out is required')
    jobs = a.jobs or 1
    if a.command in ('custody','check-samples'):
        if not a.samples: p.error('--samples is required')
        from sample_lock_guard import custody, compare
        if a.command=='custody': custody(a.samples,a.out)
        else:
            if not a.reference_samples or not a.reference_sha256: p.error('reference samples and custody sha256 required')
            compare(a.reference_samples,a.samples,a.reference_sha256,a.out)
        return
    if a.lane and a.command!='dry-run': p.error('--lane is only for diagnostic dry-run; gate locking requires all campaign lanes')
    if (a.full or a.escalation_of) and a.command!='lock': p.error('--full/--escalation-of are lock options')
    if a.command in ('certify','refresh') and (not a.samples or not a.lock_sha256): p.error('requires --samples and externally recorded --lock-sha256')
    if a.command=='refresh':
        from sample_lock_guard import read_bound
        write_new(a.out, refresh(read_bound(a.samples, a.lock_sha256)))
        return
    if not a.frame or not a.coverage: p.error('--frame and --coverage are required')
    if a.command=='lock' and not a.candidate: p.error('--candidate is required')
    lanes=json.loads(a.frame.read_text())['lanes']; lanes=[l for l in lanes if not a.lane or l['lane']==a.lane]
    if not lanes: raise ValueError('unknown lane')
    coverage={l['lane']:json.loads((a.coverage/(l['lane']+'.json')).read_text()) for l in lanes}
    for l in lanes: verify_lane(l); verify_coverage(l,coverage[l['lane']])
    if a.command!='dry-run':
        if not a.base: p.error('--base is required')
        expected={(l['lane'],f['path']) for l in lanes for f in l['files']}
    if a.command=='dry-run':
        result=dict(diagnostic_only=True,seed=a.seed,lanes={l['lane']:dict(total=len(l['files']),eligible=[r['path'] for r in coverage[l['lane']]['files'] if r['status']=='clean']) for l in lanes})
        for l in lanes:
            paths=result['lanes'][l['lane']]['eligible']; chosen=min(paths,key=lambda s:digest([a.seed,s])) if paths else None
            f=next((f for f in l['files'] if f['path']==chosen),None)
            o=frame_labeller.inspect(l,f,coverage[l['lane']],True) if f else {}
            result['lanes'][l['lane']].update(selected=chosen,oracle={k:v for k,v in o.items() if k!='source'})
        write_new(a.out,result)
        return
    oracle_identity = oracle_cache.identity()
    cache = oracle_cache.OracleCache(a.oracle_cache, oracle_identity) if a.oracle_cache else None
    population_path = a.frame.with_name('population.json')
    raw_population = population_path.read_bytes() if population_path.is_file() else None
    if a.s4a_attempt_02 and (raw_population is None or sha(raw_population) != a.population_sha256):
        raise ValueError('historical population requires independently held file sha256')
    if a.command=='lock':
        with spool_rows(array_items(a.candidate)) as rows:
            with a.base.open() as source:
                binding=bind_base(rows, map(json.loads,source), expected)
            result=prepare(rows,lanes,coverage,a.seed,a.full,a.escalation_of,baseline_binding=binding,
                           jobs=jobs,cache=cache,oracle_identity=oracle_identity,population=raw_population)
            with new_certificate(a.out) as stream:
                json.dump(wire_lock(result), stream, sort_keys=True, indent=2)
                stream.write('\n')
                run = oracle_cache.run_report(a.command, result['sha256'], oracle_identity, cache)
    else:
        with a.samples.open() as saved, spooled_lock(saved) as lock:
            with a.base.open() as source:
                binding=bind_base(lock['rows'], map(json.loads,source), expected)
            if lock['baseline_binding']!=binding: raise ValueError('stale baseline binding')
            with new_certificate(a.out) as stream:
                try:
                    result=certify(lock,lanes,coverage,a.lock_sha256,stream=stream,jobs=jobs,cache=cache,population=raw_population,attempt_02=a.s4a_attempt_02,
                                   disclosed_gains=a.disclosed_gains, s5_frame_allowance=a.s5_frame_allowance,
                                   proof_index=a.proof_index or a.out.with_suffix('.proofs.json'),
                                   fresh_sample=oracle_cache.DEFAULT_FRESH_SAMPLE if a.fresh_sample is None else a.fresh_sample)
                except oracle_cache.CacheError:
                    print(json.dumps(oracle_cache.run_report(a.command, a.lock_sha256, oracle_identity, cache),
                                     sort_keys=True))
                    raise
                run = oracle_cache.run_report(a.command, a.lock_sha256, oracle_identity, cache)
    print(json.dumps(run, sort_keys=True))
    if a.command=='certify' and not result['accepted']: raise SystemExit(1)


if __name__=='__main__': main()
