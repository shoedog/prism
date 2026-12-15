"""Re-enumerate Appendix D's source surfaces; never authorize a blanket rebaseline.

Run --check for source drift, --determinism for S0a, or --emit SCRATCH.json.
Generated data is intentionally exhaustive within the recorded selectors, including
preservation/smoke controls. Runtime membership and conditional changes remain unverified.
"""
import argparse
import ast
from collections import Counter
import hashlib
import json
from pathlib import Path
import re
import subprocess

from inventory_rust import rust_tests

ROOT = Path(__file__).resolve().parents[2]
DATA = ROOT / 'tests/fixtures/dfg_xread'
OUT = Path(__file__).resolve().parent / 'expected_changes.json'
ALLOCATION = OUT.with_name('slice_allocation.json')
ALIAS = 'src/data_flow/build/alias_occurrence/'
STACK_TESTS = {'cpg_build_survives_deep_c_initializer_without_stack_overflow',
               'load_and_context_build_survive_deep_c_initializer'}
SAME = 'Preserve the exact assertion; no X-READ update authorized.'
CERT = 'D1: run old assertion on candidate and identical pre-slice overlay; certify each delta, retain valid-write/PIN negative.'
CHANGES = {
    (ALIAS + 'c_family_tests.rs', 'x_read_forms_are_unsupported'): ('S1a', 'No u occurrence for bar(u); read Use and genuine u stores survive.'),
    (ALIAS + 'c_family_tests.rs', 'oracle_pinned_cases_c'): ('S1a', 'Explicit absence replaces only u:unsupported:X-READ marker.'),
    (ALIAS + 'c_family_effect_tests.rs', 'c_unsupported_forms_keep_their_twin'): ('S1a', 'Initializer-read o@5 twin absent; C-07 unsupported storage twin retained.'),
    (ALIAS + 'java_tests.rs', 'read_positions_are_never_binding_writes'): ('S3b', 'All three read occurrences absent; true declaration and read Uses survive.'),
    (ALIAS + 'java_tests.rs', 'oracle_pinned_cases_j'): ('S3b', 'Explicit absence replaces only k:unsupported:X-READ marker; J2 preserved.'),
    (ALIAS + 'receipt_diff_tests.rs', 'the_alias_twin_receipt_diff_over_the_fixture_tree_matches_the_golden'): ('S0a', 'Exclude dfg_xread by name; retain original 112 rows byte-identically; no bless.'),
    ('tests/algo/taxonomy/taint_sink_rules_hybrid_other_test.rs', 'hybrid_other_matrix'): ('S3a', 'Only probe: java Runtime.exec is a conditional gain; preserve other 44 rows.'),
    ('src/data_flow/build/c_prune_tests.rs', 'c_prune_matrix'): ('S1a', 'Conditional keyed migration only after fabricated-origin proof; preserve genuine pairs.'),
    ('src/data_flow/build/cpp_prune_tests.rs', 'cpp_prune_matrix'): ('S2', 'Conditional keyed migration only after fabricated-origin proof; preserve genuine pairs.'),
}


def sha(data):
    return hashlib.sha256(data).hexdigest()


def portable_text(text):
    """Normalize historical author paths in excerpts, independently of clone location."""
    text = re.sub(r'/Users/[^/\s]+/code/prism-evidence-repo/', 'evidence:', text)
    text = re.sub(r"/Users/[^/\s]+/code/[^/\s`\"']+/?", 'repo:', text)
    return re.sub(r'/Users/[^/\s]+/', 'host:', text)


def enumerate_inventory(baseline_head):
    allocation = json.loads(ALLOCATION.read_text())
    allocations = allocation['allocations']
    assert len(allocations) == 249
    tracked = set(subprocess.check_output(['git', 'ls-files', '-z'], cwd=ROOT).decode().split('\0'))
    entries, sources = [], {}
    for p in (Path(__file__), ALLOCATION, OUT.with_name('inventory_rust.py')):
        sources[p.relative_to(ROOT).as_posix()] = sha(p.read_bytes())
    def add(p, kind, key, line, before, owner='preserve', after=SAME, certificate=CERT):
        path = p.relative_to(ROOT).as_posix()
        sources[path] = sha(p.read_bytes())
        entries.append(dict(path=path, kind=kind, key=key, line=line, source_sha256=sources[path],
                            owning_slice=owner, before_assertion=portable_text(before) if isinstance(before, str) else before, after_assertion=after,
                            certification=certificate, runtime_status='UNVERIFIED'))
    selectors = ['tests/lang/c/*.rs', 'tests/lang/cpp/*.rs', 'tests/lang/java/*.rs',
                 'tests/algo/taxonomy/*.rs', 'tests/reasoning/*.rs', 'tests/integration/*.rs',
                 'tests/infra/parallel_equality_test.rs', 'tests/js_try_joins.rs',
                 'src/cpg/reaching/**/*.rs', 'src/cpg/reaching/*.rs',
                 'src/data_flow/build/*tests.rs', 'src/data_flow/build/alias_occurrence/*.rs',
                 'crates/prism-mcp/tests/mcp/*.rs', 'tests/ast/xread_positions_test.rs']
    files = {p for pattern in selectors for p in ROOT.glob(pattern) if p.relative_to(ROOT).as_posix() in tracked}
    callers = []
    for relative in sorted(tracked):
        if not relative.endswith('.rs') or relative.split('/')[0] not in ('src', 'tests', 'crates'):
            continue
        p = ROOT / relative
        for n, line in enumerate(p.read_text().splitlines(), 1):
            if re.search(r'(?:\.|::)(?:assignment_lvalue_spans_on_lines|file_refs_frozen\w*)\(', line):
                callers.append(dict(path=relative, line=n, text=line.strip()))
                files.add(p)
                add(p, 'collector_callsite', str(n), n, line.strip(), certificate='Preserve caller; public collector is shared by legacy and live producers. Compare pinned binary/multiset controls, not two moving arms.')
    files.add(ROOT / 'src/cpg/tests.rs')
    for p in sorted(files):
        text = p.read_text()
        for name, line, body in rust_tests(text):
            if p == ROOT / 'src/cpg/tests.rs' and name not in STACK_TESTS:
                continue
            owner, after = CHANGES.get((p.relative_to(ROOT).as_posix(), name), ('preserve', SAME))
            if p.relative_to(ROOT).as_posix() == 'tests/ast/xread_positions_test.rs':
                owner, after = 'S0b', 'Preserve historical 608 rows; repair verifier and stage candidate obligations with exact multiset PIN controls.'
            add(p, 'rust_test', name, line, body, owner, after)
    for p in sorted((ROOT / 'tests/fixtures/c/cpg_stack_regression').glob('*')):
        if p.is_file() and p.relative_to(ROOT).as_posix() in tracked:
            add(p, 'fixture_control', p.name, 1, 'Deep initializer stack/performance preservation control.')
    for p in sorted(Path(__file__).parent.glob('test_*.py')):
        if p.relative_to(ROOT).as_posix() not in tracked:
            continue
        text = p.read_text()
        for node in ast.walk(ast.parse(text)):
            if isinstance(node, ast.FunctionDef) and node.name.startswith('test_'):
                owner = 'S0b' if p.name in ('test_verdict.py', 'test_policy_decision13.py') else 'preserve'
                add(p, 'python_test', f'{node.name}@{node.lineno}', node.lineno,
                    ast.get_source_segment(text, node), owner, SAME if owner == 'preserve' else 'Repair verifier counterexamples per S0b; keep independent policy and frozen counts.')
    jsonls = [*DATA.glob('*.jsonl'), *DATA.glob('goldens/**/*.jsonl'), *DATA.glob('parity/**/*.jsonl'),
              ROOT/'tests/fixtures/alias_twin_receipt_diff/diff.jsonl',
              *ROOT.glob('tests/fixtures/dfg_prune/*/obligations.jsonl'), *ROOT.glob('tests/fixtures/mcp/golden/*.jsonl')]
    for p in sorted(set(jsonls)):
        if p.relative_to(ROOT).as_posix() not in tracked:
            continue
        if not p.read_text().strip():
            add(p, 'empty_golden', 'empty-output', 1, [], after='Preserve explicitly empty output; zero rows is an assertion.')
        for n, raw in enumerate(p.read_text().splitlines(), 1):
            if not raw.strip():
                continue
            row = json.loads(raw)
            key = row.get('id') or row.get('file') or f'line:{n}'
            owner, after = allocations.get(key, 'preserve'), SAME
            if p.name == 'obligations.jsonl' and p.parent.name in ('c','cpp'):
                key = {k:row.get(k) for k in ('case','id','path','def_line','use_line','owner')}
                owner, after = ('S1a' if p.parent.name == 'c' else 'S2'), 'Conditional candidate: migrate only certified fabricated-origin pair; later evaluation/update/builtin slice may own delta. Keep historical row and current no-origin/valid-use assertion.'
            if p.name == 'diff.jsonl' and Path(row['file']).suffix in ('.c','.cc','.cpp','.h'):
                owner, after = 'S1a/S2', 'Candidate per-row semantic attribution; S0a retains original bytes and records population separately.'
            if p.name == 'positions.jsonl':
                if owner == 'DEFERRED-818-REF':
                    after = 'Retain historical row unchanged. Decision 20: preserve the reference initializer at main; deferred RED'
                else:
                    after = 'Retain historical row unchanged. Candidate: '+('assigned post-fix obligation' if key in allocations else 'GREEN/PIN preservation')
            if p.name == 'positions_manual.jsonl':
                key = {k:row.get(k) for k in ('id','fixture','line','tok','nth','start','end')}
            if '/mcp/golden/' in str(p):
                key = dict(response_line=n, rpc_id=row.get('id'))
            add(p, 'jsonl_row', key, n, row, owner, after)
    for name, member in [('anchors.json','anchors'), ('positions_expected.json',None)]+[(p.relative_to(DATA),None) for p in sorted(DATA.glob('parity/**/*.calls.json'))]:
        p = DATA/name
        if p.relative_to(ROOT).as_posix() not in tracked:
            continue
        doc = json.loads(p.read_text())
        for key, row in ((r['id'],r) for r in doc[member]) if member else doc.items():
            add(p, 'json_assertion', key, 1, row, 'S0b' if p.name == 'positions_expected.json' else 'preserve')
    marker_files = set((ROOT/'tests/fixtures').rglob('*')) | set(ROOT.glob('src/data_flow/build/*inline_cases.rs'))
    for p in sorted(marker_files):
        if p.relative_to(ROOT).as_posix() not in tracked or not p.is_file() or p.suffix not in ('.c','.cpp','.cc','.java','.rs','.go','.py','.js','.ts','.tsx','.h','.hpp'):
            continue
        if p.suffix == '.py' and not any(part.startswith('alias_twin') for part in p.parts): continue
        for n, line in enumerate(p.read_text(errors='replace').splitlines(), 1):
            for marker in re.finditer(r'(?<!\S)[^\s:]+:(?:binding-write|storage-write|unsupported):[\w-]+|@\w+:[ODXNRKU](?=[:\s])[^@]*', line):
                token = marker.group().strip()
                if not token.startswith('@'): token = 'EXPECT '+token
                owner, after = ('preserve', SAME)
                if token == 'EXPECT u:unsupported:X-READ': owner, after = 'S1a', CHANGES[(ALIAS + 'c_family_tests.rs', 'oracle_pinned_cases_c')][1]
                if token == 'EXPECT k:unsupported:X-READ': owner, after = 'S3b', CHANGES[(ALIAS + 'java_tests.rs', 'oracle_pinned_cases_j')][1]
                if p.stem == 'w32_noexcept_update' and token.startswith('@W032:U:'): owner, after = 'S4a', 'Remove noexcept target def; W032 Killed -> Exact; add token @60 separately; preserve rows.jsonl W032, span_rows W032S/T/U and goldens/cpp/w32_noexcept_update.edges.jsonl as historical controls.'
                add(p, 'fixture_marker', f'{n}:{marker.start()}:{token}', n, token, owner, after)
    p = ROOT/'tests/algo/taxonomy/taint_sink_rules_hybrid_other_test.rs'
    for n, line in enumerate(p.read_text().splitlines(), 1):
        if 'Row {' in line:
            key = re.search(r'label: "([^"]+)"', line)[1]
            gain = key == 'probe: java Runtime.exec'
            add(p, 'matrix_row', key, n, line.strip(), 'S3a' if gain else 'preserve', 'sink:true only if exact x gain and consumer replay certify reachability; keep Java variable named source false.' if gain else SAME)
    for p in sorted(Path(__file__).parent.glob('*.py')):
        if p.relative_to(ROOT).as_posix() in tracked and (p.stem == 'gen_readme' or p.stem.startswith('verify_')):
            add(p, 'doc_assertion', 'module_docstring', 1, ast.get_docstring(ast.parse(p.read_text())), 'S0b', 'Reconcile paths/staging and independent verifier contract in owning slice.')
    docs = [DATA/'README.md', DATA/'REPORT-POLICY-APPLY.md', ROOT/'CLAUDE.md']
    docs += [ROOT/f'src/data_flow/build/alias_occurrence/{s}.rs' for s in ('mod','c_family','java')]
    for p in sorted(set(docs)):
        text = p.read_text()
        for m in re.finditer(r'[^\n]+(?:\n(?!\n)[^\n]+)*', text):
            block = m.group()
            if p.suffix == '.rs' and not block.startswith('//!'): continue
            if p.name == 'CLAUDE.md' and not re.search(r'alias.twin|legacy_producer|X-READ', block): continue
            line = text.count('\n', 0, m.start())+1
            add(p, 'doc_assertion', f'paragraph:{line}', line, block, 'S0b/S1a/S2/S3b', 'Dated amendment for historical reports; reconcile 12.1, staging, W032 and public-collector/legacy claims in owning slice; preserve measured historical facts.')
    p = ROOT / (ALIAS + 'java.rs')
    text = p.read_text()
    doc = re.search(r'(?m)(^///[^\n]*\n)+(?=fn read_position\()', text)
    add(p, 'doc_assertion', 'read_position doc', text.count('\n', 0, doc.start()) + 1,
        doc.group().strip(), 'S3b', 'Reconcile read-position classifier documentation with extraction cleanup; retain defensive refusal.')
    return dict(schema_version=2, baseline_head=baseline_head,
                plan_sha256=allocation['plan_sha256'], selectors=selectors, source_sha256=sources,
                collector_callsites=callers, counts_by_owning_slice=dict(Counter(e['owning_slice'] for e in entries)),
                counts_by_kind=dict(Counter(e['kind'] for e in entries)), entries=entries)


def slim_inventory(full):
    doc = {k: v for k, v in full.items() if k != 'entries'}
    doc['implicit_disposition'] = 'preserve'
    doc['scope'] = 'Complete for named PLAN selectors, collector callsites and explicit controls only.'
    doc['preservation_counts'] = {}
    doc['preserve_controls'] = []
    doc['entries'] = []
    controls = STACK_TESTS | {'oracle_pinned_cases_j', 'fold_r1_class_comprehension'}
    for entry in full['entries']:
        if entry['owning_slice'] == 'preserve':
            counts = doc['preservation_counts'].setdefault(entry['path'], {})
            counts[entry['kind']] = counts.get(entry['kind'], 0) + 1
            if entry['kind'] == 'fixture_control' or (entry['kind'] == 'rust_test' and entry['key'] in controls):
                doc['preserve_controls'].append({k: entry[k] for k in ('path', 'kind', 'key', 'line', 'source_sha256')})
            continue
        entry = dict(entry)
        before = entry['before_assertion']
        text = before if isinstance(before, str) else json.dumps(before, sort_keys=True)
        entry['before_assertion'] = text if len(text) <= 320 else text[:317] + '...'
        doc['entries'].append(entry)
    doc['receipt_exclusion'] = dict(subtree='tests/fixtures/dfg_xread', source_fixture_count=107,
                                    languages=dict(c=55, cpp=46, go=2, rust=2, python=2),
                                    remaining_controls='134 edge goldens, 335 authored rows, anchors and 608 positions; Java never selected by this walker')
    return doc


def check_sources(doc, root):
    """File-granular drift, preserving recorded selectors and hashes without regeneration."""
    changed = []
    for path, recorded in sorted(doc['source_sha256'].items()):
        source = root / path
        current = sha(source.read_bytes()) if source.is_file() else None
        if current != recorded:
            changed.append(dict(path=path, recorded_sha256=recorded, current_sha256=current))
    paths = {row['path'] for row in changed}
    entries = [e for e in doc['entries'] if e['path'] in paths]
    owned = {e['path'] for e in entries}
    return dict(changed_sources=changed, changed_entries=entries, unowned_changes=sorted(paths - owned))


def render_lock(doc):
    # One reviewable JSON record per line keeps generated data compact.
    return '{\n' + ',\n'.join(
        '  ' + json.dumps(k) + ': ' + (
            '[\n' + ',\n'.join('    ' + json.dumps(e, sort_keys=True) for e in v) + '\n  ]'
            if isinstance(v, list) else json.dumps(v, sort_keys=True))
        for k, v in sorted(doc.items())) + '\n}\n'


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument('--check', action='store_true', help='Report source drift; never rewrite the baseline')
    mode.add_argument('--determinism', action='store_true', help='Re-enumerate and compare the S0a lock')
    mode.add_argument('--emit', type=Path, help='Emit the full inventory from unchanged S0a sources to scratch')
    mode.add_argument('--write-baseline', action='store_true', help='Explicit S0a baseline creation only')
    parser.add_argument('--baseline-head', help='Recorded source anchor for explicit baseline creation')
    args = parser.parse_args()
    if args.write_baseline:
        if not args.baseline_head or not re.fullmatch(r'[0-9a-f]{40}', args.baseline_head):
            parser.error('--write-baseline requires --baseline-head with a full commit SHA')
        OUT.write_text(render_lock(slim_inventory(enumerate_inventory(args.baseline_head))))
        return 0
    doc = json.loads(OUT.read_text())
    report = check_sources(doc, ROOT)
    if args.check:
        print(json.dumps(report, indent=2, sort_keys=True))
        return int(bool(report['changed_sources']))
    if report['changed_sources']:
        print(json.dumps(report, indent=2, sort_keys=True))
        parser.exit(1, 'Sources differ from S0a baseline; use --check, not regeneration.\n')
    full = enumerate_inventory(doc['baseline_head'])
    if args.determinism:
        if OUT.read_text() != render_lock(slim_inventory(full)):
            parser.exit(1, 'S0a inventory is not deterministic.\n')
        print('S0a inventory deterministic; baseline unchanged.')
    else:
        output = args.emit.resolve()
        if output.is_relative_to(ROOT):
            parser.error('--emit must point outside the product checkout')
        output.write_text(json.dumps(full, indent=2, sort_keys=True) + '\n')
        print(f'Emitted {len(full["entries"])} entries.')
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
