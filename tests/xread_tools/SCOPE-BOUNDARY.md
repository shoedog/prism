# S0a known selector boundary

The inventory is complete for PLAN's named selectors, direct collector callsites
and explicit preservation controls only. It does not authorize changes outside
those selectors. Any other failure is investigated against the same-environment
base; the full workspace failure set remains required before merge.

The review reported 82 C/C++/Java test files outside the original S0a inventory,
but did not supply a saved list or exact regex. The following reproducible scan
reconstructs an 82-file boundary on `7f1e887b`. It selects Git-tracked Rust files
under `src`, `tests`, and `crates` that contain `#[test]` and either an explicit
`Language::C`, `Language::Cpp`, or `Language::Java` token, or a quoted source path
with a directory component and a `.c`, `.cc`, `.cpp`, or `.java` suffix; then it
subtracts the original lock's source paths. This is a conservative source scan,
not proof that every test is a DFG consumer. Count agreement alone does not prove
identity with the reviewer's unsaved scan. A broader bare-filename scan adds 13
metadata/source consumers, listed separately below so they are not hidden.

The fold promotes only the two named deep-initializer tests in `src/cpg/tests.rs`
and all three files in `tests/fixtures/c/cpg_stack_regression` to explicit preserve
controls. The other tests in that source file remain beyond the named selectors.

Reproduction against the pinned S0a commit (read-only Git operations):

```python
import json, re, subprocess
from pathlib import Path
head = '7f1e887b7194e6295e6fa8bb4a5e7225d3f3a91f'
old = json.loads(subprocess.check_output([
    'git', 'show', f'{head}:tests/xread_tools/expected_changes.json']))
covered = set(old['source_sha256'])
pattern = r'Language::(?:C|Cpp|Java)\b|"[^"\n]*/[^"\n]*\.(?:c|cc|cpp|java)"'
paths = subprocess.check_output([
    'git', 'ls-tree', '-r', '--name-only', head, '--', 'src', 'tests', 'crates'
], text=True).splitlines()
for path in paths:
    if path.endswith('.rs') and path not in covered:
        text = subprocess.check_output(['git', 'show', f'{head}:{path}'], text=True)
        if '#[test]' in text and re.search(pattern, text):
            print(path)
```

The 82-file boundary:

- `crates/prism-review/src/algorithms/callback_dispatcher_slice.rs`
- `crates/prism-review/src/algorithms/contract_slice.rs`
- `crates/prism-review/src/algorithms/member_only_param_leftflow_slice_tests.rs`
- `crates/prism-review/src/algorithms/peer_consistency_slice.rs`
- `crates/prism-review/src/algorithms/taint_sinks/tests.rs`
- `crates/prism-review/src/main.rs`
- `crates/prism-review/src/output/mermaid.rs`
- `crates/prism-review/src/targets/dependency_hint_tests.rs`
- `crates/prism-review/tests/cli/min_confidence_admission_test.rs`
- `crates/prism-review/tests/cli/min_confidence_test.rs`
- `src/ast/binding_verdict_memo/tests.rs`
- `src/ast/contained_rvalue_tests.rs`
- `src/ast/identifiers_on_line_tests.rs`
- `src/ast/js_export_index_tests.rs`
- `src/ast/member_reference_index/identifiers/shadow_index/tests.rs`
- `src/ast/member_reference_index/identifiers/tests.rs`
- `src/ast/member_reference_index/tests.rs`
- `src/ast/shadow_walk/tests.rs`
- `src/ast/statement_traversal/tests.rs`
- `src/ast/tests.rs`
- `src/call_graph/c/macro_census_fold2_tests.rs`
- `src/call_graph/c/macro_census_fold3_tests.rs`
- `src/call_graph/c/macro_census_raw_splice_tests.rs`
- `src/call_graph/c/macro_census_s6b_fold3_tests.rs`
- `src/call_graph/c/macro_census_s6b_tests.rs`
- `src/call_graph/c/macro_census_tests.rs`
- `src/call_graph/tests.rs`
- `src/cfg.rs`
- `src/cfg/c_jumps_tests.rs`
- `src/cfg/js_loops_tests.rs`
- `src/cfg/js_ownership_tests.rs`
- `src/cpg/binding_facts/scope_reuse_tests.rs`
- `src/cpg/member_only_param_tests.rs`
- `src/cpg/statement_calls_tests.rs`
- `src/cpg/tests.rs`
- `src/cpg/var_index_tests.rs`
- `src/data_flow/build/c_prune.rs`
- `src/data_flow/build/prune_roots.rs`
- `src/languages/mod.rs`
- `src/live_types.rs`
- `src/navigation/code_context.rs`
- `src/navigation/onboarding.rs`
- `src/navigation/seed.rs`
- `src/queries.rs`
- `src/reasoning/shape.rs`
- `src/repo_loader.rs`
- `src/resolution.rs`
- `src/resolution/free_tests.rs`
- `src/type_db.rs`
- `tests/algo/novel/absence_test.rs`
- `tests/algo/novel/callback_dispatcher_test.rs`
- `tests/algo/novel/contract_delta_test.rs`
- `tests/algo/novel/contract_test.rs`
- `tests/algo/novel/echo_misc_lang_test.rs`
- `tests/algo/novel/echo_misc_test.rs`
- `tests/algo/novel/membrane_ext_test.rs`
- `tests/algo/novel/membrane_test.rs`
- `tests/algo/novel/peer_consistency_test.rs`
- `tests/algo/novel/primitive_test.rs`
- `tests/algo/novel/provenance_lang_test.rs`
- `tests/algo/novel/provenance_test.rs`
- `tests/algo/theoretical/quantum_lang_test.rs`
- `tests/algo/theoretical/quantum_test.rs`
- `tests/algo/theoretical/spiral_circular_test.rs`
- `tests/ast/access_path_test.rs`
- `tests/ast/c_jumps_fold1_test.rs`
- `tests/ast/c_jumps_fold2_test.rs`
- `tests/ast/c_jumps_test.rs`
- `tests/ast/comment_string_test.rs`
- `tests/ast/cpg_cache_test.rs`
- `tests/ast/cpg_test.rs`
- `tests/ast/cpp_type_provider_test.rs`
- `tests/ast/dfg_test.rs`
- `tests/ast/field_test.rs`
- `tests/ast/java_type_provider_test.rs`
- `tests/ast/live_types_test.rs`
- `tests/ast/owner_test.rs`
- `tests/ast/parameter_slots_test.rs`
- `tests/ast/parse_quality_test.rs`
- `tests/build_identity_test.rs`
- `tests/navigation/dfg_compaction_test.rs`
- `tests/navigation/dfg_incremental_test.rs`

Broader scan additions (bare source filenames, 13):

- `crates/prism-mcp/src/freshness_capture_tests.rs`
- `crates/prism-mcp/src/mem_attribution.rs`
- `crates/prism-mcp/src/transport_tests.rs`
- `crates/prism-review/src/algorithms/taint.rs`
- `crates/prism-review/tests/cli/review_compact_test.rs`
- `src/call_graph/go_registration_tests.rs`
- `src/call_graph/level4/tests.rs`
- `src/navigation/mod.rs`
- `src/resolution/family_tests.rs`
- `src/slice.rs`
- `tests/navigation/scoped_calls_test.rs`
- `tests/navigation/symbol_spans_test.rs`
- `tests/output/mermaid_snapshot_test.rs`
