"""Independent D1 membership and frozen-lock regressions (no private evidence needed)."""
import hashlib
import json
import sys

import pytest
from pathlib import Path

import inventory_expectations as inventory

LOCK_PATH = Path(__file__).with_name('expected_changes.json')
ALIAS = 'src/data_flow/build/alias_occurrence/'
D1 = {
    (ALIAS + 'c_family_tests.rs', 'x_read_forms_are_unsupported'),
    (ALIAS + 'c_family_tests.rs', 'oracle_pinned_cases_c'),
    (ALIAS + 'c_family_effect_tests.rs', 'c_unsupported_forms_keep_their_twin'),
    (ALIAS + 'java_tests.rs', 'read_positions_are_never_binding_writes'),
    (ALIAS + 'java_tests.rs', 'oracle_pinned_cases_j'),
    (ALIAS + 'receipt_diff_tests.rs', 'the_alias_twin_receipt_diff_over_the_fixture_tree_matches_the_golden'),
    ('src/data_flow/build/c_prune_tests.rs', 'c_prune_matrix'),
    ('src/data_flow/build/cpp_prune_tests.rs', 'cpp_prune_matrix'),
    ('tests/algo/taxonomy/taint_sink_rules_hybrid_other_test.rs', 'hybrid_other_matrix'),
    *{('tests/ast/xread_positions_test.rs', name) for name in (
        'xread_positions_main_span_state',
        'xread_positions_policy_and_verdict_counts',
        'xread_positions_quarantine_is_the_undecided_set',
        'xread_positions_after_fix',
        'xread_positions_after_fix_mode_fails_only_on_red_rows_on_main',
        'xread_positions_either_decision13')},
}


def lock():
    return json.loads(LOCK_PATH.read_text())


def test_nonpreserve_rust_tests_are_exact_d1_members_by_path():
    rows = lock()['entries']
    actual = {(r['path'], r['key']) for r in rows
              if r['kind'] == 'rust_test' and r['owning_slice'] != 'preserve'}
    assert actual == D1
    assert (ALIAS + 'js_tests.rs', 'oracle_pinned_cases_j') not in actual


def test_inventory_keys_are_unique_and_lock_is_slim():
    doc = lock()
    keys = [(r['path'], r['kind'], json.dumps(r['key'], sort_keys=True)) for r in doc['entries']]
    assert len(keys) == len(set(keys))
    assert all(r['source_sha256'] == doc['source_sha256'][r['path']] for r in doc['entries'])
    assert all(r['owning_slice'] != 'preserve' for r in doc['entries'])
    assert LOCK_PATH.stat().st_size < 2_000_000
    assert len(doc['entries']) == sum(v for k, v in doc['counts_by_owning_slice'].items() if k != 'preserve')
    assert doc['counts_by_kind']['matrix_row'] == 45
    assert doc['counts_by_kind']['empty_golden'] == 6
    assert any(r['path'].endswith('/legacy_producer.rs') and r['line'] == 92 for r in doc['collector_callsites'])
    assert all(p.relative_to(inventory.ROOT).as_posix() in doc['source_sha256']
               for p in (inventory.DATA / 'goldens').rglob('*.jsonl'))
    assert not any('/mcp/golden/' in r['path'] for r in doc['entries'])


def test_lock_has_portable_inputs_and_frozen_allocation():
    doc = lock()
    assert '/Users/' not in LOCK_PATH.read_text()
    assert inventory.portable_text('/Users/example/code/prism-818/tests/a.rs') == 'repo:tests/a.rs'
    assert inventory.portable_text('/Users/example/code/prism-evidence-repo/x-read-818/PLAN.md') == 'evidence:x-read-818/PLAN.md'
    assert inventory.portable_text('/Users/example/data/tool') == 'host:data/tool'
    assert inventory.portable_text('EXPECT b:binding-write:J-01') == 'EXPECT b:binding-write:J-01'
    for path in doc['source_sha256']:
        assert not Path(path).is_absolute() and '..' not in Path(path).parts
        assert 'CONTRACT.md' not in path
    allocation = json.loads(Path(__file__).with_name('slice_allocation.json').read_text())
    assert len(allocation['allocations']) == 249
    assert len(allocation['plan_sha256']) == 64
    assert doc['plan_sha256'] == allocation['plan_sha256']
    positions = [r for r in doc['entries'] if r['path'].endswith('/positions.jsonl')]
    assert len(positions) == 249
    assert doc['preservation_counts']['tests/fixtures/dfg_xread/positions.jsonl']['jsonl_row'] == 359
    assert doc['baseline_head'] and doc['implicit_disposition'] == 'preserve'


def test_explicit_preservation_and_receipt_boundary():
    doc = lock()
    controls = {(r['path'], r['key']) for r in doc['preserve_controls']}
    assert (ALIAS + 'js_tests.rs', 'oracle_pinned_cases_j') in controls
    assert ('tests/algo/taxonomy/taint_sink_modules_py_test.rs', 'fold_r1_class_comprehension') in controls
    assert ('src/cpg/tests.rs', 'cpg_build_survives_deep_c_initializer_without_stack_overflow') in controls
    assert ('src/cpg/tests.rs', 'load_and_context_build_survive_deep_c_initializer') in controls
    assert all('tests/fixtures/c/cpg_stack_regression/' + name in doc['source_sha256']
               for name in ('tables.c', 'table_enc_12bit.h'))
    # Original 112-row artifact remains an immutable historical control. S1a's
    # current seven-row migration is enumerated in s1a_alias_attribution.json.
    golden = inventory.ROOT / 'tests/fixtures/alias_twin_receipt_diff/pre-s1a.jsonl'
    assert len(golden.read_text().splitlines()) == 112
    assert hashlib.sha256(golden.read_bytes()).hexdigest() == 'cd04452e74d23f7f53450ad3f29decfbc6cd04f7bd530f191596f5cb6ce4cfde'
    assert doc['receipt_exclusion']['subtree'] == 'tests/fixtures/dfg_xread'
    assert doc['receipt_exclusion']['source_fixture_count'] == 107


def test_hash_check_reports_candidates_and_unowned_changes_without_rewriting(tmp_path):
    for name in ('candidate.rs', 'preserve.rs'):
        (tmp_path / name).write_text('before')
    digest = hashlib.sha256(b'before').hexdigest()
    entry = dict(path='candidate.rs', key='owned', kind='rust_test', line=1,
                 owning_slice='S1a', source_sha256=digest)
    doc = dict(source_sha256={p: digest for p in ('candidate.rs', 'preserve.rs')}, entries=[entry])
    original = json.dumps(doc, sort_keys=True)
    assert inventory.check_sources(doc, tmp_path)['changed_sources'] == []
    (tmp_path / 'candidate.rs').write_text('after')
    (tmp_path / 'preserve.rs').unlink()  # Missing source must also be visible, never silently dropped.
    report = inventory.check_sources(doc, tmp_path)
    assert report['changed_entries'] == [entry]
    assert report['unowned_changes'] == ['preserve.rs']
    assert {r['path'] for r in report['changed_sources']} == {'candidate.rs', 'preserve.rs'}
    assert json.dumps(doc, sort_keys=True) == original


def test_rust_test_boundaries_ignore_comments_strings_and_helpers():
    text = '''#[test]
// A comment between the attribute and fn is legal.
fn fold_r1_class_comprehension() {
    let raw = r#"}"#;
    let quoted = "{ escaped \\\" }";
    /* outer { /* nested } */ still { */
    if true { assert_eq!(raw, "}"); }
}
// helper is not part of the assertion
fn helper() { panic!("helper"); }
'''
    rows = list(inventory.rust_tests(text))
    assert len(rows) == 1
    name, line, body = rows[0]
    assert name == 'fold_r1_class_comprehension' and line == 1
    assert body.endswith('}') and 'helper' not in body


def test_java_classifier_doc_and_w032_cross_reference():
    rows = lock()['entries']
    assert any(r['path'] == ALIAS + 'java.rs' and r['key'] == 'read_position doc' for r in rows)
    assert any('W032' in r['after_assertion'] and '@60' in r['after_assertion'] for r in rows)


def test_check_cli_never_reenumerates_or_writes_a_drifted_baseline(tmp_path, monkeypatch, capsys):
    source = tmp_path / 'control.rs'
    source.write_text('after')
    baseline = tmp_path / 'lock.json'
    baseline.write_text(json.dumps(dict(baseline_head='recorded', entries=[],
                                       source_sha256={'control.rs': hashlib.sha256(b'before').hexdigest()})))
    before = baseline.read_bytes()
    monkeypatch.setattr(inventory, 'OUT', baseline)
    monkeypatch.setattr(inventory, 'ROOT', tmp_path)
    monkeypatch.setattr(sys, 'argv', ['inventory', '--check'])
    monkeypatch.setattr(inventory, 'enumerate_inventory', lambda *_: pytest.fail('must not regenerate'))
    assert inventory.main() == 1
    assert json.loads(capsys.readouterr().out)['unowned_changes'] == ['control.rs']
    assert baseline.read_bytes() == before
    monkeypatch.setattr(sys, 'argv', ['inventory', '--emit', str(tmp_path / 'full.json')])
    with pytest.raises(SystemExit) as error:
        inventory.main()
    assert error.value.code == 1
    assert not (tmp_path / 'full.json').exists()


def test_baseline_creation_requires_an_explicit_commit_argument(monkeypatch):
    monkeypatch.setattr(sys, 'argv', ['inventory', '--write-baseline'])
    with pytest.raises(SystemExit) as error:
        inventory.main()
    assert error.value.code == 2
