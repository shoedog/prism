"""S6w review counterexamples. Native stage bodies see stand-in output."""
from contextlib import contextmanager
from copy import deepcopy
from hashlib import sha256
import json
import os
from pathlib import Path
import subprocess

import pytest

from evidence_population import occurrences
from s6 import check_witnesses as historical
from s6w import carried, check_witnesses as witnesses, receipt as admission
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


def record_stages(run, logs, labels):
    # Run the campaign's actual success hook without any host setup, runners or archive.
    shell = (S/'campaign.sh').read_text()
    hook = shell[shell.index('passed()'):shell.index('original_failures=')]
    program = 'set -euo pipefail\nresume=\nreceipt="$logs/stages.ok"\n' + hook + '''
for stage in "$@"; do
    name=${stage// /-}
    passed
done
'''
    return subprocess.run(['bash','-c',program,'record',*labels], text=True, capture_output=True,
                          env=dict(os.environ, T=str(S), R=str(run), logs=str(logs)))


def reviewed_results(labels):
    # Independent minimum, even if a producer and its verifier both omit a result.
    paths = {'candidate-witnesses.txt', 'candidate-lib.txt', 'l2/ledger.json', 'wrong-designs.json',
             'captures/redis/redis/scope/reduced-identity.json'}
    for label in labels:
        stage, _, lane = label.partition(' ')
        if stage == 'l3':
            paths.add(f'l3-{lane}/summary.json')
            reports = (['ledger-equality.json', 'disabled-ledger-equality.json'] if lane == 'black'
                       else ['comparison-skipped.json'])
            paths.update(f'l3-{lane}/{lane}/{name}' for name in reports)
            paths.update(f'replays/{lane}/{name}' for name in ('ledger.json', 'disabled-ledger.json'))
            paths.add(f'evidence/{lane}/replay.json')
        if stage == 'profile':
            paths.add(f'profile-{lane}.json')
    return paths


@pytest.fixture(scope='module')
def attempt(tmp_path_factory):
    run = tmp_path_factory.mktemp('receipt')/'synthetic'
    run.mkdir()
    logs = run.with_name(run.name+'-stages')
    logs.mkdir()
    labels = campaign_labels()
    assert len(labels)==len(set(labels))==78
    for label in labels:
        (logs/(label.replace(' ','-')+'.out')).write_text(label)
    paths = reviewed_results(labels).union(*admission.OUTPUTS.values())
    for name in paths:
        path = run/name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(name)
    full, _ = imports_passes()
    (run/'candidate-witnesses.txt').write_text('\n'.join(event('S6WFULL', r) for r in full.values()))
    (run/'l2/ledger.json').write_text(json.dumps(dict(fixtures={carried.LANE:dict(changes=0)}, errors=[])))
    (run/'l3-black/summary.json').write_text(json.dumps(dict(lanes=dict(black=dict(changes=0)))))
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
    (run/'population/population.json').write_text(json.dumps(dict(
        product_slice='S6w', changed=0, fixtures=134, corpus_lanes=13)))
    recorded = record_stages(run, logs, labels)
    assert recorded.returncode == 0, recorded.stderr
    assert recorded.stdout.splitlines() == ['OK\t'+s for s in labels]
    return run, logs


@contextmanager
def preserve(*paths):
    originals = {p:p.read_bytes() if p.exists() else None for p in paths}
    try:
        yield
    finally:
        for path, raw in originals.items():
            if raw is None:
                path.unlink(missing_ok=True)
            else:
                path.write_bytes(raw)


@pytest.fixture
def campaign(attempt):
    run, logs = attempt
    with preserve(run/'admission_s6w.json', logs/'stages.ok', logs/'stages.sha256', logs/'DIAGNOSTIC',
                  logs/'l3-cpython.out', logs/'capture-redis.out', run/'transition.json',
                  run/'sample-equality.json', run/'population/population.json', run/'sample-lock.json'):
        yield run, logs


@pytest.mark.parametrize('change', ['valid','resume','duplicate','label','order','sample','population','log','lock'])
def test_final_receipt(campaign, change):
    run, logs = campaign
    stages = logs/'stages.ok'
    if change == 'valid':
        admission.receipt(run)
        entry = json.loads((run/'admission_s6w.json').read_bytes())['admission_s6w']
        assert len(entry['receipts']) == 78
        return
    if change == 'resume':
        (logs/'DIAGNOSTIC').write_text('resume')
    elif change == 'duplicate':
        transition = json.loads((run/'transition.json').read_bytes())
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
        admission.receipt(run)
    assert not (run/'admission_s6w.json').exists()


@pytest.mark.parametrize('change', ['duplicate','eligibility','config','previous'])
def test_w31_before_hashing(campaign, change):
    run, logs = campaign
    comparison = run/'sample-equality.json'
    transition = json.loads(comparison.read_bytes())
    pair = transition['builtin_carried']
    expected = 'W31 sample drift'
    if change == 'duplicate':
        pair[1] = pair[0]
    elif change == 'eligibility':
        pair[1]['eligibility']['labellable'] = False
    elif change == 'config':
        pair[1]['key']['config'] = carried.fixture_config(carried.LANE, run.parent/'other', 'Cpp')
        expected = 'W31 include root drift'
    else:
        transition['previous'] = '0'*64
        expected = 'W31 transition'
    for path in (comparison, run/'transition.json'):
        path.write_text(json.dumps(transition))
    # Both files already contain the same bad data when their stage digests are made.
    manifest = logs/'stages.sha256'
    lines = []
    for line in manifest.read_text().splitlines():
        _, name = line.split('  ', 1)
        if Path(name) in (comparison, run/'transition.json'):
            line = sha256(Path(name).read_bytes()).hexdigest()+'  '+name
        lines.append(line+'\n')
    manifest.write_text(''.join(lines))
    hashes = admission.verified_outputs(run, logs)
    assert hashes[comparison] == hashes[run/'transition.json']
    with pytest.raises(ValueError, match=expected):
        admission.receipt(run)
    assert not (run/'admission_s6w.json').exists()


def test_bound_results(campaign):
    run, logs = campaign
    admission.receipt(run)
    entry = json.loads((run/'admission_s6w.json').read_bytes())['admission_s6w']
    expected = reviewed_results(campaign_labels()).union(*admission.OUTPUTS.values())
    assert set(entry['outputs']) == expected
    assert entry['g4'] == dict(authority='adapter', paired_passes=['additions','controls'],
                               smoke_only=['prior','positions','ast'], smoke_checks=['status','selection'])
    assert entry['conditional_outputs']['lib'] == []
    assert entry['conditional_outputs']['capture redis'] == ['captures/redis/redis/scope/reduced-identity.json']
    assert entry['conditional_outputs']['l3 black'] == [
        'l3-black/black/ledger-equality.json', 'l3-black/black/disabled-ledger-equality.json']
    assert entry['conditional_outputs']['l3 redis'] == ['l3-redis/redis/comparison-skipped.json']
    # Exercise the finalizer's per-file check for every result against its original
    # digest line. Avoid rehashing the entire 147-lane fixture for each mutation.
    lines = {Path(line.split('  ', 1)[1]):line for line in (logs/'stages.sha256').read_text().splitlines()}
    for name in sorted(expected):
        path = run/name
        assert entry['outputs'][name] == sha256(path.read_bytes()).hexdigest()
        with preserve(path):
            path.write_bytes(path.read_bytes()+b'!')
            with pytest.raises(ValueError, match='stage output changed'):
                admission.verify_file(path, lines[path])
            path.unlink()
            with pytest.raises(ValueError, match='missing stage output'):
                admission.verify_file(path, lines[path])


def test_reviewed_result_files(campaign):
    # Exercise full finalization independently for each reviewed file. Collect
    # every wrong acceptance, even when both mutations on the same file pass.
    run, logs = campaign
    manifest = (logs/'stages.sha256').read_bytes()
    accepted = []
    for name in sorted(reviewed_results(campaign_labels())):
        path = run/name
        with preserve(path):
            for action in ('substitute','delete'):
                if action == 'substitute':
                    path.write_bytes(path.read_bytes()+b'!')
                else:
                    path.unlink()
                try:
                    admission.receipt(run)
                except ValueError as error:
                    assert 'stage output' in str(error), (name, error)
                    assert not (run/'admission_s6w.json').exists()
                else:
                    accepted.append((name, action))
                    (run/'admission_s6w.json').unlink()
    assert (logs/'stages.sha256').read_bytes() == manifest
    assert not accepted, (len(accepted), accepted)


def test_output_inventory_drift(campaign):
    run, logs = campaign
    extra = run/'captures/redis/redis/scope/foreign-files.json'
    with preserve(extra):
        extra.write_text('added after capture')
        with pytest.raises(ValueError, match='stage output'):
            admission.receipt(run)
    manifest = logs/'stages.sha256'
    lines = manifest.read_bytes().splitlines(keepends=True)
    for altered in [lines[1:], lines+[lines[0]], [lines[1],lines[0],*lines[2:]], [b''.join(lines)[:-1]]]:
        manifest.write_bytes(b''.join(altered))
        with pytest.raises(ValueError, match='stage output'):
            admission.receipt(run)
    assert not (run/'admission_s6w.json').exists()


@pytest.mark.parametrize('change', ['capture','changes','errors','black','replay','profile','wrong-designs',
                                   'equality','reuse'])
def test_detailed_result_drift(campaign, change):
    run, logs = campaign
    name = dict(capture='candidate-witnesses.txt', changes='l2/ledger.json', errors='l2/ledger.json',
                black='l3-black/summary.json', replay='replays/cpython/ledger.json',
                profile='profile-redis.json', equality='l3-black/black/disabled-ledger-equality.json',
                reuse='l3-redis/redis/comparison-skipped.json').get(change, 'wrong-designs.json')
    path = run/name
    manifest = (logs/'stages.sha256').read_bytes()
    with preserve(path):
        if change == 'capture':
            full, check = imports_passes()
            row = full['controls','Manual','1080..1340']
            record = row['records'][row['gains'].index('cpp/imports@1168')]
            assert record['capture'] == (1163,1173)
            record['capture'] = (1080,1340)
            with pytest.raises(ValueError, match='added records'):
                check()
            path.write_text('\n'.join(event('S6WFULL', r) for r in full.values()))
        elif change in ('changes','errors','black'):
            data = json.loads(path.read_bytes())
            if change == 'changes':
                data['fixtures'][carried.LANE]['changes'] = 1
            elif change == 'errors':
                data['errors'].append('failed obligation')
            else:
                data['lanes']['black']['changes'] = 1
            path.write_text(json.dumps(data))
        else:
            path.write_text('substituted')
        for action in ('substitute','delete'):
            if action == 'delete':
                path.unlink()
            with pytest.raises(ValueError):
                admission.receipt(run)
            assert not (run/'admission_s6w.json').exists()
            assert (logs/'stages.sha256').read_bytes() == manifest


@pytest.mark.parametrize('stage,name,add', [
    ('adapter','candidate-witnesses.txt',False),
    ('l3 black','l3-black/black/ledger-equality.json',False),
    ('l3 redis','l3-redis/redis/comparison-skipped.json',False),
    ('l3 black','l3-black/black/comparison-skipped.json',True),
    ('capture black','capture-sites-black.json',True),
], ids=['missing','partial','neither','both','failed-capture'])
def test_incomplete_stage(campaign, stage, name, add):
    run, logs = campaign
    path = run/name
    before = (logs/'stages.ok').read_bytes()
    manifest = (logs/'stages.sha256').read_bytes()
    with preserve(path):
        if add:
            path.write_text('extra')
        else:
            path.unlink()
        result = record_stages(run, logs, [stage])
        assert result.returncode and 'stage output' in result.stderr, result
        assert (logs/'stages.ok').read_bytes() == before
        assert (logs/'stages.sha256').read_bytes() == manifest
        with pytest.raises(ValueError):
            admission.receipt(run)


def test_first_lib_log(campaign):
    run, logs = campaign
    flake = logs/'lib.flake1.out'
    with preserve(flake):
        flake.write_text('failed first run')
        with pytest.raises(ValueError):
            admission.receipt(run)
        manifest = logs/'stages.sha256'
        lines = manifest.read_text().splitlines(keepends=True)
        index, = [i for i,line in enumerate(lines) if line.endswith('/lib.out\n')]
        end, = [i for i,line in enumerate(lines) if line.endswith('/ast.out\n')]
        manifest.write_text(''.join(lines[:index]))
        with preserve(logs/'stages.ok'):
            result = record_stages(run, logs, ['lib'])
            assert result.stdout == 'OK\tlib\n' and result.returncode == 0, result
        with manifest.open('a') as out:
            out.writelines(lines[end:])
        admission.receipt(run)
        entry = json.loads((run/'admission_s6w.json').read_bytes())['admission_s6w']
        assert entry['receipts'][flake.name] == sha256(flake.read_bytes()).hexdigest()
        assert entry['conditional_outputs']['lib'] == [flake.name]
        (run/'admission_s6w.json').unlink()
        flake.unlink()
        with pytest.raises(ValueError):
            admission.receipt(run)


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
