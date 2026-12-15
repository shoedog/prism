"""Decision-18, adapter identity, overlay custody and exhaustive golden-delta controls."""
import copy
import json
from collections import Counter
from pathlib import Path
import pytest
from corpus_manifest import sha

HERE = Path(__file__).parent


def test_decision18_exact_partition_and_final_denominator():
    from s0b_locks import load_lock, COUNTS
    a = load_lock('slice_allocation.json')['allocations']
    assert Counter(a.values()) == COUNTS and sum(COUNTS.values()) == 249
    assert {k for k,v in a.items() if v == 'S1m'} == {'c/s04_forms@746-750', 'c/t07_forms@1164'}
    assert COUNTS['S1a'] == 76 and COUNTS['S1m'] == 2
    assert 'S1m' in load_lock('completed_slices.json')['completed']
    inventory = json.loads((HERE / 'expected_changes.json').read_text())
    assert {r['key'] for r in inventory['entries'] if r['owning_slice']=='S1m'} == {i for i,v in a.items() if v=='S1m'}


def test_overlay_never_mutates_symlink_target(tmp_path):
    from observer_overlay import put
    original = tmp_path / 'repo'; (original / 'src/ast').mkdir(parents=True)
    (original / 'src/ast/one.rs').write_bytes(b'original')
    (original / 'src/ast/two.rs').write_bytes(b'sibling')
    overlay = tmp_path / 'overlay'; overlay.mkdir()
    (overlay / 'src').symlink_to(original / 'src', target_is_directory=True)
    put(overlay, 'src/ast/one.rs', b'overlay')
    put(overlay, 'src/ast/def_sites/mod.rs', b'new')
    assert (original / 'src/ast/one.rs').read_bytes() == b'original'
    assert not (original / 'src/ast/def_sites').exists()
    assert (overlay / 'src/ast/two.rs').read_bytes() == b'sibling'
    assert (overlay / 'src/ast/one.rs').read_bytes() == b'overlay'
    with pytest.raises(ValueError, match='escapes'):
        put(overlay, '../escaped', b'no')


@pytest.mark.parametrize('raw', [b'absent', b'anchor anchor'])
def test_overlay_refuses_missing_or_ambiguous_anchor(raw):
    from observer_overlay import replace_once
    with pytest.raises(ValueError, match='not unique'):
        replace_once(raw, b'anchor', b'new')


def test_builder_binds_effective_source_and_common_driver(tmp_path, monkeypatch):
    from test_s0f_fold2 import builder, write_artifacts
    from observer_identity import bundle, verify_observers, validate_run
    b, repo, artifacts, calls = builder(tmp_path, monkeypatch)
    (repo / 'src/nested').mkdir(); (repo / 'src/nested/kept.rs').write_bytes(b'kept')
    cargo = write_artifacts(tmp_path / 'cargo', artifacts)
    out = tmp_path / 'build'; b.build(cargo, out, repo)
    binary = out / 'xread_corpus_driver'
    bound = bundle(binary)
    assert bound['inputs']['effective_source_sha256']['src/nested/kept.rs'] == sha(b'kept')
    assert bound['inputs']['effective_source_sha256']['src/repo_loader.rs'] != bound['inputs']['source_sha256']['src/repo_loader.rs']
    assert set(verify_observers(dict(base=binary, candidate=binary, arm=binary))) == {'base','candidate','arm'}
    run = tmp_path / 'run'; run.mkdir()
    receipt = dict(schema=1, build=bound['build'], driver=bound['driver'], contract=bound['contract'])
    (run / 'observer-build.json').write_text(json.dumps(receipt))
    validate_run(run, bound)
    receipt['build'] = 'wrong'; (run / 'observer-build.json').write_text(json.dumps(receipt))
    with pytest.raises(ValueError, match='executed observer'): validate_run(run, bound)
    (out / 'driver-source/corpus_driver.rs').write_bytes(b'wrong code')
    with pytest.raises(ValueError, match='source drift'): bundle(binary)


@pytest.mark.parametrize('fault', ['source', 'dependency'])
def test_builder_refuses_input_mutation_during_compile(tmp_path, monkeypatch, fault):
    from test_s0f_fold2 import builder, write_artifacts
    b, repo, artifacts, calls = builder(tmp_path, monkeypatch)
    compile = b.subprocess.run
    def mutate(argv, **kw):
        compile(argv, **kw)
        target = repo / 'src/lib.rs' if fault == 'source' else Path(artifacts[0]['filenames'][0])
        target.write_bytes(b'changed during compile')
    monkeypatch.setattr(b.subprocess, 'run', mutate)
    cargo = write_artifacts(tmp_path / 'cargo', artifacts)
    out = tmp_path / 'build'
    with pytest.raises(ValueError, match='drift'):
        b.build(cargo, out, repo)
    assert not (out / 'build-outputs.json').exists()


@pytest.mark.parametrize('fault', [None, 'duplicate', 'edge', 'file'])
def test_old_new_parity_keeps_bytes_and_enumerates_files(tmp_path, fault):
    from observer_parity import compare_outputs
    paths = [tmp_path / n for n in ('old','new')]
    for i,p in enumerate(paths):
        p.mkdir()
        (p / 'run.json').write_text(json.dumps(dict(driver=str(i), scope='whole-repository')))
        (p / 'owners.jsonl').write_text('{"path":"a.c","owners":[]}\n')
        (p / 'edges.jsonl').write_text('[]\n')
        (p / 'memory.json').write_text(str(i))
    if fault == 'duplicate': (paths[1] / 'owners.jsonl').write_text('{"path":"a.c","owners":[]}\n'*2)
    if fault == 'file': (paths[1] / 'owners.jsonl').write_text('{"path":"b.c","owners":[]}\n')
    if fault == 'edge': (paths[1] / 'edges.jsonl').write_text('[1]\n')
    result = compare_outputs(*paths)
    assert result['equal'] is (fault is None)
    if fault in ('duplicate','file'): assert result['files']
    if fault == 'edge': assert result['artifacts'][0]['artifact'] == 'edges.jsonl'


def test_alias_migration_is_complete_and_preserves_other_languages():
    root = HERE.parents[1] / 'tests/fixtures/alias_twin_receipt_diff'
    old_raw = (root / 'pre-s1a.jsonl').read_bytes()
    new_raw = (root / 'pre-s2.jsonl').read_bytes()
    assert sha(old_raw) == 'cd04452e74d23f7f53450ad3f29decfbc6cd04f7bd530f191596f5cb6ce4cfde'
    assert sha(new_raw) == '1cba8560c2391c635345c336e6c0c010eba7b20ef40285caec33400da421af47'
    old, new = ({r['file']:r for r in map(json.loads, raw.splitlines())} for raw in (old_raw,new_raw))
    doc = json.loads((HERE / 's1a_alias_attribution.json').read_text())
    assert len(old) == len(new) == 112 and old.keys() == new.keys()
    changed = {k for k in old if old[k] != new[k]}
    assert changed == {r['file'] for r in doc['rows']} and len(changed) == 7
    enc = lambda r: json.dumps(r, sort_keys=True)
    for row in doc['rows']:
        b, a = copy.deepcopy(old[row['file']]), new[row['file']]
        assert row['ids'] and row['source_lines'] and row['consequences']
        for field, delta in row['fields'].items():
            before, after = Counter(map(enc,b.get(field,[]))), Counter(map(enc,a.get(field,[])))
            assert before-after == Counter(map(enc,delta['removed']))
            assert after-before == Counter(map(enc,delta['added']))
        assert set(row['fields']) == {k for k in b.keys() | a.keys() if b.get(k) != a.get(k)}
    old_lines, new_lines = old_raw.splitlines(), new_raw.splitlines()
    assert all(x == y for x,y in zip(old_lines,new_lines) if json.loads(x)['file'] not in changed)


@pytest.mark.parametrize('fault', [None, 'zero-tests', 'missing-ID', 'S1m-admitted'])
def test_completion_requires_native_counts_and_exact_base_red(tmp_path, monkeypatch, fault):
    import admit_s1a as admission
    from s0b_locks import load_lock
    # Synthetic receipt-admission tests; these bytes earn no product verification credit.
    monkeypatch.setattr(admission, 'CHECKS', {'ast':1})
    output = 'test all_assigned_rows_and_s1m_still_red ... ok\ntest result: ok. 1 passed; 0 failed; 0 ignored;\n'
    if fault == 'zero-tests': output = 'test result: ok. 0 passed; 0 failed; 0 ignored;\n'
    (tmp_path / 'ast.stdout').write_text(output)
    ids = {i for i,s in load_lock('slice_allocation.json')['allocations'].items() if s=='S1a'}
    if fault == 'missing-ID': ids.remove(next(iter(ids)))
    if fault == 'S1m-admitted': ids.add('c/t07_forms@1164')
    (tmp_path / 'base-red.stdout').write_text('test all_assigned_rows_and_s1m_still_red ... FAILED\ntest result: FAILED. 0 passed; 1 failed;\n')
    (tmp_path / 'base-red.stderr').write_text('\n'.join(sorted(ids)))
    if fault:
        with pytest.raises(ValueError): admission.native_receipts(tmp_path)
    else: assert len(admission.native_receipts(tmp_path)) == 3
