import copy
import pytest

from evidence_population import occurrences
from test_s1a_fold2 import fixture_trace


@pytest.mark.parametrize('fault', [None, 'cpp', 'incomplete', 'wrong-rule', 'wrong-version', 'missing-base'])
def test_s1m_incremental_population(fault):
    before, after, trace = fixture_trace()
    t = trace[0]
    t['census_incomplete'] = fault == 'incomplete'
    t['census_reasons'] = []
    t['removed'][0]['rule'] = 'c-pure-macro'
    previous = copy.deepcopy(t['removed'][0])
    previous.update(rule='c-value')
    previous['baseline_id']['emission'] = 3
    t['removed'].append(previous)
    # A prior declared-name gain must reconcile as an existing base contribution.
    t['emitted'][0].update(rule='declaration', disposition='binding-write')
    if fault == 'cpp':
        before['language'] = after['language'] = 'Cpp'
    if fault == 'wrong-rule':
        t['removed'][0]['rule'] = 'never-evaluated'
    if fault == 'wrong-version':
        t['removed'][0]['version'] = 2
    if fault == 'missing-base':
        before['owners'][0]['spans'].pop()
    if fault:
        with pytest.raises(ValueError):
            occurrences(before, after, trace, slice_name='S1m')
    else:
        kept, dropped = occurrences(before, after, trace, slice_name='S1m')
        assert kept['product'] == 'PIN' and kept['before'] == kept['after']
        assert dropped['family'] == 'c-pure-macro' and dropped['after'] is None
        assert dropped['before']['duplicate'] == 1 and dropped['version'] == 1


def test_common_keys_and_replay_overlay_preserve_product_sources(tmp_path, monkeypatch):
    import s1m_observer as o
    from observer_overlay import git_bytes
    from pathlib import Path
    base = tmp_path / 'base'
    for path in (o.CENSUS, o.LOADER, 'src/repo_loader.rs', 'src/call_graph/c.rs',
                 'src/data_flow/build/mod.rs', 'src/data_flow/build/file.rs'):
        dest = base / path
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_bytes(git_bytes(o.BASE, path))
    check = o.subprocess.check_output
    def git(argv, **kw):
        # The candidate is the live checkout, past the pinned pre-slice revision once S1m
        # is committed; only the overlay construction is under test here.
        if argv[1] == 'rev-parse':
            return o.BASE
        if kw.get('cwd') == base:
            return b''
        return check(argv, **kw)
    monkeypatch.setattr(o.subprocess, 'check_output', git)
    generated = []
    for name, repo, arm in [('candidate', o.REPO, False), ('control', base, False), ('arm', base, True)]:
        overlay = tmp_path / name
        overlay.mkdir()
        (overlay / 'src').symlink_to((repo / 'src').resolve(), target_is_directory=True)
        touched = o.sources(repo, overlay, arm)
        assert o.CENSUS not in touched
        assert (overlay / o.CENSUS).read_bytes() == (repo / o.CENSUS).read_bytes()
        assert (o.SURVEY in touched) == arm
        generated.append({p: (overlay / p).read_bytes() for p in touched if '/xread_keys' in p})
        assert b'xread_manifests' in (overlay / o.LOADER).read_bytes()
        if arm:
            assert b'assignment_lvalue_spans_with_census' in (overlay / o.SURVEY).read_bytes()
            assert b'xread_survey::apply' in (overlay / 'src/data_flow/build/file.rs').read_bytes()
    assert generated[0] == generated[1] == generated[2] and len(generated[0]) == 5
    driver = o.driver((Path(__file__).with_name('corpus_driver.rs')).read_bytes())
    assert b'native-census.json' in driver and b'inventory(p,&census)' in driver
    with pytest.raises(ValueError):
        o.driver(b'unknown driver')


def test_s1m_l2_preserves_decision19_owner_with_previously_removed_rhs():
    from s1a_l2_effects import check_removals
    entry = dict(annotation=dict(id='w', case='w', owner='f', path='o'), source_sha256='hash',rhs_removal_bytes=[12])
    f = dict(path='w.c',sha256='hash',owners=[dict(owner=['fn',0,40,'f'],root=False,spans=[])])
    doc = dict(files=[f])
    check_removals(entry, doc, doc, already_fixed=True)
    for offset in (12, 20):
        changed = copy.deepcopy(doc)
        changed['files'][0]['owners'][0]['spans'].append(dict(start=offset,end=offset+1,path='o',text='o',line=1))
        with pytest.raises(ValueError):
            check_removals(entry, changed, doc, already_fixed=True)
        with pytest.raises(ValueError):
            check_removals(entry, doc, changed, already_fixed=True)


@pytest.mark.parametrize('fault', [None, 'owner', 'census', 'gain', 'family'])
def test_lock_transition_preserves_the_previous_after_multiset(tmp_path,fault):
    import json
    from corpus_manifest import digest
    from s1m_transition import reconcile
    before, _, _ = fixture_trace()
    span = before['owners'][0]['spans'][0]
    key = {k:v for k,v in before.items() if k not in ('owners','status')}
    key.update(owner=before['owners'][0]['owner'], census_digest=['old','v3'])
    def lock(file, row):
        data = dict(rows=[row])
        data['sha256'] = digest(data)
        file.write_text(json.dumps(data))
        return data['sha256']
    prior = tmp_path/'old'
    current = tmp_path/'new'
    receipt = tmp_path/'base/native-census.json'
    receipt.parent.mkdir()
    receipt.write_text(json.dumps(dict(common_key=['common','v4'], native_key=key['census_digest'])))
    prior_sha=lock(prior,dict(key=key, before=None, after=span))
    new_key=dict(key,census_digest=['common','v4'])
    if fault=='owner': new_key['owner']=['fn',0,40,'other']
    if fault=='census': new_key['census_digest']=['wrong','v4']
    new_sha=lock(current,dict(key=new_key,before=None if fault=='gain' else span,after=None,
                              census_incomplete=False,family='c-value' if fault=='family' else 'c-pure-macro'))
    args=(prior,current,dict(lanes={'lane':dict(capture=str(tmp_path))}),
          dict(reference_sha256=prior_sha,candidate_sha256=new_sha,accepted=False,errors=['population differs']),
          prior_sha,new_sha,tmp_path/'transition.json')
    if fault:
        with pytest.raises(ValueError): reconcile(*args)
    else:
        reconcile(*args)
        result=json.loads(args[-1].read_text())
        assert result['accepted'] and result['counts']==dict(prior_after=1,current_before=1,macro_removals=1)


def test_relocated_configuration_matches_fold7_fixture_key(tmp_path):
    from s1m_transition import fixture_configs
    lane = 'c/s04_forms'
    key, historical = fixture_configs(lane, tmp_path/'observations'/lane)
    assert historical == '5e86f0ab9085fada495cfb6946dc4e2b89311adc7ee9992281089bdd2134d680'
    assert key != historical
    with pytest.raises(ValueError):
        fixture_configs(lane, tmp_path/'other'/lane)


def test_transition_refuses_changed_eligibility_for_identical_id(tmp_path):
    import json
    from s1m_transition import comparison_header
    path = tmp_path/'comparison.json'
    doc = dict(errors=['population differs'], moved=[dict(before=None, after={'labellable': True})])
    path.write_text(json.dumps(doc))
    assert comparison_header(path) == dict(errors=['population differs'])
    doc['moved'][0]['before'] = {'labellable': False}
    path.write_text(json.dumps(doc))
    with pytest.raises(ValueError, match='eligibility'):
        comparison_header(path)
