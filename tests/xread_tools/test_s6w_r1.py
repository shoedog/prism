"""Round 1 counterexamples. Only the controller's stage bodies see stand-in output."""
from copy import deepcopy
from hashlib import sha256
import json
import os
from pathlib import Path
import subprocess

import pytest

from evidence_population import occurrences
from s6 import check_witnesses as historical
from s6w import carried, check_witnesses as witnesses
from test_s6w import w31

S = Path(__file__).resolve().parent/'s6w'
IMPORTS = {850: (845, 855), 1168: (1163, 1173), 1176: (1175, 1181)}


def event(tag, row):
    return tag+' '+json.dumps(row)


def imports_passes():
    fixture = 'cpp/imports'
    owners = witnesses.read('witness-owners.json')[fixture]['owners']
    expected = {k:v for k,v in witnesses.inventory().items() if k[1].startswith(fixture+'@')}
    lines, full = [], {}
    for group in ('additions', 'controls'):
        lines.append(event('S6WFRAME', dict(group=group, fixture=fixture, owners=owners)))
        for route in witnesses.ROUTES:
            for owner in owners:
                gains = [i for (_,i,r,o),state in expected.items() if (r,o)==(route,owner) and state=='gain']
                records = []
                for i in gains:
                    start = int(i.split('@')[1])
                    records.append(dict(path='m' if start==1176 else 'n', line=23 if start==850 else 29,
                                        dispatch='Cpp', rule_version=1, disposition='binding-write',
                                        macro_calls=[], owner=owner, capture=IMPORTS[start],
                                        discovery=0, emission=0))
                full[group,route,owner] = dict(group=group, fixture=fixture, route=route, owner=owner,
                    retained=[], removed=[], gains=gains, records=records,
                    projected=gains.copy(), live=gains.copy() if route=='Query' else None)
    for (group,i,route,owner),state in expected.items():
        lines.append(event('S6WROW', dict(group=group, id=i, route=route, owner=owner,
                         count=int(state!='absent'), valid=state!='absent', ok=True)))

    def check():
        raw = '\n'.join(lines+[event('S6WFULL', row) for row in full.values()])
        witnesses.observations(raw, expected, True)
    check()
    return full, check


@pytest.mark.parametrize('start', IMPORTS)
def test_controls_gain_record(start):
    full, check = imports_passes()
    owner = '739..1078' if start==850 else '1080..1340'
    for route in witnesses.ROUTES:
        row = full['controls',route,owner]
        index = row['gains'].index(f'cpp/imports@{start}')
        rec = row['records'][index]
        assert rec['capture'] == IMPORTS[start]
        for key, value in dict(capture=tuple(map(int,owner.split('..'))), owner='0..3423',
                               line=0, path='bad', dispatch='C', rule_version=2, macro_calls=['M'],
                               disposition='legacy', discovery=1, emission=1).items():
            row['records'][index] = dict(rec, **{key:value})
            with pytest.raises(ValueError, match='added records'):
                check()
            row['records'][index] = rec
        if route == 'Query':
            for altered in [row['gains'][:index]+row['gains'][index+1:], row['gains']+[row['gains'][index]]]:
                row['live'] = altered
                with pytest.raises(ValueError, match='live drift'):
                    check()
            row['live'] = row['projected'].copy()
    check()


def test_w31_trace_consistency():
    file, trace = w31()
    removed = deepcopy(trace[0]['emitted'][0])
    removed['rule'] = 'fixed-evaluation'
    removed['baseline_id']['emitter'] = 'cpp.legacy'
    trace[0]['removed'] = [removed]
    assert len(occurrences(file, file, trace, 'S6w')) == 2
    removed['baseline_id']['emitter'] = 'cpp.builtin-declarator'
    with pytest.raises(ValueError, match='removed builtin'):
        occurrences(file, file, trace, 'S6w')
    removed['baseline_id']['emitter'] = 'cpp.legacy'
    removed['rule'] = 'builtin-recovery'
    with pytest.raises(ValueError, match='removed builtin'):
        occurrences(file, file, trace, 'S6w')


@pytest.mark.parametrize('incomplete', [True, 0, None])
def test_w31_requires_complete_census(incomplete):
    file, trace = w31()
    assert len(occurrences(file, file, trace, 'S6w')) == 2
    trace[0]['census_incomplete'] = incomplete
    with pytest.raises(ValueError, match='W31'):
        occurrences(file, file, trace, 'S6w')


def prior_log(run, moved):
    pins = (S/'selections.txt').read_text().splitlines()

    def selected(group):
        return ['test '+line.split()[-1]+' ... ok' for line in pins if line.startswith(group+' ')]

    lib = selected('prior-lib') + ['direct-init-unproved:other', '[&]{int (n)(x);}();',
        '    lib::xread_s6_unproved_direct_init_refuses_whole_statement',
        '    lib::xread_s6_refusal_trace', 'test result: FAILED. 40 passed; 2 failed; 0 ignored;']
    (run/'prior-lib.txt').write_text('\n'.join(lib))
    lines = selected('prior-ast') + ['    ast::xread_s6_controls','    ast::xread_s6_additions']
    keys = historical.inventory(include_unmarked=True)
    frames = witnesses.read('../s6/witness-owners.json')
    rows, full = {}, {}
    for (i,r,o),state in keys.items():
        gain = state=='gain' or i in moved
        rows[i,r,o] = dict(id=i, route=r, owner=o, ok=i not in moved, valid=gain,
                           gains=int(gain), exact=int(gain or state=='present'))
        f = i.split('@')[0]
        g = 'gains' if state=='gain' else 'controls'
        for owner in frames[f]['owners']:
            full.setdefault((g,f,r,owner), dict(group=g, fixture=f, route=r, owner=owner,
                            gains=[], records=[], retained=['old'], removed=[], projected=['old']))
    for (g,f,r,o),row in full.items():
        for (i,route,owner),item in rows.items():
            if (i.split('@')[0],route,owner)==(f,r,o) and item['gains']:
                row['gains'].append(i)
                row['records'].append(i+' capture: item')
                row['projected'].append(i)
                if i in moved:
                    lines.append(f'unexpected {i} {r} record')
        row['live'] = row['projected'].copy() if r=='Query' else None

    def write():
        (run/'prior-ast.txt').write_text('\n'.join(lines+
            [event('S6ROW', row) for row in rows.values()]+
            [event('S6FULL', row) for row in full.values()]+
            ['test result: FAILED. 1 passed; 2 failed; 0 ignored;']))
    return rows, full, write


@pytest.mark.parametrize('change', ['substitute','missing-full','capture','retained'])
def test_movement_inventory(tmp_path, monkeypatch, change):
    monkeypatch.syspath_prepend(str(S))
    from s6w import movement
    # Isolate the historical log from the separately checked S6w adapter logs.
    monkeypatch.setattr(movement, 'check', lambda *a, **k: None)
    rows, full, write = prior_log(tmp_path, movement.MOVED)
    write()
    movement.inspect(tmp_path)
    if change == 'substitute':
        rows['cpp/negatives@1075','Query','0..3463'] = rows['cpp/negatives@1152','Query','0..3463']
    elif change == 'missing-full':
        del full['controls','cpp/imports','Manual','1080..1340']
    else:
        row = full['controls','cpp/imports','Manual','1080..1340']
        if change == 'capture':
            row['records'][row['gains'].index('cpp/imports@1149')] = 'changed capture'
        else:
            row['retained'] = ['different']
    write()
    with pytest.raises(ValueError):
        movement.inspect(tmp_path)


def campaign_labels():
    shell = (S/'campaign.sh').read_text()
    fragment = shell[shell.index('targets=('):shell.index('archive_receipts()')]
    return subprocess.check_output(['bash','-c',fragment+'printf "%s\\n" "${stages[@]}"'], text=True).splitlines()


def attempt(run):
    run.mkdir()
    logs = run.with_name(run.name+'-stages')
    logs.mkdir()
    labels = campaign_labels()
    assert len(labels)==len(set(labels))==78
    (logs/'stages.ok').write_text(''.join('OK\t'+s+'\n' for s in labels))
    (run/'candidate-head.txt').write_text('candidate')
    (run/'candidate-inputs.txt').write_text('inputs')
    (run/'lock.sha256').write_text('draw')
    (run/'sample-lock.json').write_text('sample')
    (run/'changed-gains.jsonl').write_text('')
    members = carried.reference()
    for row in members:
        row.pop('lock')
        row['key']['config'] = carried.fixture_config(carried.LANE, run, 'Cpp')
    transition = dict(accepted=True, current='draw', **carried.check_sample(members,run))
    for name in ('sample-equality.json','transition.json'):
        (run/name).write_text(json.dumps(transition))
    (run/'population').mkdir()
    (run/'population/population.json').write_text(json.dumps(dict(
        product_slice='S6w', changed=0, fixtures=134, corpus_lanes=13)))
    outputs = {'population':['population/population.json'], 'lock':['lock.sha256','sample-lock.json'],
               'check-samples':['sample-equality.json','changed-gains.jsonl'], 'transition':['transition.json']}
    with (logs/'stages.sha256').open('w') as out:
        for label in labels:
            log = logs/(label.replace(' ','-')+'.out')
            log.write_text(label)
            for p in [log]+[run/name for name in outputs.get(label,[])]:
                out.write(sha256(p.read_bytes()).hexdigest()+'  '+str(p)+'\n')
    return logs, transition


@pytest.mark.parametrize('change', ['valid','resume','duplicate','label','order','sample','population','log','lock'])
def test_final_receipt(tmp_path, monkeypatch, change):
    monkeypatch.syspath_prepend(str(S))
    from s6w.receipt import receipt
    run = tmp_path/'synthetic'
    logs, transition = attempt(run)
    stages = logs/'stages.ok'
    if change == 'valid':
        receipt(run)
        entry = json.loads((run/'admission_s6w.json').read_bytes())['admission_s6w']
        assert len(entry['receipts']) == 78
        return
    if change == 'resume':
        (logs/'DIAGNOSTIC').write_text('resume')
    elif change == 'duplicate':
        pair = transition['builtin_carried']
        pair[1] = pair[0]
        (run/'transition.json').write_text(json.dumps(transition))
    elif change == 'label':
        stages.write_text(stages.read_text().replace('l3 cpython','capture-redis'))
        (logs/'l3-cpython.out').unlink()
    elif change == 'order':
        lines = stages.read_text().splitlines()
        lines[:2] = reversed(lines[:2])
        stages.write_text('\n'.join(lines)+'\n')
    else:
        path = {'sample':run/'sample-equality.json', 'population':run/'population/population.json',
                'log':logs/'capture-redis.out', 'lock':run/'sample-lock.json'}[change]
        path.write_text(path.read_text()+' ')
    with pytest.raises(ValueError):
        receipt(run)
    assert not (run/'admission_s6w.json').exists()


def stage_result(tmp_path, stage, output):
    source = (S/'controller.sh').read_text()
    # Only the functions and stage switch. No host preparation or execution.
    program = '''
set -euo pipefail
R=$PWD
testargs=(test)
release=(release)
T=$(dirname "$S")
CD=driver
XREAD_TRUTH_JAVA=java
XREAD_SPAN_PROBE=probe
run() { printf '%s\\n' "$RESULT"; }
''' + source[source.index('large()'):source.index('unset XREAD_READER_INDEX')] + source[source.index('case "${1:-}" in\ncustody)'):]
    res = subprocess.run(['bash','-c',program,'controller',stage], cwd=tmp_path,
                         capture_output=True, text=True, env=dict(os.environ,S=str(S),RESULT=output))
    assert output in res.stdout, res
    return res


@pytest.mark.parametrize('stage', 'lib ast lang_java lang_cpp lang_c navigation integration prism-review prism-mcp'.split())
def test_native_execution(tmp_path, stage):
    empty = 'test result: ok. 0 passed; 0 failed; 0 ignored;'
    positive = 'test result: ok. 2 passed; 0 failed; 1 ignored;'
    good = empty+'\n'+positive+'\n'+empty if stage.startswith('prism-') else positive
    assert stage_result(tmp_path, stage, good).returncode == 0
    for output in (empty, empty.replace('0 ignored','5 ignored'), '5 tests, 0 benchmarks'):
        rejected = stage_result(tmp_path, stage, output)
        assert rejected.returncode and 'no executed tests' in rejected.stderr, rejected


def test_python_execution(tmp_path):
    ids = (S/'python-ids.txt').read_text().splitlines()
    original = [i for i in ids if '/test_s6w.py::' in i]
    assert len(original) == len(set(original)) == 20
    passed = [i+' PASSED' for i in ids]
    other = 'tests/xread_tools/test_other.py::test_ok PASSED'
    assert stage_result(tmp_path,'python','\n'.join(passed+[other])).returncode == 0
    for rows in [ids, [other], passed[1:]+[other], passed[1:]+[passed[1]], [i+' SKIPPED' for i in ids]]:
        rejected = stage_result(tmp_path,'python','\n'.join(rows))
        assert rejected.returncode and 'S6w Python results' in rejected.stderr, rejected
