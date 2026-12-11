"""S5 staging, complete RED receipts, and gain-only corpus attribution."""
from collections import Counter
from copy import deepcopy
import json
from pathlib import Path
import subprocess

import pytest

from s5.check_witnesses import inventory
from s2_controls import staging
from test_s1a_fold2 import fixture_trace

HERE = Path(__file__).parent


def test_s5_manifests_cover_the_amended_dispatch():
    keys = inventory()
    states = {k[0]: v for k,v in keys.items()}
    assert len(states) == 97
    assert states["cpp/updates@1009"] == states["cpp/updates@2222"] == "unchanged"
    assert states["c/updates@3424"] == states["c/updates@3545"] == "gain"
    assert states["java/Paren@64"] == "absent" and states["c/paren@35"] == "grammar"
    assert Counter(states.values()) == {"present":10,"absent":39,"unchanged":3,"gain":44,"grammar":1}
    for k in keys:
        assert (k[0], "Manual" if k[1] == "Query" else "Query", k[2]) in keys


@pytest.mark.parametrize("available,rejected", [
    (False, ""), (True, ""), (True, "javac"), (False, "clang"), (False, "clang++"),
])
def test_s5_compiler_stage_keeps_available_compilers_strict(available, rejected):
    # Exercise the actual stage in isolation from the controller's host paths.
    script = (HERE / "s5/controller.sh").read_text()
    body = script.split("\ncompiler)\n", 1)[1].split("\n    ;;", 1)[0]
    stubs = """
set -eu
S=witnesses
TMPDIR=classes
javac() { [[ $# == 1 && "$1" == -version && "$available" == yes ]]; }
run() {
    echo "compile $1"
    [[ "$1" != "$rejected" ]] && [[ "$1" != javac || "$available" == yes ]]
}
"""
    run = subprocess.run(["bash", "-c", 'available=$1; rejected=$2\n' + stubs + body,
                          "compiler-stage", "yes" if available else "no", rejected],
                         capture_output=True, text=True)
    assert run.returncode == int(bool(rejected)), (run.stdout, run.stderr)
    assert run.stdout.splitlines()[:2] == ["compile clang", "compile clang++"]
    assert ("compile javac" in run.stdout) == available
    assert ("javac unavailable" in run.stdout) == (not available)


def test_s5_staging_changes_exactly_six_edge_rows():
    old, new = staging("S4b"), staging("S5")
    expected = {"S025","T017","T048","W038","T091","T064"}
    assert {r for r in old["rows"] if old["rows"][r] != new["rows"][r]} == expected
    assert all(old["rows"][r] == "main" and new["rows"][r] == "fixed" for r in expected)
    assert Counter(new["rows"].values()) == {"fixed":193,"main":142}
    assert old["rows"]["S027"] == new["rows"]["S027"]
    completed = json.loads((HERE / "completed_slices.json").read_bytes())
    assert ("S5" in completed["completed"]) != ("S5" in completed["required_before_admission"])


@pytest.mark.parametrize("lang", ["C", "Cpp", "Java"])
@pytest.mark.parametrize("fault", [None, "removed", "existing duplicate", "emitter", "family",
                                   "version", "disposition", "foreign language"])
def test_s5_trace_reconciles_only_new_plain_updates(lang, fault):
    from evidence_population import occurrences
    _, before, trace = fixture_trace()
    before["language"] = lang
    after = deepcopy(before)
    gain = dict(start=22, end=23, path="i", line=2)
    after["owners"][0]["spans"].append(gain)
    rec = dict(span=gain, baseline_id=dict(owner=[0,40], capture=[22,25], discovery=0, emission=0,
                                           emitter=lang.lower()+".update-operand"),
               rule="plain-update", version=1, disposition="binding-write")
    trace[0]["emitted"].append(rec)
    # Historical removals are still present in the candidate's observation.
    if fault == "removed":
        before["owners"][0]["spans"].append(dict(start=20, end=21, path="p", line=2))
    elif fault == "existing duplicate":
        gain.update(before["owners"][0]["spans"][0])
    elif fault == "emitter":
        rec["baseline_id"]["emitter"] = "java.declared-name"
    elif fault == "family":
        rec["rule"] = "declaration"
    elif fault in ("version","disposition"):
        rec[fault] = 2 if fault == "version" else "unresolved-evaluation"
    elif fault == "foreign language":
        before["language"] = after["language"] = "Python"
    if fault:
        with pytest.raises(ValueError):
            occurrences(before, after, trace, "S5")
    else:
        kept, added = occurrences(before, after, trace, "S5")
        assert kept["before"] == kept["after"]
        assert added["before"] is None and added["after"]["path"] == "i"
        assert added["family"] == "plain-update" and added["product"] == "Resolved"


@pytest.mark.parametrize("lang,disposition,rule,suppressed,refusal,allowed", [
    ("Java","BindingWrite","J-07",True,None,True),
    ("Java","Unsupported","X-UNRECOGNISED",False,None,False),
    ("C","BindingWrite","C-02",True,None,True),
    ("C","BindingWrite","C-02",False,"target-address-taken",True),
    ("Cpp","Unsupported","C-02",False,None,True),
    ("Cpp","BindingWrite","C-02",False,None,False),
    ("Cpp","StorageWrite","C-02",False,None,False),
])
def test_s5_profile_attributes_each_twin(lang, disposition, rule, suppressed, refusal, allowed):
    from s5_profile import alias_changes
    path, owner = "f", (2,90,"m")
    alias = {"start":22,"end":23,"path":"u","target":"o","line":4,"rule":rule,
             "disposition":disposition,"suppressed":suppressed,"refusal":refusal}
    before = [*owner, {"raw":[["u","o"]],"resolved":{"u":"o"},"decisions":[]}]
    after = deepcopy(before)
    after[3]["decisions"].append(alias)
    added = {(path,owner,22,23,"u")}
    if allowed:
        result = alias_changes("lane",lang,path,before,after,added)
        assert len(result) == 1
        got = result[0]
        assert [got[k] for k in ("lane","file","line","disposition","rule","twin")] == [
            "lane",path,4,disposition,rule,not suppressed]
    else:
        with pytest.raises(ValueError):
            alias_changes("lane",lang,path,before,after,added)
    with pytest.raises(ValueError):
        alias_changes("lane",lang,path,before,after,set())


def test_red_reader_rejects_missing_owner_and_a_later_uninitialized_name(tmp_path):
    """Synthetic harness checks. No row here is a native verification receipt."""
    import re
    from s5.check_witnesses import RED_LIB, check

    rows = inventory()
    arms = {"base": [], "candidate": []}
    for key, state in rows.items():
        ident, route, owner = key
        for side, target in arms.items():
            gained = side == "candidate" and state == "gain"
            target.append({"id":ident, "route":route, "owner":owner, "paren":False,
                           "gains":int(gained), "exact":int(gained or state == "present"),
                           "valid":gained, "ok":state != "gain" or gained,
                           "previous":[], "removed":"[]"})
    def write(side):
        filename, summary = (("base-red.txt","2 passed; 2 failed") if side == "base"
                             else ("candidate-witnesses.txt","4 passed; 0 failed"))
        (tmp_path / filename).write_text("\n".join("S5ROW "+json.dumps(r) for r in arms[side])
                                         +"\n"+summary)
    write("base")
    write("candidate")
    count = len(re.findall(r"^fn xread_s5_\w+\(", (HERE.parents[1] /
                    "src/ast/def_sites/updates_tests.rs").read_text(), re.M))
    (tmp_path/"base-lib-red.txt").write_text("\n".join("    tests::xread_s5_"+name for name in RED_LIB)
                                           +f"\n{count-len(RED_LIB)} passed; {len(RED_LIB)} failed")
    assert len(check(tmp_path, candidate=True)) == sum(state=="gain" for state in rows.values())
    target = next(r for r in arms["candidate"] if r["id"]=="c/updates@1524")
    target.update(exact=1, gains=1, valid=True, ok=False)
    write("candidate")
    with pytest.raises(ValueError, match="c/updates@1524"):
        check(tmp_path, candidate=True)
    target.update(exact=0, gains=0, valid=False, ok=True)
    arms["candidate"].remove(target)
    write("candidate")
    with pytest.raises(ValueError, match="candidate ownership"):
        check(tmp_path, candidate=True)


@pytest.mark.parametrize('fault',[None,'killer','foreign target','removed','use as origin','wrong owner'])
def test_s5_signed_edge_profile(fault):
    from s5_profile import reconcile_edges
    owner = ['function_definition',0,90,'f']
    key = dict(path='f.c',owner=owner)
    def var(byte,line,access):
        return dict(Variable=dict(start_byte=byte,end_byte=byte+1,line=line,access=access,
                                  path=dict(base='o',fields=[])))
    def edge(byte,line,label):
        return dict(owners=[key,key],from_node=var(byte,line,'Def'),to_node=var(70,8,'Use'),label=label)
    prior = edge(2,1,'Exact')
    killed = edge(2,1,dict(NameOnly=dict(Killed=dict(kill_line=3))))
    new = edge(22,3,'Exact')
    if fault == 'killer': killed['label']['NameOnly']['Killed']['kill_line'] += 1
    if fault == 'foreign target': new['from_node']['Variable']['path']['base'] = 'x'
    if fault == 'use as origin': new['from_node']['Variable']['access'] = 'Use'
    if fault == 'wrong owner': new['owners'] = [dict(key,owner=['function_definition',0,91,'g']),key]
    signed = [dict(before=prior,after=None),dict(before=None,after=killed),dict(before=None,after=new)]
    if fault == 'removed': signed.pop(1)
    sites = {('f.c',tuple(owner),22,23,'o'):3}
    if fault:
        with pytest.raises(ValueError):
            reconcile_edges(lambda: iter(signed), sites)
    else:
        assert reconcile_edges(lambda: iter(signed), sites) == dict(exact_to_killed=1,new_edges_out_of_gain=1)


@pytest.mark.parametrize('fault', ['S027 use', 'single origin', 'moved Killed(999)'])
def test_s5_spurious_relabels(fault):
    from s5_profile import reconcile_edges

    file = 's03_writes.c'
    key = dict(path=file, owner=['function_definition', 369, 592, 's027'])
    def var(access, line, start, end):
        return dict(Variable=dict(file=file, function='s027', function_start_line=14,
                                  path=dict(base='p', fields=[]), access=access, line=line,
                                  start_byte=start, end_byte=end))
    before = dict(owners=[key, key], from_node=var('Def', 15, 431, 432),
                  to_node=var('Use', 16, 457, 457), label='Exact')
    after = dict(before, label={'NameOnly': 'SameLine'})
    start, line = 477, 16
    if fault == 'single origin':
        start, line = 431, 15
    if fault == 'moved Killed(999)':
        start, line = 434, 15
        after.update(from_node=var('Def', line, start, start+1),
                     label={'NameOnly': {'Killed': {'kill_line': 999}}})
    sites = {(file, tuple(key['owner']), start, start+1, 'p'): line}
    signed = [dict(before=before, after=None), dict(before=None, after=after)]
    with pytest.raises(ValueError, match='unexplained graph relabel'):
        reconcile_edges(lambda: iter(signed), sites)


@pytest.mark.parametrize('case', ['real pair', 'moved Exact', 'collapsed use', 'uncollapsed move',
                                  'moved CfgIncomplete', 'Killed to SameLine'])
def test_s5_redis_test_threads_pair(case):
    from s5_profile import encoded, new_collapses, reconcile_edges

    file = 'deps/jemalloc/msvc/test_threads/test_threads.cpp'
    owner = ['function_definition', 368, 3205, 'test_threads']
    key = dict(path=file, owner=owner, lane='redis', language='Cpp',
               sha256='32cb44dfdc9bf8758a11f4c52e9f421e82ed5094956af399983b61a9c1bf5790',
               config='422f3613a75c0142bb0809f81be0f9db95e82564da84727f5c1819e0d684621f',
               grammar='cefa4f1b0a99569e397aa93d0e764a20c7a43bd6f7ee88b000d33b3d5e90a410',
               census_scope='production-full-repository',
               census_digest=['bf69cb019f06065c550100b07c2295d82b6684f947b80765f3bfce72b33628cd',
                              '9c5610db7da0e8b218ce1b8de140b07ad17e583b9643b6896bc0df120358a182'])
    def var(access, line, start, end):
        return dict(Variable=dict(file=file, function=owner[3], function_start_line=20,
                                  path=dict(base='i', fields=[]), access=access, line=line,
                                  start_byte=start, end_byte=end))
    old_def = (owner[3], 20, 48, 1639, 1640, 'i')
    gain = (owner[3], 20, 48, 1662, 1663, 'i')
    old_defs, new_defs, gains = [old_def], [old_def, gain], [gain]
    if case in ('uncollapsed move', 'collapsed use'):
        new_defs.remove(old_def)
    if case == 'collapsed use':
        old_defs.append((owner[3], 20, 40, 1300, 1301, 'i'))
        gains.append((owner[3], 20, 40, 1305, 1306, 'i'))
        new_defs.extend([old_defs[-1], gains[-1]])
    groups = new_collapses([dict(owner=owner, line=20)], old_defs, new_defs, gains)
    collapsed = {(encoded(key), line, name) for line, name in groups[tuple(owner)]}
    before = dict(owners=[key, key], from_node=var('Def', 48, 1639, 1640),
                  to_node=var('Use', 40, 1312, 1312), label='Exact')
    after = dict(before, label={'NameOnly': 'SameLine'})
    if case in ('moved Exact', 'collapsed use', 'uncollapsed move', 'moved CfgIncomplete'):
        after.update(from_node=var('Def', 48, 1662, 1663), label='Exact')
    if case == 'moved CfgIncomplete':
        before['label'] = after['label'] = {'NameOnly': 'CfgIncomplete'}
    if case == 'Killed to SameLine':
        before['label'] = {'NameOnly': {'Killed': {'kill_line': 49}}}
    signed = [dict(before=before, after=None), dict(before=None, after=after)]
    sites = {(file, tuple(owner), a, b, n): line for _, _, line, a, b, n in gains}
    if case in ('moved Exact', 'collapsed use', 'Killed to SameLine'):
        with pytest.raises(ValueError, match='unexplained graph relabel'):
            reconcile_edges(lambda: iter(signed), sites, collapsed=collapsed)
    else:
        category = 'same_line_relabel' if case == 'real pair' else 'same_line_gain_definition'
        assert reconcile_edges(lambda: iter(signed), sites, collapsed=collapsed)[category] == 1


@pytest.mark.parametrize('enabled,expected', [(True, 0), (False, None)])
def test_macro_counts_distinguish_empty_from_archived_capture(tmp_path, monkeypatch, enabled, expected):
    import s5_profile as p
    lane, _, _, _ = profile_capture(tmp_path, monkeypatch)
    if enabled:
        (tmp_path/'captures'/lane/lane/'candidate.stderr').write_text(f'#S5-MACRO-CENSUS {lane}\n')
    assert p.profile(tmp_path, lane)['macro_shape_count'] == expected


def test_s5_campaign_macro_counts(tmp_path, capsys):
    import s5_profile as p
    for i, lane in enumerate(p.LANES):
        (tmp_path/f'profile-{lane}.json').write_text(json.dumps(dict(lane=lane, macro_shape_count=i)))
    p.main([str(tmp_path), 'macro-counts'])
    report = json.loads(capsys.readouterr().out)
    assert report == dict(by_lane={lane: i for i, lane in enumerate(p.LANES)}, total_lane_sites=28)
    (tmp_path/'profile-guava.json').write_text(json.dumps(dict(lane='guava', macro_shape_count=None)))
    with pytest.raises(ValueError, match='guava'):
        p.main([str(tmp_path), 'macro-counts'])


def test_s5_phase_counts_and_capacity(tmp_path):
    from s5_profile import capacity, trace_counts
    path = tmp_path/'candidate.stderr'
    path.write_text('unrelated\n#1057 {"path":"f","owner":[5,9]}\n'*2)
    assert trace_counts(path, 'redis', set()) == ([('f',5,9)], None)
    owner = ('function_definition',5,9,'f')
    rd = dict(without_cfg_function_keys=[['f',1]],fallback_capped_function_counts=[[['f',1,5],7]])
    assert capacity(rd,owner,1) == dict(rd='without CFG',dfg_fallback_functions_capped=1,
                                        dfg_fallback_edges_capped=7)
    assert capacity(rd,('function_definition',6,9,'f'),1)['dfg_fallback_edges_capped'] == 0


@pytest.mark.parametrize('case,byte',[('c/s03_writes',477),('c/t06_span',199),('c/t07_forms',282)])
def test_s5_unmarked_fixture_compiler_proof(case,byte,tmp_path):
    from corpus_manifest import sha
    import fixture_oracle
    from fixture_root import fixture_root
    from s5_fixture_oracle import inspect
    root = fixture_root()
    file = dict(frozen_l1_fixture=case,path=case+'.c',sha256=sha((root/(case+'.c')).read_bytes()))
    legacy = fixture_oracle.inspect(dict(root=root),file,True)
    current = fixture_oracle.inspect(dict(root=root),dict(file,s5_fixture_update=True),True)
    assert current['mapped'] == [*legacy['mapped'],(byte,byte+1)]
    assert current['labels'][:-1] == legacy['labels']
    row = current['labels'][-1]
    assert row['role'] == 'update-nested-init' and row['label'] == 'WRITE'
    assert row['evidence']['cursors'][-2:] == (('UnaryOperator',byte,byte+3),('DeclRefExpr',byte,byte+1))
    changed = tmp_path/'changed.c'
    changed.write_bytes((root/file['path']).read_bytes().replace(b'++',b'--'))
    with pytest.raises(ValueError,match='compiler input'):
        inspect(changed,case)


def profile_capture(tmp_path,monkeypatch,refused_shape=None,observed='later declarator'):
    import s5_profile as p
    lane, file = 'redis','f.c'
    run = tmp_path/'replays'/lane
    ev = tmp_path/'evidence'/lane
    ev.mkdir(parents=True)
    (ev/'certificates.json').write_text('{}')
    (ev/'attributions.json').write_text('[]')
    (tmp_path/'lock.sha256').write_text('a'*64)
    (ev/'replay.json').write_text(json.dumps(dict(lane=lane,certificates_sha256=p.file_hash(ev/'certificates.json'),
                                                   attributions_sha256=p.file_hash(ev/'attributions.json'))))
    root,owner = ['translation_unit',0,80,None],['function_definition',0,79,'f']
    evidence = dict(refused_shape=refused_shape) if refused_shape else dict(role='update-nested-init')
    gains = {(file,tuple(o),22,23,'u'):dict(line=3,**evidence) for o in (root,owner)}
    # This fixture tests the capture and replay joins. Reader custody has independent tests.
    monkeypatch.setattr(p.decision,'check_header',lambda *a:None)
    monkeypatch.setattr(p,'profile_gains',lambda *a:gains)
    alias = dict(start=22,end=23,path='u',target='o',line=3,rule='C-02',disposition='BindingWrite',suppressed=True)
    for side in ('base','candidate','arm'):
        path = run/side
        path.mkdir(parents=True)
        owners = [dict(owner=root,line=1,aliases=None,gains=[]),dict(owner=owner,line=1,gains=[],
            aliases=dict(raw=[['u','o',2]],resolved={'u':'o'},decisions=[]))]
        if side == 'candidate':
            for member in owners: member['gains'] = [[22,23,'u',observed]]
            owners[1]['aliases']['decisions'].append(alias)
        obs = dict(path=file,sha256='sha',language='C',owners=owners,rd=dict(functions_over_cap=0),
                   defs=[] if side == 'base' else [['f',1,3,22,23,'u']])
        (path/'s5-profile.jsonl').write_text(json.dumps(obs)+'\n')
        (path/'owners.jsonl').write_text(json.dumps(obs)+'\n')
        for name in ('exact-calls.json','family-exact-calls.json','flow.jsonl','owner-table.jsonl'):
            (path/name).touch()
    stderr = tmp_path/'captures'/lane/lane/'candidate.stderr'
    stderr.parent.mkdir(parents=True)
    stderr.touch()
    return lane, file, owner, run


@pytest.mark.parametrize('case', ['origin collapse', 'moved collapse', 'duplicate byte', 'wrong config'])
def test_s5_recorded_origin_collapse(tmp_path, monkeypatch, case):
    import s5_profile as p
    lane, file, owner, run = profile_capture(tmp_path, monkeypatch)
    key = dict(path=file, owner=owner, lane=lane, sha256='sha', config='cfg')
    (run/'candidate/owner-table.jsonl').write_text(json.dumps(dict(id=0, key=key))+'\n')
    prior = 22 if case == 'duplicate byte' else 12
    for side in ('base', 'candidate', 'arm'):
        capture = run/side/'s5-profile.jsonl'
        doc = json.loads(capture.read_bytes())
        doc['defs'].append(['f', 1, 3, prior, prior+1, 'u'])
        capture.write_text(json.dumps(doc)+'\n')
    signed_key = dict(key, config='other') if case == 'wrong config' else key
    var = dict(file=file, function='f', function_start_line=1, path=dict(base='u', fields=[]))
    def origin(byte):
        return dict(Variable=dict(var, access='Def', line=3, start_byte=byte, end_byte=byte+1))
    edge = dict(owners=[signed_key, signed_key], to_node=dict(Variable=dict(
        var, access='Use', line=5, start_byte=57, end_byte=57)))
    before = dict(edge, from_node=origin(prior), label='Exact')
    after = dict(edge, from_node=origin(22 if case == 'moved collapse' else prior),
                 label={'NameOnly': 'SameLine'})
    evidence = tmp_path/'evidence'/lane
    changes = evidence/'attributions.json'
    changes.write_text(json.dumps([dict(before=before, after=None), dict(before=None, after=after)]))
    replay = evidence/'replay.json'
    replay.write_text(json.dumps(dict(json.loads(replay.read_bytes()), attributions_sha256=p.file_hash(changes))))
    if case in ('duplicate byte', 'wrong config'):
        with pytest.raises(ValueError, match='unexplained graph relabel'):
            p.profile(tmp_path, lane)
    else:
        category = 'same_line_gain_definition' if case == 'moved collapse' else 'same_line_relabel'
        assert p.profile(tmp_path, lane)['edges'][category] == 1


@pytest.mark.parametrize('refused_shape,observed', [
    (None, 'later declarator'), ('masked-first-declarator', 'masked first declarator'),
    ('r5-lambda-for-update', 'nested body'), ('r5-lambda-for-update', 'later declarator')])
def test_s5_profile_reconciles_all_four_outputs(tmp_path,monkeypatch,refused_shape,observed):
    import s5_profile as p
    lane, file, owner, run = profile_capture(tmp_path,monkeypatch,refused_shape,observed)
    if refused_shape and observed == 'later declarator':
        with pytest.raises(ValueError,match='profile shape'):
            p.profile(tmp_path,lane)
        return
    stderr = tmp_path/'captures'/lane/lane/'candidate.stderr'
    event = dict(path=file, start=22, end=23, name='u', macro='SIZE')
    # The whole-repository navigation build can also trace a file outside the lane.
    events = [event, event, dict(event, path='foreign/file.c')]
    stderr.write_text(f'#S5-MACRO-CENSUS {lane}\n' + ''.join(
        '#1071 '+json.dumps(row)+'\n' for row in events))
    report = p.profile(tmp_path,lane)
    assert report['macro_shape_count'] == 1
    assert (report['distinct_sites'],report['owner_contributions']) == (1,2)
    assert report['certified_sites'] == int(refused_shape is None)
    assert report['added_by_shape'] == ({} if refused_shape else {observed:2})
    assert report['added_by_oracle_role'] == ({} if refused_shape else {'update-nested-init':2})
    assert report['oracle_refused'] == ([dict(path=file,line=3,start=22,end=23,name='u',shape=refused_shape,
                                               disposition='oracle-refused (decision 33)')] if refused_shape else [])
    assert report['graph_definitions']['added'] == 1 and report['edges']['exact_to_killed'] == 0
    assert report['alias_decisions'][0]['target_defs_at_span'] == report['alias_decisions'][0]['target_edges_at_span'] == 0
    assert len(report['gaining_owner_capacity']) == 1 and report['phase_1057_count'] == 0
    (run/'arm/s5-profile.jsonl').write_text((run/'base/s5-profile.jsonl').read_text())
    with pytest.raises(ValueError,match='causal arm'):
        p.profile(tmp_path,lane)


@pytest.mark.parametrize('case', ['multiple', 'zero', 'unpaired', 'existing'])
def test_s5_collect_unexplained(tmp_path, monkeypatch, capsys, case):
    import s5_profile as p
    lane, file, owner, _ = profile_capture(tmp_path, monkeypatch)
    key = dict(path=file, owner=owner)
    signed = []
    for name, copies in [('u', 2), ('v', 1)]:
        var = dict(file=file, function='f', function_start_line=1, path=dict(base=name, fields=[]))
        before = dict(owners=[key, key], label='Exact',
                      from_node=dict(Variable=dict(var, access='Def', line=2, start_byte=10, end_byte=11)),
                      to_node=dict(Variable=dict(var, access='Use', line=6, start_byte=55, end_byte=55)))
        after = deepcopy(before)
        after['label'] = {'NameOnly': {'Killed': {'kill_line': 4}}}
        if name == 'v':
            after['from_node']['Variable'].update(start_byte=12, end_byte=13)
        signed.extend([dict(before=before, after=None), dict(before=None, after=after)] * copies)
    if case == 'zero':
        signed.clear()
    if case == 'unpaired':
        signed.pop()
    evidence = tmp_path/'evidence'/lane
    causes = evidence/'attributions.json'
    causes.write_text(json.dumps(signed))
    replay = evidence/'replay.json'
    replay.write_text(json.dumps(dict(json.loads(replay.read_text()), attributions_sha256=p.file_hash(causes))))

    out = tmp_path/'diagnostic.jsonl'
    args = [str(tmp_path), lane, '--collect-unexplained', str(out)]
    if case == 'existing':
        out.write_text('prior\n')
        with pytest.raises(FileExistsError):
            p.main(args)
        assert out.read_text() == 'prior\n'
    elif case == 'unpaired':
        with pytest.raises(ValueError, match='unexplained signed edge'):
            p.main(args)
        assert not out.exists()
    else:
        p.main(args)
        report = json.loads(capsys.readouterr().out)
        records = [json.loads(line) for line in out.read_text().splitlines()]
        assert report['edges'].get('unexplained', 0) == (3 if case == 'multiple' else 0)
        assert len(records) == (2 if case == 'multiple' else 0)
        for row in records:
            assert (row['lane'], row['file'], row['owner'], row['function']) == (lane, file, owner, 'f')
            assert row['old_label'] == 'Exact' and row['new_label'] == after['label']
            assert (row['from_before']['Variable']['start_byte'], row['to']['Variable']['line']) == (10, 6)
            assert row['to']['Variable']['end_byte'] == 55
        if records:
            u, v = sorted(records, key=lambda row: row['path'])
            assert [u['path'], v['path']] == ['u', 'v']
            assert [u['count'], v['count']] == [2, 1]
            assert [(s['start_byte'],s['end_byte'],s['line']) for s in u['gain_sites']] == [(22,23,3)]
            assert v['gain_sites'] == [] and v['from_after']['Variable']['start_byte'] == 12
            with pytest.raises(ValueError, match='unexplained graph relabel'):
                p.main([str(tmp_path), lane])
    assert not (tmp_path/f'profile-{lane}.json').exists()


@pytest.mark.parametrize('fault',[None,'role','basis','line','helper'])
def test_s5_java_gain_needs_strict_update_evidence(fault):
    from certify_families import identity
    from s3a.oracle_refused_gains import certified_gain
    from test_s3a_disclosure import positive_fields
    row = dict(key=dict(path='T.java',sha256='a'*64,config='config',language='Java'),
               before=None,after=dict(start=12,end=13,path='x',line=2,duplicate=0),
               family='plain-update',emitter='java.update-operand',disposition='certified',product='Resolved')
    row['certificate_id'] = identity(row)
    positive_fields(row)
    label, = row['oracle']['labels']
    label.update(role='update-nested-init',basis='java-rule:update-operand')
    if fault in ('basis','role','line'): label[fault] = 'wrong'
    if fault == 'helper': row['oracle']['oracle_binary'] = 'foreign'
    assert bool(certified_gain(row)) is (fault is None)
