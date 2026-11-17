"""Re-enumerate Appendix D's source surfaces; never authorize a blanket rebaseline.

Run from any cwd: python3 tests/xread_tools/inventory_expectations.py --plan PLAN.md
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

ROOT = Path(__file__).resolve().parents[2]
DATA = ROOT / 'tests/fixtures/dfg_xread'
OUT = Path(__file__).resolve().parent / 'expected_changes.json'
SAME = 'Preserve the exact assertion; no X-READ update authorized.'
CERT = 'D1: run old assertion on candidate and identical pre-slice overlay; certify each delta, retain valid-write/PIN negative.'
CHANGES = {
    'x_read_forms_are_unsupported': ('S1a', 'No u occurrence for bar(u); read Use and genuine u stores survive.'),
    'oracle_pinned_cases_c': ('S1a', 'Explicit absence replaces only u:unsupported:X-READ marker.'),
    'c_unsupported_forms_keep_their_twin': ('S1a', 'Initializer-read o@5 twin absent; C-07 unsupported storage twin retained.'),
    'read_positions_are_never_binding_writes': ('S3b', 'All three read occurrences absent; true declaration and read Uses survive.'),
    'oracle_pinned_cases_j': ('S3b', 'Explicit absence replaces only k:unsupported:X-READ marker; J2 preserved.'),
    'the_alias_twin_receipt_diff_over_the_fixture_tree_matches_the_golden': ('S0a', 'Population ledger only; retain original 112 rows; no blanket bless.'),
    'c_prune_matrix': ('S1a', 'Conditional keyed migration only after fabricated-origin proof; preserve genuine pairs.'),
    'cpp_prune_matrix': ('S2', 'Conditional keyed migration only after fabricated-origin proof; preserve genuine pairs.'),
}


def sha(data):
    return hashlib.sha256(data).hexdigest()


def enumerate_inventory(plan, contract):
    entries, sources = [], {}
    def add(p, kind, key, line, before, owner='preserve', after=SAME, certificate=CERT):
        path = p.relative_to(ROOT).as_posix() if p.is_relative_to(ROOT) else str(p)
        sources[path] = sha(p.read_bytes())
        entries.append(dict(path=path, kind=kind, key=key, line=line, source_sha256=sources[path],
                            owning_slice=owner, before_assertion=before, after_assertion=after,
                            certification=certificate, runtime_status='UNVERIFIED'))
    allocations = {}
    for section in re.split(r'^### (S\w+): \d+ rows\s*$', plan, flags=re.M)[1:]:
        if re.fullmatch(r'S\w+', section):
            owner = section
        else:
            for key in re.findall(r'`((?:c|cpp|java)/[^`]+@\d+(?:-\d+)?)`', section.split('## Appendix B')[0]):
                allocations[key] = owner
    assert len(allocations) == 249, 'Appendix A allocation must remain exhaustive'
    selectors = ['tests/lang/c/*.rs', 'tests/lang/cpp/*.rs', 'tests/lang/java/*.rs',
                 'tests/algo/taxonomy/*.rs', 'tests/reasoning/*.rs', 'tests/integration/*.rs',
                 'tests/infra/parallel_equality_test.rs', 'tests/js_try_joins.rs',
                 'src/cpg/reaching/**/*.rs', 'src/cpg/reaching/*.rs',
                 'src/data_flow/build/*tests.rs', 'src/data_flow/build/alias_occurrence/*.rs',
                 'crates/prism-mcp/tests/mcp/*.rs', 'tests/ast/xread_positions_test.rs']
    files = {p for pattern in selectors for p in ROOT.glob(pattern)}
    callers = []
    for top in ('src', 'tests', 'crates'):
        for p in sorted((ROOT / top).rglob('*.rs')):
            if 'target' in p.parts:
                continue
            for n, line in enumerate(p.read_text().splitlines(), 1):
                if re.search(r'(?:\.|::)(?:assignment_lvalue_spans_on_lines|file_refs_frozen\w*)\(', line):
                    callers.append(dict(path=p.relative_to(ROOT).as_posix(), line=n, text=line.strip()))
                    files.add(p)
                    add(p, 'collector_callsite', str(n), n, line.strip(), certificate='Preserve caller; public collector is shared by legacy and live producers. Compare pinned binary/multiset controls, not two moving arms.')
    for p in sorted(files):
        text = p.read_text()
        matches = list(re.finditer(r'#\[(?:\w+::)*test(?:\([^\]]*\))?\]\s*(?:#\[[^\]]*\]\s*)*(?:async\s+)?fn\s+(\w+)', text))
        for i, m in enumerate(matches):
            body = text[m.start():matches[i+1].start() if i+1 < len(matches) else len(text)].strip()
            name = m[1]
            owner, after = CHANGES.get(name, ('preserve', SAME))
            if p.name == 'xread_positions_test.rs':
                owner, after = 'S0b', 'Preserve historical 608 rows; repair verifier and stage candidate obligations with exact multiset PIN controls.'
            add(p, 'rust_test', name, text.count('\n', 0, m.start())+1, body, owner, after)
    for p in sorted(Path(__file__).parent.glob('test_*.py')):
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
                after = 'Retain historical row unchanged. Candidate: '+('assigned post-fix obligation' if key in allocations else 'GREEN/PIN preservation')
            if p.name == 'positions_manual.jsonl':
                key = {k:row.get(k) for k in ('id','fixture','line','tok','nth','start','end')}
            if '/mcp/golden/' in str(p):
                key = dict(response_line=n, rpc_id=row.get('id'))
            add(p, 'jsonl_row', key, n, row, owner, after)
    for name, member in [('anchors.json','anchors'), ('positions_expected.json',None)]+[(p.relative_to(DATA),None) for p in sorted(DATA.glob('parity/**/*.calls.json'))]:
        p = DATA/name
        doc = json.loads(p.read_text())
        for key, row in ((r['id'],r) for r in doc[member]) if member else doc.items():
            add(p, 'json_assertion', key, 1, row, 'S0b' if p.name == 'positions_expected.json' else 'preserve')
    marker_files = set((ROOT/'tests/fixtures').rglob('*')) | set(ROOT.glob('src/data_flow/build/*inline_cases.rs'))
    for p in sorted(marker_files):
        if not p.is_file() or p.suffix not in ('.c','.cpp','.cc','.java','.rs','.go','.py','.js','.ts','.tsx','.h','.hpp'):
            continue
        if p.suffix == '.py' and not any(part.startswith('alias_twin') for part in p.parts): continue
        for n, line in enumerate(p.read_text(errors='replace').splitlines(), 1):
            for marker in re.finditer(r'(?<!\S)[^\s:]+:(?:binding-write|storage-write|unsupported):[\w-]+|@\w+:[ODXNRKU](?=[:\s])[^@]*', line):
                token = marker.group().strip()
                if not token.startswith('@'): token = 'EXPECT '+token
                owner, after = ('preserve', SAME)
                if token == 'EXPECT u:unsupported:X-READ': owner, after = 'S1a', CHANGES['oracle_pinned_cases_c'][1]
                if token == 'EXPECT k:unsupported:X-READ': owner, after = 'S3b', CHANGES['oracle_pinned_cases_j'][1]
                if p.stem == 'w32_noexcept_update': owner, after = 'S4a', 'Remove noexcept target def; W032 Killed -> Exact; add token @60 separately; retain historical receipts.'
                add(p, 'fixture_marker', f'{n}:{marker.start()}:{token}', n, token, owner, after)
    p = ROOT/'tests/algo/taxonomy/taint_sink_rules_hybrid_other_test.rs'
    for n, line in enumerate(p.read_text().splitlines(), 1):
        if 'Row {' in line:
            key = re.search(r'label: "([^"]+)"', line)[1]
            gain = key == 'probe: java Runtime.exec'
            add(p, 'matrix_row', key, n, line.strip(), 'S3a' if gain else 'preserve', 'sink:true only if exact x gain and consumer replay certify reachability; keep Java variable named source false.' if gain else SAME)
    for p in sorted(Path(__file__).parent.glob('*.py')):
        if p.stem == 'gen_readme' or p.stem.startswith('verify_'):
            add(p, 'doc_assertion', 'module_docstring', 1, ast.get_docstring(ast.parse(p.read_text())), 'S0b', 'Reconcile paths/staging and independent verifier contract in owning slice.')
    docs = [DATA/'README.md', DATA/'REPORT-POLICY-APPLY.md', ROOT/'CLAUDE.md', contract]
    docs += [ROOT/f'src/data_flow/build/alias_occurrence/{s}.rs' for s in ('mod','c_family','java')]
    for p in sorted(set(docs)):
        text = p.read_text()
        for m in re.finditer(r'[^\n]+(?:\n(?!\n)[^\n]+)*', text):
            block = m.group()
            if p.suffix == '.rs' and not block.startswith('//!'): continue
            if p.name == 'CLAUDE.md' and not re.search(r'alias.twin|legacy_producer|X-READ', block): continue
            line = text.count('\n', 0, m.start())+1
            add(p, 'doc_assertion', f'paragraph:{line}', line, block, 'S0b/S1a/S2/S3b', 'Dated amendment for historical reports; reconcile 12.1, staging, W032 and public-collector/legacy claims in owning slice; preserve measured historical facts.')
    return dict(schema_version=1, checkout_head='1aa304e68cc9bdf7d3621fac1e7c7e92210e66f1',
                plan_sha256=sha(plan.encode()), selectors=selectors, source_sha256=sources,
                collector_callsites=callers, counts_by_owning_slice=dict(Counter(e['owning_slice'] for e in entries)),
                counts_by_kind=dict(Counter(e['kind'] for e in entries)), entries=entries)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--plan', type=Path, required=True)
    parser.add_argument('--check', action='store_true')
    args = parser.parse_args()
    contract = args.plan.resolve().parents[2] / 'CONTRACT.md'
    rendered = json.dumps(enumerate_inventory(args.plan.read_text(), contract), indent=2, sort_keys=True)+'\n'
    if args.check:
        raise SystemExit(0 if OUT.read_text() == rendered else 'expected_changes.json is stale')
    OUT.write_text(rendered)
