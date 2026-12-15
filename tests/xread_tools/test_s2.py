import json
from pathlib import Path
import pytest
from evidence_population import occurrences
from test_s1a_fold2 import fixture_trace


def test_incremental_s2_only_accepts_cpp_changes():
    before, after, trace = fixture_trace()
    before['language'] = after['language'] = 'Cpp'
    trace[0]['removed'][0]['rule'] = 'cpp-value'
    rows = occurrences(before, after, trace, product_slice='S2')
    assert rows[1]['family'] == 'cpp-value' and rows[1]['after'] is None
    before['language'] = after['language'] = 'Java'
    with pytest.raises(ValueError):
        occurrences(before, after, trace, product_slice='S2')


def test_s2_compares_c_against_emitted_s1a_state():
    before, after, trace = fixture_trace()
    rows = occurrences(after, after, trace, product_slice='S2')
    assert len(rows) == 1 and rows[0]['before'] == rows[0]['after']
    with pytest.raises(ValueError):
        occurrences(before, after, trace, product_slice='S2')


def test_s2_routes_only_allocated_rows_and_preserves_closed_c():
    from s2_controls import staging
    from s0b_locks import load_lock
    # S2's admission followed S1a/S1m; S3a changed no issue and S3b closed the Java
    # issues, so the pre-S2 issue routes are S3a's historical staging outside C++.
    before = staging('S3a')
    after = staging()
    assert all(after['issues'][i] == 'fixed' for i in after['issues'] if 'CPP' in i)
    assert [after['issues'][i] for i in after['issues'] if 'CPP' in i] == ['fixed']*3
    for ident, route in before['issues'].items():
        if 'CPP' not in ident:
            assert after['issues'][ident] == route
    assert before['rows']['W015'] == after['rows']['W015'] == 'fixed'


def test_s2_closed_c_pins_bind_full_edge_multisets():
    from fixture_root import fixture_root
    from s2_controls import check_c_base
    for case in ('w15_read_before_standalone_update', 's04_forms'):
        edges = list(map(json.loads,(fixture_root()/'goldens-s1a/c'/(case+'.edges.jsonl')).read_text().splitlines()))
        check_c_base('c/'+case, list(reversed(edges)))
        with pytest.raises(ValueError):
            check_c_base('c/'+case, edges + edges[:1])


def test_next_slice_requires_same_contributions_and_each_own_draw():
    import copy
    import s2_samples
    from certify_families import sampling, identity
    rows = []
    for language,family in [('C','c-value'),('Cpp','cpp-value')]:
        for i in range(2):
            key = dict(lane='test',language=language,owner='f')
            span = dict(start=i,end=i+1,duplicate=0)
            rows.append(dict(key=key,family=family,census_incomplete=False,before=span,after=span))
    old = copy.deepcopy(rows)
    old[0]['after'] = None
    new = copy.deepcopy(rows[1:])
    new[1]['after'] = None
    gain = copy.deepcopy(new[2])
    gain.update(family='declaration',before=None,after=dict(start=10,end=11,duplicate=0))
    new.append(gain)
    def lock(rows):
        doc = dict(schema=2,algorithm='sha256-counter-rank-v1',seed=818,rules='rules',
                   rows=rows,eligibility={identity(r):{'labellable':True} for r in rows},sha256='pin')
        return dict(doc,**sampling(doc))
    a,b=lock(old),lock(new)
    assert s2_samples.continuity(a,b)['carried']==3
    b['groups'][0]['sample']=[]
    with pytest.raises(ValueError,match='draw'):
        s2_samples.continuity(a,b)
    new[2]['before']['duplicate']=1
    with pytest.raises(ValueError,match='contribution drift'):
        s2_samples.continuity(a,lock(new))


def test_s2_arm_binds_revision_and_only_replaces_survey_seams(tmp_path,monkeypatch):
    import observer_overlay as overlay
    module,file,survey=('src/data_flow/build/'+n+'.rs' for n in ('mod','file','xread_survey'))
    original=overlay.subprocess.check_output
    def command(argv,**kwargs):
        if argv[1]=='rev-parse':
            return overlay.S2_BASE
        if argv[1]=='status':
            return b''
        return original(argv,**kwargs)
    monkeypatch.setattr(overlay.subprocess,'check_output',command)
    (tmp_path/'scratch').mkdir()
    receipt=overlay.s2_arm(tmp_path,tmp_path/'scratch')
    assert receipt['revision']==overlay.S2_BASE and receipt['survey']==overlay.ARM
    assert receipt['paths']==sorted([module,file,survey])
    assert 'assignment_lvalue_spans_with_census' in (tmp_path/'scratch'/survey).read_text()
    assert 'xread_survey::apply(' in (tmp_path/'scratch'/file).read_text()
    monkeypatch.setattr(overlay.subprocess,'check_output',lambda *a,**kw:'other')
    with pytest.raises(ValueError, match='revision'):
        overlay.s2_arm(tmp_path,tmp_path/'wrong')


def test_d1_receipt_counts_and_refuses_foreign_effects():
    from s2.receipt_diff import delta, prune_delta
    def line(row):
        return json.dumps(row).encode()+b'\n'
    effect={'fn':'f','bytes':[4,5],'path':'o','line':1}
    base=line(dict(file='t.cc',removed_twin_defs=[effect,effect]))
    cand=line(dict(file='t.cc',removed_twin_defs=[]))
    trace=line(dict(file='t.cc',owners=[dict(fn='f',range=[2,20],deltas=['witness'])]))
    assert delta(base,cand,trace)['changed'][0]['fields']['removed_twin_defs'][0]['multiplicity']==2
    with pytest.raises(ValueError, match='trace'):
        delta(base,cand,b'')
    with pytest.raises(ValueError, match='owner'):
        delta(base,cand,trace.replace(b'"f"',b'"g"'))
    with pytest.raises(ValueError, match='owner'):
        delta(base,cand,trace.replace(b'20',b'3'))
    with pytest.raises(ValueError, match='byte-only'):
        delta(base,base.replace(b': ',b':'),b'')
    row={'id':'r','case':'t.cc','def_line':1,'use_line':2,'path':'o'}
    old=line(dict(row=row,before_prune=['f'],after_prune=['f']))
    assert prune_delta(old,old,line(row))['unchanged']==1
    with pytest.raises(ValueError,match='obligation population'):
        prune_delta(old,b'',line(row))


def test_d1_same_name_owners_are_bound_by_bytes():
    from s2.receipt_diff import endpoint_ranges

    owners = [dict(fn='dependent_keep', range=list(bounds), deltas=['t'])
              for bounds in [(457, 639), (479, 639), (700, 799)]]
    endpoint = dict(fn='dependent_keep', bytes=[500, 501], line=19, path='t')
    assert endpoint_ranges(endpoint, owners) == [(457, 639), (479, 639)]
    assert endpoint_ranges(dict(endpoint, bytes=[705, 706]), owners) == [(700, 799)]


def test_d1_attribution_matches_every_golden_change():
    from collections import Counter
    from hashlib import sha256
    from pathlib import Path
    from s2.receipt_diff import indexed

    here = Path(__file__).parent
    fixtures = here.parent / 'fixtures'
    ledger = json.loads((here / 's2_alias_attribution.json').read_bytes())
    receipt = fixtures / 'alias_twin_receipt_diff'
    base = (receipt / 'pre-s2.jsonl').read_bytes()
    candidate = (receipt / 'diff.jsonl').read_bytes()
    assert sha256(base).hexdigest() == ledger['base_sha256']
    assert sha256(candidate).hexdigest() == ledger['candidate_sha256']
    old, new = indexed(base), indexed(candidate)
    assert old.keys() == new.keys()
    expected = {}
    for file in old:
        for field in (old[file].keys() | new[file].keys()) - {'file'}:
            before, after = (Counter(json.dumps(v, sort_keys=True) for v in r.get(field, []))
                             for r in (old[file], new[file]))
            for entry in before.keys() | after.keys():
                if before[entry] != after[entry]:
                    expected[file, field, entry] = (before[entry], after[entry])
    for row in ledger['entries']:
        key = (row['file'], row['field'], json.dumps(row['entry'], sort_keys=True))
        assert expected.pop(key) == (row['before'], row['after'])
        assert row['change'] == ('added' if row['after'] > row['before'] else 'removed')
        assert row['candidate_correct'] and row['explanation'] and row['removed_defs']
        source = (fixtures / row['file']).read_bytes()
        for span in row['removed_defs']:
            start, end = span['bytes']
            assert source[start:end].decode() == span['text']
            assert source[:start].count(b'\n') + 1 == span['line']
            assert span['rule'] == 'cpp-value'
    assert not expected


def test_additional_array_pin_and_imported_f6_sources():
    import hashlib
    from pathlib import Path
    here = Path(__file__).parent
    manifest = json.loads((here/'s2/additions.json').read_bytes())
    pin = manifest['additional_pin']
    witness = (here.parents[1]/'src/ast/def_sites/cpp_tests.rs').read_text()
    assert pin['test'] in witness and pin['source'] in witness
    binding = pin['binding']
    assert pin['source'][binding['start']:binding['end']] == binding['path'] == 'a[]'
    assert pin['source'][pin['use_start']:].startswith('a[0]')
    imports = {f.name: hashlib.sha256(f.read_bytes()).hexdigest() for f in (here/'s2/f6').glob('*.cpp')}
    assert imports == manifest['f6'] and len(imports) == 6
    assert all('f6/'+name in witness for name in imports)


def test_decision20_defers_exact_reference_operands():
    from pathlib import Path
    from s0b_locks import load_lock

    deferred = 'DEFERRED-818-REF'
    expected = {'cpp/s01_expressions@1145', 'cpp/t08_scope@103-104',
                'cpp/w20_reference_binding@62', 'cpp/w21_pointer_reference@61'}
    allocation = load_lock('slice_allocation.json')['allocations']
    assert {k for k, v in allocation.items() if v == deferred} == expected
    assert len(allocation) == 249 and list(allocation.values()).count('S2') == 67
    manifest = load_lock('completed_slices.json')
    assert manifest['deferred'] == {deferred: 4}
    assert deferred not in manifest['completed'] + manifest['required_before_admission']
    inventory = json.loads(Path(__file__).with_name('expected_changes.json').read_bytes())
    assert {r['key'] for r in inventory['entries'] if r['owning_slice'] == deferred} == expected


def test_decision20_keeps_main_routes_and_w020b_fixed():
    from s2_controls import staging
    route = staging()
    assert [route['rows'][r] for r in ('S125', 'W020', 'W021', 'W020B')] == [
        'main', 'main', 'main', 'fixed']
    assert route['spans']['T074'] == route['anchors']['W020'] == 'main'
    assert route['anchors']['W020B'] == 'fixed'


def test_decision20_alias_receipts_restore_reference_operands():
    from collections import Counter
    from pathlib import Path
    from s2.receipt_diff import indexed
    receipts = Path(__file__).parents[1] / 'fixtures/alias_twin_receipt_diff'
    old, new = (indexed((receipts / name).read_bytes()) for name in ('pre-s2.jsonl', 'diff.jsonl'))
    for name in ('01_escapes.cc', 'fold6/f6_ref_ptr_comment.cc', 'fold6/f6_ref_ptr_nocomment.cc'):
        case = 'dfg_prune/cpp/' + name
        assert old[case] == new[case]
    ledger = json.loads(Path(__file__).with_name('s2_alias_attribution.json').read_bytes())
    restored = ledger['fold4_restorations']
    assert Counter(r['field'] for r in restored) == dict(relabeled=7, added_edges=4, removed_edges=4)
    assert len({(r['file'], r['field'], json.dumps(r['entry'], sort_keys=True)) for r in restored}) == 15
    causes = set()
    for r in restored:
        source = (receipts.parent / r['file']).read_bytes()
        operand = r['initializer']
        a, b = operand['bytes']
        causes.add((Path(r['file']).name, a, b))
        assert source[a:b].decode() == operand['text']
        assert source.splitlines()[operand['line'] - 1].decode().strip() == operand['source_line']
        assert r['pre_fold_copies'] + 1 == r['fold4_copies'] == new[r['file']][r['field']].count(r['entry'])
    assert causes == {('01_escapes.cc', 1762, 1763), ('01_escapes.cc', 1947, 1948),
                      ('f6_ref_ptr_comment.cc', 100, 101), ('f6_ref_ptr_nocomment.cc', 95, 96)}
    # The affected statement in this control is the ordinary value copy int t = r.
    case = 'dfg_prune/cpp/fold6/f6_ref_decl_comment.cc'
    assert old[case] != new[case]


def test_decision20_deferred_bucket_cannot_be_admitted_as_a_slice():
    from l2_routing import validate_routing
    from s2_controls import staging
    route = staging()
    route['completed'].append('DEFERRED-818-REF')
    route['rows']['W020'] = route['anchors']['W020'] = 'fixed'
    with pytest.raises(ValueError, match='deferred'):
        validate_routing(route, route['completed'])


def test_config_purge_allowance_is_narrow(tmp_path):
    from pathlib import Path
    import config_allowance as ca
    import corpus_manifest as cm
    import oracle_cache
    assert len(ca.ALLOWANCE) == 22
    assert not any(Path(p).suffix in ('.h', '.hpp', '.hh', '.inc', '.def') for p in ca.ALLOWANCE)
    # the allowance is part of the oracle identity: its module is in the closure and pins the ledger
    assert 'config_allowance.py' in oracle_cache.module_hashes()
    path, expected = sorted(ca.ALLOWANCE.items())[0]
    assert ca.allowed(path, expected) and not ca.allowed(path, '1' * 64)
    other = tmp_path / 'other.txt'
    other.write_bytes(b'drift')
    assert not ca.allowed(str(other), cm.sha(b'drift'))
    body = dict(lane='x', root=str(tmp_path), git_head=None, selection=dict(scope='.'), scope_inventory=['other.txt'],
                files=[], skips=[dict(path='other.txt', sha256=cm.sha(b'drift'),
                                      config=dict(artifacts={path: expected, str(other): '0' * 64}))])
    # an allowed (path, exact hash) is skipped; every other artifact is still checked
    with pytest.raises(ValueError, match='configuration hash mismatch: ' + str(other)):
        cm.verify_lane(dict(body, sha256=cm.digest(body)))
    body['skips'][0]['config']['artifacts'] = {path: expected, str(other): cm.sha(b'drift')}
    cm.verify_lane(dict(body, sha256=cm.digest(body)))


def test_driver_purge_allowance_matches_ledger():
    import re
    here = Path(__file__).resolve().parent
    ledger = json.loads((here/'s2'/'config_purge_allowance.json').read_text())['artifacts']
    src = (here/'corpus_driver.rs').read_text()
    table = src[src.index('const CONFIG_PURGE_ALLOWANCE'):src.index('];', src.index('const CONFIG_PURGE_ALLOWANCE'))]
    pairs = dict(re.findall(r'\("([^"]+)", "([0-9a-f]{64})"\)', table))
    assert pairs == {p: a['sha256'] for p, a in ledger.items()}
    # Applied only to per-file configuration artifacts, after the path/hash pair matches exactly.
    assert src.count('purge_allowed(') == 2
    assert 'if purge_allowed(path, expected.as_str().unwrap()) { continue; }' in src
