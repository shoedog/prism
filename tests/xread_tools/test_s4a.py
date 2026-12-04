import json
from pathlib import Path

import pytest

from s2_controls import staging
from s1a_l2_effects import check_rows, load_effects
from fixture_root import fixture_root
from verify_rows import verify

T = Path(__file__).parent


def test_staged_history():
    admitted = json.loads((T/'completed_slices.json').read_text())
    assert ('S4a' in admitted.get('required_before_admission',[])) != ('S4a' in admitted['completed'])
    for stage in ('S2', 'S3a', 'S3b', 'S4a'):
        route = staging(stage)
        assert route['completed'][-1] == stage
        assert route['rows']['W032'] == ('fixed' if stage == 'S4a' else 'main')


def test_w032_historical_and_candidate_obligation():
    root = fixture_root()
    entry = load_effects(root, completed=staging('S4a')['completed'])['W032']
    row, = check_rows([entry['annotation']], {'W032':entry}, published=True)
    case = 'cpp/w32_noexcept_update'
    old = list(map(json.loads, (root/'goldens'/(case+'.edges.jsonl')).read_text().splitlines()))
    source = (root/(case+'.cpp')).read_text()
    assert not verify(row, old, source, True)
    assert verify(row, old, source, False)
    exact = [dict(e, confidence='exact', doubt=None) for e in old
             if e['from']['start_byte']==10 and e['to']['start_byte']==107]
    exact[0].pop('kill_line')
    assert not verify(row, exact, source, False)
    assert verify(row, [], source, False)
    same_line = dict(exact[0], **{'from': dict(exact[0]['from'], start_byte=36, end_byte=37),
                                  'to': dict(exact[0]['to'], start_byte=111, end_byte=112)})
    assert verify(row, [same_line], source, False)
    assert verify(row, [dict(exact[0], confidence='nameonly')], source, False)
    for endpoint, field, value in [('from','start_byte',36), ('from','end_byte',37),
                                   ('to','start_byte',111), ('to','end_byte',112)]:
        wrong = [dict(e, **{endpoint:dict(e[endpoint], **{field:value})}) for e in exact]
        assert verify(row, wrong, source, False), (endpoint, field)


def test_reference_and_manifest_geometry():
    from s4a_samples import PIN, REFERENCE
    ref = json.loads(REFERENCE.read_text())
    assert ref['lock'] == PIN and len(ref['fixture_edges']) == 134
    assert set(ref['profiles']) == {'vitess_java','cockroach_java'}
    assert ref['removals']['guava'] == {'eligible':33761,'unmapped':91694}
    rows = json.loads((T/'s4a/additions.json').read_text())
    allocation = json.loads((T/'slice_allocation.json').read_text())['allocations']
    assert set(rows).isdisjoint(allocation) and 'cpp/w32_noexcept_update@60' in rows
    for ident, (token, state, _) in rows.items():
        case, byte = ident.split('@')
        lang, stem = case.split('/')
        path = T/'s4a'/('contexts.'+lang) if stem=='contexts' else fixture_root()/(case+'.'+lang)
        assert path.read_bytes()[int(byte):int(byte)+len(token)].decode() == token
        assert state in {'absent','present','either','control-absent'}


@pytest.mark.parametrize('lang,rule,family', [('C','evaluation-value','c-value'),('Cpp','evaluation-value','cpp-value'),
                                               ('Cpp','never-evaluated','never-evaluated')])
def test_incremental_trace_keeps_duplicate_identity(lang, rule, family):
    from evidence_population import occurrences
    from test_s1a_fold2 import fixture_trace
    before, after, trace = fixture_trace()
    before['language'] = after['language'] = lang
    trace[0]['removed'][0]['rule'] = rule
    retained, removed = occurrences(before,after,trace,'S4a')
    assert retained['before'] == retained['after'] and removed['after'] is None
    assert removed['family']==family and removed['before']['duplicate']==1
    trace[0]['removed'][0]['rule'] = 'unknown'
    with pytest.raises(ValueError,match='reconciliation'):
        occurrences(before,after,trace,'S4a')
    before['language'] = after['language'] = 'Java'
    with pytest.raises(ValueError,match='foreign'):
        occurrences(before,after,trace,'S4a')


def test_mixed_java_flow_parity_and_zero_l3_changes(tmp_path):
    from evidence_population import s3a_capture_parity
    from run_layers import check_slice_disclosure
    files = [dict(path='a.c',language='C'),dict(path='T.java',language='Java')]
    for side in ('base','candidate'):
        folder = tmp_path/side
        folder.mkdir()
        for name in ('exact-calls.json','scope-edges.jsonl','edges.jsonl','call-stats.json'):
            (folder/name).write_bytes(b'')
        for name, rows in [('owners',files),('owner-table',[dict(id=i,key=f) for i,f in enumerate(files)]),
                           ('flow',[dict(owners=[0,1])])]:
            (folder/(name+'.jsonl')).write_text(''.join(json.dumps(r)+'\n' for r in rows))
    s3a_capture_parity(tmp_path,files,'S4a')
    (tmp_path/'candidate/flow.jsonl').write_bytes(b'')
    with pytest.raises(ValueError,match='flow.jsonl'):
        s3a_capture_parity(tmp_path,files,'S4a')
    for lane in ('guava','vitess_java','cockroach_java','java/x','black','caddy','ripgrep','excalidraw-js','excalidraw-ts'):
        with pytest.raises(ValueError,match='foreign lane'):
            check_slice_disclosure({lane:dict(contract='strict-only',changes=1)},'S4a')


def test_w032_rekeys_only_the_authored_comment(tmp_path):
    from corpus_manifest import digest, sha
    from s3a_samples import REFERENCE
    from s4a_samples import historical_w32
    import shutil
    lane = 'cpp/w32_noexcept_update'
    name = 'w32_noexcept_update.cpp'
    root = fixture_root()
    dest = tmp_path/'captures/l2/sources'/lane/name
    dest.parent.mkdir(parents=True)
    shutil.copyfile(root/(lane+'.cpp'),dest)
    census = json.loads(REFERENCE.read_text())['census']
    previous = census[lane]['merged']
    raw_sha = sha(dest.read_bytes())
    manifests = {'c-census:aggregate':sha(b'c-census-aggregate-v4\nfacts\n\nread\ncontributors\nlost\n')}
    inputs = [[name,raw_sha,'Cpp']]
    scope = digest([inputs,[],manifests,'production-hybrid: src/repo_loader/c_census.rs'])
    key = dict(path=name,sha256=raw_sha,census_digest=[scope,previous[1]],lane=lane)
    path = tmp_path/'captures/l2/observations'/lane/'base/census.json'
    path.parent.mkdir(parents=True)
    path.write_text(json.dumps(dict(inputs=inputs,include_texts=[],input_identity=manifests,digest=previous[1])))
    assert historical_w32(key,census,tmp_path)['census_digest']==previous
    with pytest.raises(ValueError,match='census identity'):
        historical_w32(dict(key,census_digest=['unbound',previous[1]]),census,tmp_path)
    dest.write_bytes(dest.read_bytes().replace(b'o = 2',b'o = 1'))
    with pytest.raises(ValueError,match='source amendment'):
        historical_w32(key,census,tmp_path)
