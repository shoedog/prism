"""S7 has exactly one allocated fixture removal and no corpus movement."""
from copy import deepcopy
import json
from pathlib import Path

import pytest

from certify_families import RULES, validate_rows, l1_evidence
from corpus_manifest import digest
from evidence_population import occurrences
from l2_routing import validate_routing
from run_layers import check_slice_disclosure
from s2_controls import staging
from test_s6w import w31

HERE = Path(__file__).parent
CASE = 'cpp/s02_scope'
RULE = 'builtin-conditional'


def test_s7_routes():
    from observer_overlay import S7_BASE
    assert S7_BASE=='7dd3e6bbeb45b462aee8d8d519323ad5a815927a'
    old, new = staging('S6w'), staging('S7')
    assert old['rows']['S135']=='main'
    old['rows']['S135']='fixed'
    old['completed'].append('S7')
    assert new==old
    for rid in ('S135','S135B','S135C'):
        bad=deepcopy(new)
        bad['rows'][rid]='main' if rid=='S135' else 'fixed'
        with pytest.raises(ValueError):
            validate_routing(bad,bad['completed'])


@pytest.mark.parametrize('lane',[CASE,'cpp/w31_reference_to_array','black','leveldb'])
def test_s7_disclosure(lane):
    result=dict(contract='strict-only', changes=4 if lane==CASE else 0)
    check_slice_disclosure({lane:result},'S7')
    for bad in [dict(result,changes=1),dict(result,contract=None)]:
        with pytest.raises(ValueError):
            check_slice_disclosure({lane:bad},'S7')


def test_s7_carries_w31():
    file, trace = w31()
    assert occurrences(file,file,trace,'S7') == occurrences(file,file,trace,'S6w')
    trace[0]['emitted'][0]['baseline_id']['discovery']+=1
    with pytest.raises(ValueError):
        occurrences(file,file,trace,'S7')


def sample():
    file,trace=w31()
    source=HERE.parent/'fixtures/dfg_xread/cpp/s02_scope.cpp'
    import hashlib
    file.update(lane=CASE,path=source.name,sha256=hashlib.sha256(source.read_bytes()).hexdigest(),config=digest({}))
    for o,t,owner in zip(file['owners'],trace,[['translation_unit',0,1276,None],['function_definition',100,473,'s135']]):
        o['owner']=t['owner']=owner
        rec=t['emitted'].pop()
        rec['span']=dict(start=206,end=207,line=10,path='o')
        rec.update(rule=RULE, disposition='read-or-nonvariable')
        rec['baseline_id'].update(owner=owner[1:3],capture=[205,220],emitter='query.assign',
                                  discovery=5 if owner[0]=='translation_unit' else 3)
        o['spans']=[rec['span']]
        t['removed']=[rec]
    new=deepcopy(file)
    for o in new['owners']:
        o['spans']=[]
    return file,new,trace


def test_s7_only_assigned_contributions():
    before,after,trace=sample()
    rows=occurrences(before,after,trace,'S7')
    assert len(rows)==2 and all(r['family']==RULE and r['after'] is None for r in rows)
    for key,value in [('disposition','binding-write'),('rule','fixed-evaluation'),('version',0)]:
        bad=deepcopy(trace)
        bad[0]['removed'][0][key]=value
        with pytest.raises(ValueError):
            occurrences(before,after,bad,'S7')
    with pytest.raises(ValueError):
        occurrences(dict(before,lane='leveldb'),dict(after,lane='leveldb'),trace,'S7')


def test_s7_fixture_only():
    before,after,trace=sample()
    rows=occurrences(before,after,trace,'S7')
    def validate():
        key=rows[0]['key']
        validate_rows(rows,[dict(lane=key['lane'], grammar=key['grammar'], files=[
            dict(path=key['path'], language='Cpp', sha256=key['sha256'],config={},
                 frozen_l1_fixture=key['lane'])])],(),None)
    assert RULES[RULE]['positive']==[CASE+'@206']
    l1_evidence({RULE})
    validate()
    for row in rows:
        row['key']['lane']='leveldb'
    with pytest.raises(ValueError,match='fixture'):
        validate()


def test_s7_independent_truth():
    from fixture_oracle import inspect
    from certify_families import eligibility, identity, sampling
    before,after,trace=sample()
    rows=occurrences(before,after,trace,'S7')
    file=dict(path=before['path'],sha256=before['sha256'],frozen_l1_fixture=CASE)
    lane=dict(root=str(HERE.parent/'fixtures/dfg_xread/cpp'))
    report=inspect(lane,file,True)
    label,=(r for r in report['labels'] if r['start']==206)
    assert (label['label'],label['role'])==('READ','target-cond')
    receipts={identity(r):eligibility(r,report,set(report['mapped'])) for r in rows}
    group,=sampling(dict(rows=rows,seed=818,eligibility=receipts))['groups']
    assert group['stratum']==[RULE,'Cpp',CASE,False]
    assert group['n']==group['N']==group['total']==2 and set(group['sample'])==receipts.keys()


def test_s7_pre_and_post_admission(monkeypatch):
    from s7 import preview
    from s0b_locks import load_lock
    import s2_controls
    import l2_routing
    completion=load_lock('completed_slices.json')
    route=staging('S7')
    if 'S7' not in completion['completed']:
        completion, new=preview.preview()
        assert new==route
    assert completion['completed']==route['completed']
    assert completion['required_before_admission']==[]
    def admitted(name):
        if name=='completed_slices.json':
            return deepcopy(completion)
        if name=='l2_routes.json':
            return deepcopy(route)
        return load_lock(name)
    for module in (s2_controls,l2_routing,preview):
        monkeypatch.setattr(module,'load_lock',admitted)
    assert staging('S7')==route and staging('S6w')['rows']['S135']=='main'
    with pytest.raises(ValueError,match='pre-admission'):
        preview.preview()


def test_s7_edge_delta():
    from s7.edges import fixture_edges
    golden=HERE.parent/'fixtures/dfg_xread/goldens/cpp/s02_scope.edges.jsonl'
    edges=list(map(json.loads,golden.read_text().splitlines()))
    def key(e):
        return e['from']['start_byte'],e['to']['start_byte']
    # Historical main includes other S2 edges. Use unchanged padding to
    # isolate the S7 delta without treating main as an S6w receipt.
    delta=[e for e in edges if key(e) in ((113,299),(206,100),(206,299))]
    kept=[e for e in edges if e not in delta][:23]
    old=kept+delta
    changed=deepcopy(next(e for e in delta if key(e)==(113,299)))
    del changed['kill_line']
    changed.update(confidence='exact',doubt=None)
    new=kept+[changed]
    fixture_edges(CASE,old,new)
    for bad in [new[:-1],new+[delta[0]],new[1:]+[new[1]]]:
        with pytest.raises(ValueError):
            fixture_edges(CASE,old,bad)
    with pytest.raises(ValueError):
        fixture_edges('cpp/w31_reference_to_array',old,new)


def test_s7_fresh_stages(tmp_path):
    import subprocess
    from s7 import receipt
    body=(HERE/'s7/campaign.sh').read_text()
    stages=body[body.index('targets=('):body.index('archive_receipts()')]
    labels=subprocess.check_output(['bash','-c',stages+'printf "%s\\n" "${stages[@]}"'],text=True)
    assert labels.splitlines()==receipt.STAGES and len(set(receipt.STAGES))==78
    assert len(receipt.OUTPUTS['compiler'])==2*(208+34)
    assert len(receipt.OUTPUTS['probes'])==1+4*270
    for lane in receipt.LANES:
        assert f's7-sites-{lane}.json' in receipt.OUTPUTS['capture '+lane]
    from s7.gaps import summarize
    frame = dict(scope='unit', digest='defs', scope_digest='scope', inputs=[['a.cpp','abc','Cpp']],
                 loader_skips=[], incomplete=False)
    file = dict(path='a.cpp', sha256='abc', error=False, targets=[[1, 8]], removed=[])
    refusal = dict(path='a.cpp', start=1, end=8, reason='enclosing-macro')
    line = '#1081 '+json.dumps(refusal)
    findings = summarize('unit', frame, [file], [line, line])
    assert len(findings['sites']) == 1 and findings['sites'][0]['refusals']==['enclosing-macro']
    assert findings['reports'] == 2 and not findings['stop']
    for bad in ([], [file, file], [dict(file, sha256='stale')]):
        with pytest.raises(ValueError):
            summarize('unit', frame, bad, [])
    with pytest.raises(ValueError):
        summarize('unit', frame, [file], [line.replace('a.cpp','b.cpp')])
    assert summarize('unit', frame, [dict(file, removed=['moved'])], [])['stop']
    exposed = '#1081-exposure '+json.dumps(dict(refusal, spelling='JOIN', reason='poisoned', count=2))
    assert summarize('unit', frame, [file], [exposed])['stop']
    run=tmp_path/'fake'
    logs=tmp_path/'fake-stages'
    logs.mkdir()
    (logs/'DIAGNOSTIC').touch()
    with pytest.raises(ValueError,match='diagnostic'):
        receipt.receipt(run)
    proof=logs/'adapter.out'
    proof.write_text('first')
    line=receipt.digest(proof)+'  '+str(proof)
    receipt.verify_file(proof,line)
    proof.write_text('second')
    with pytest.raises(ValueError,match='changed'):
        receipt.verify_file(proof,line)


def mock_events(candidate):
    # Synthetic logs exercise just the wire checker. The controller supplies
    # the actual contribution strings from its independently built overlay.
    from s7 import check_witnesses as w
    from collections import defaultdict
    expected=w.inventory()
    frames=w.read('witness-owners.json')
    lines=[]
    def add(tag,**fields):
        lines.append('S7'+tag+' '+json.dumps(fields))
    if candidate:
        add('TRACES',refusals=w.read('traces.json'),exposures=w.read('exposures.json'))
    else:
        lines.extend(['    mock::xread_s7_positives','    mock::xread_s7_refusal_trace'])
    moves=defaultdict(list)
    for (group,ident,route,owner),state in expected.items():
        removed=state=='removed'
        if removed:
            moves[ident.split('@')[0],route,owner].append([ident,candidate,True,ident+' baseline'])
        add('ROW',group=group,id=ident,route=route,owner=owner,
            count=int(not candidate) if removed else 1+int(ident=='cpp/c15@39'),
            moved=int(removed and candidate),ok=not removed or candidate)
    for group,f in sorted({(k[0],k[1].split('@')[0]) for k in expected}):
        add('FRAME',group=group,fixture=f,owners=frames[f]['owners'])
        for route in w.ROUTES:
            for owner in frames[f]['owners']:
                changes=moves[f,route,owner]
                spans=['kept']+([] if candidate else [c[0] for c in changes])
                add('FULL',group=group,fixture=f,owner=owner,route=route,retained=['kept'],
                    prior=[],changed=changes,live=spans,projected=spans)
    return '\n'.join(lines)


def test_s7_wrong_designs_and_custody(tmp_path):
    from s7 import check_witnesses as w
    from s7.wrong_designs import challenge
    raw=mock_events(True)
    (tmp_path/'base-red.txt').write_text(mock_events(False))
    log=tmp_path/'candidate-witnesses.txt'
    log.write_text(raw)
    assert w.check(tmp_path,True)['rows']=={'removed':736,'present':3846}
    assert len(challenge(raw))==16
    for changed in (raw.replace('s02_scope@206 baseline','mismatch'),
                    raw.replace('S7FRAME','MISSING',1),raw+'\n'+raw.splitlines()[1]):
        log.write_text(changed)
        with pytest.raises(ValueError):
            w.check(tmp_path,True)


def test_s7_exact_selection(tmp_path):
    from s7.check_selection import check
    log=tmp_path/'mock'
    names=[line.split()[2] for line in (HERE/'s7/selections.txt').read_text().splitlines()
           if line.startswith('ast ')]
    assert len(names)==4
    raw=''.join('test '+name+' ... ok\n' for name in names)
    log.write_text(raw)
    check(log,'ast')
    log.write_text(raw.replace(names[0],names[1]))
    with pytest.raises(ValueError,match='selection'):
        check(log,'ast')


def test_s7_published_receipt_is_bounded(tmp_path):
    from s7 import receipt
    from s0b_locks import load_lock
    completion=load_lock('completed_slices.json')
    if 'S7' not in completion['completed']:
        completion, _=receipt.preview()
    # Preserve per-output hashes outside the committed completion document.
    entry=dict(base=receipt.BASE,outputs={str(i):'sha' for i in range(3000)},
               conditional_outputs={'lib':['lib.flake1.out']},receipts={'adapter.out':'hash'})
    receipt.write_completion(tmp_path,completion,entry)
    raw=tmp_path/'admission_s7.json'
    assert json.loads(raw.read_bytes())==dict(admission_s7=entry)
    published=(tmp_path/'admitted-completed_slices.json').read_text()
    assert len(published.splitlines())<1000
    doc=json.loads(published)
    assert doc['completed'][-1]=='S7' and doc['required_before_admission']==[]
    assert doc['admission_s7']==dict(base=receipt.BASE,receipts=entry['receipts'],
                                    receipt_sha256=receipt.digest(raw))
    assert '1 future slice RED' not in doc['description']
    with pytest.raises(FileExistsError):
        receipt.write_completion(tmp_path,completion,entry)


@pytest.mark.parametrize('owner', [0, 1])
def test_s7_query_ordinal(owner):
    before, after, trace = sample()
    rows = occurrences(before, after, trace, 'S7')
    assert len(rows) == 2
    assert rows[owner]['emitter'] == 'query.assign' and rows[owner]['capture'] == [205, 220]
    assert rows[owner]['candidate_trace']['baseline_id']['discovery'] == (5, 3)[owner]
    original = trace[owner]['removed'][0]['baseline_id']
    failures = []

    def reject(label, bid, *, coordinate=False, version=1):
        b, a, t = json.loads(json.dumps([before, after, trace]))
        t[owner]['removed'][0].update(baseline_id=json.loads(json.dumps(bid)), version=version)
        if coordinate:
            for item in (b['owners'][owner], a['owners'][owner], t[owner]):
                item['owner'][1:3] = bid['owner']
        try:
            occurrences(b, a, t, 'S7')
        except ValueError:
            return
        except (KeyError, TypeError) as exc:
            failures.append((label, repr(exc)))
        else:
            failures.append((label, 'accepted'))

    for key in original:
        reject('missing '+key, {k:v for k,v in original.items() if k != key})
    reject('extra', dict(original, extra=None))
    reject('emitter', dict(original, emitter=False))
    reject('swapped', dict(original, discovery=(3, 5)[owner]))
    for key in ('emission', 'discovery', 'owner', 'capture'):
        pair = key in ('owner', 'capture')
        if pair:
            for endpoints in (original[key][:1], original[key]+[0]):
                reject((key, len(endpoints)), dict(original, **{key:endpoints}))
        for i in range(2 if pair else 1):
            n = original[key][i] if pair else original[key]
            for value in (n+1, False, True, float(n), str(n)):
                bid = deepcopy(original)
                if pair:
                    bid[key][i] = value
                else:
                    bid[key] = value
                reject((key, i, value), bid)
                if key == 'owner':
                    reject(('coordinated', i, value), bid, coordinate=True)
    for version in (True, 1.0, '1'):
        reject(('version', version), original, version=version)
    assert failures == [], failures


def test_s7_full_selection(tmp_path, monkeypatch):
    from hashlib import sha256
    from s7 import check_selection
    from s7.check_selection import check
    pins = (HERE/'s7/python-ids.txt').read_text().splitlines()
    prior = 'tests/xread_tools/test_fixture_root.py::test_default_root_is_independent_of_cwd'
    fixture = 'tests/fixtures/dfg_xread/test_s135.py::test_s135_condition_and_arms'
    optional = 'tests/xread_tools/test_s0f_scale.py::test_controller_redis_streaming'
    names = [prior, optional, fixture, *pins]
    collected = tmp_path/'pytest-collected.txt'
    log = tmp_path/'pytest.txt'

    def collect(items):
        monkeypatch.setattr(check_selection, 'FULL_PYTHON', sha256('\n'.join(sorted(items)).encode()).hexdigest())
        collected.write_text(''.join(n+'\n' for n in items) + f'\n{len(items)} tests collected in 0.20s\n')

    def passed(items):
        return ''.join(n+' PASSED\n' for n in items)

    collect(names)
    valid = passed(names).replace(optional+' PASSED', optional+' SKIPPED (missing observations)')
    log.write_text(valid)
    check(log, 'python')
    collected.write_text(collected.read_text()+'1 deselected\n')
    with pytest.raises(ValueError, match='deselected'):
        check(log, 'python')
    collect(names)
    collected.write_text(collected.read_text().replace(prior, prior+'-changed'))
    with pytest.raises(ValueError, match='collection'):
        check(log, 'python')
    collect(names)
    for raw in (passed(pins)+'3 deselected\n', passed([fixture, *pins]), valid+'1 deselected\n',
                valid.replace(prior, fixture), valid.replace(prior+' PASSED', prior+' SKIPPED'),
                valid.replace(prior+' PASSED', prior+' FAILED'), valid+passed([fixture])):
        log.write_text(raw)
        with pytest.raises(ValueError):
            check(log, 'python')
    for items in (pins, [prior, *pins], [fixture, *pins], [fixture, prior, prior, *pins]):
        collect(items)
        log.write_text(passed(items))
        with pytest.raises(ValueError):
            check(log, 'python')
    log.write_text(passed(pins))
    check(log, 'python-draft')


def test_s7_checkout_relative(tmp_path):
    import subprocess
    for name in ('verify', 'campaign', 'controller'):
        source = (HERE/'s7'/f'{name}.sh').read_text()
        assert 'prism-818-s7' not in source
        # Exercise just the checkout selection, from another working directory.
        prologue = source.split('\ncd ', 1)[1].splitlines()[0]
        here = subprocess.check_output(['bash', '-ec', 'cd '+prologue+'\npwd -P',
                                        HERE/'s7'/f'{name}.sh'], cwd=tmp_path, text=True)
        assert Path(here.strip()) == HERE.parents[1].resolve()


def test_s7_discarded_twins(monkeypatch):
    from s7 import compiler
    source = compiler.source
    assert len(set(compiler.DISCARDED)) == 26
    for key in compiler.DISCARDED:
        assert compiler.inspect(key, [], None) == []
        kept = compiler.inspect(key+'_keep', [], None)
        assert len(kept) == 1 and kept[0][1] == 'c'
        assert compiler.inspect(key, [], None, no_drop=True) == kept

        with monkeypatch.context() as patch:
            patch.setattr(compiler, 'source', lambda _: source(key+'_keep'))
            with pytest.raises(ValueError, match='discarding macro'):
                compiler.inspect(key, [], None)
            patch.setattr(compiler, 'source', lambda _: source(key))
            with pytest.raises(ValueError, match='missing conditional'):
                compiler.inspect(key+'_keep', [], None)
