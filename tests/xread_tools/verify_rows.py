#!/usr/bin/env python3
"""Check all edge rows and spans; --routing selects main/fixed per ID for intermediate slices."""
import argparse
import ast
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from collections import Counter, defaultdict
from pathlib import Path

from fixture_root import fixture_root
from l2_routing import load_routing
from s0b_locks import load_lock, w032_record
from s1a_l2_effects import check_rows, decision_number, load_effects

HERE = fixture_root()
EXT = {'c': 'c', 'cpp': 'cpp', 'java': 'java'}

def path_name(value):
    result = value['base']
    for field in value['fields']:
        result += field if field == '[]' else '.' + field
    return result

def label_matches(edge, label, kill=None):
    if label == 'exact': return edge.get('confidence') == 'exact' and edge.get('doubt') is None
    return edge.get('doubt') == label and (label != 'killed' or edge.get('kill_line') == kill)

def matches(edges, row, line):
    return [e for e in edges if path_name(e['from']['path']) == row['path'] and path_name(e['to']['path']) == row['path'] and e['from']['line'] == row['def']['line'] and (row['def']['start_byte'] is None or e['from'].get('start_byte') == row['def']['start_byte']) and e['to']['line'] == line]

def overlaps(edge, read):
    """Contract section 11: an edge's from-span overlaps the token's bytes. Zero-width spans count when they sit inside the token."""
    a = edge['from'].get('start_byte'); b = edge['from'].get('end_byte')
    c, d = read['start_byte'], read['end_byte']
    if a is None: return False
    if b is None or b < a: b = a
    return (a < d and c < b) or (a == b and c <= a < d)

def fabricated_at(edges, row, read):
    """Def-originating edges of the row's path on the read's line whose from-span overlaps the read token (section 11)."""
    return [e for e in edges if path_name(e['from']['path']) == row['path'] and e['from']['line'] == read['line'] and overlaps(e, read)]

def check_set(edges, label, kill=None):
    return not edges if label == 'absent' else bool(edges) and all(label_matches(e, label, kill) for e in edges)

def owner_contains(source, owner, line):
    # Fail closed if the owner's header or its closing brace cannot be located. The header names the owner and holds `{`;
    # a K&R definition keeps its `{` on a later line (within two), and then the header line holds no `;`.
    lines = source.splitlines()
    code = [text.partition('//')[0] for text in lines]
    named = [i for i, text in enumerate(code) if re.search(r'\b' + re.escape(owner) + r'\s*\(', text)]
    hits = [i for i in named if '{' in code[i]] or [i for i in named if ';' not in code[i] and any('{' in c for c in code[i + 1:i + 3])]
    if len(hits) != 1: return False
    start = hits[0]; depth = 0; opened = False
    for i in range(start, len(lines)):
        depth += code[i].count('{') - code[i].count('}')
        opened = opened or '{' in code[i]
        if opened and depth <= 0: return start + 1 <= line <= i + 1
    return False

def verify(row, edges, source, main):
    errors = []
    if main and 'def' in row.get('historical_control', {}):
        row = row | {'def': row['historical_control']['def']}
    if not owner_contains(source, row['owner'], row['def']['line']): errors.append('def outside owner or owner ambiguous')
    # Section 11: a Use->Def argument-binding edge (`from.access == "use"`) is legitimate, belongs to the parity class and is invisible
    # to every check below; any other edge must be def -> use.
    for e in edges:
        if e['from'].get('access') == 'use': continue
        if e['from'].get('access') != 'def' or e['to'].get('access') != 'use': errors.append('invalid access kinds'); break
    edges = [e for e in edges if e['from'].get('access') == 'def']
    for read in row['xread'] + row['reads']:
        if read in row['reads'] or read.get('use'):
            # Two-state guard (contract section 9): the edge must exist in both states, with the label of the state under test.
            label = (read['guard_main'] if main else read['guard_fixed']) if 'guard_main' in read else read.get('guard', 'exact')
            if not check_set(matches(edges, row, read['line']), label, row['kill_line']): errors.append(f"read guard at line {read['line']}")
    if row.get('id') == 'T064' and row.get('tag') == 'EFFECT':
        control = row['historical_control']
        # This single-source fixture identifies t064 by its source lines.
        # Select the entire population before testing bytes, labels or multiplicity.
        filename = row['case'] + '.' + EXT[row['lang']]
        origin_lines = (control['def_line'], row['def']['line'])
        def geometry(node):
            return (node.get('file'), node['line'], node.get('start_byte'), node.get('end_byte'))

        population = Counter((geometry(e['from']), geometry(e['to']), e.get('confidence'),
                              e.get('doubt'), e.get('kill_line')) for e in edges
                             if e['from']['line'] in origin_lines
                             and e['to']['line'] == row['use_line'] and e['to'].get('access') == 'use'
                             and all(e[s]['path'] == {'base': row['path'], 'fields': []} for s in ('from', 'to')))

        def expected_edge(bounds, line, label, kill):
            return ((filename, line, *bounds['from']), (filename, row['use_line'], *bounds['to']),
                    'exact' if label == 'exact' else 'nameonly', None if label == 'exact' else label, kill)

        expected = Counter([expected_edge(control['endpoint_bytes'], control['def_line'],
                                          control['main'] if main else control['after'],
                                          None if main else control['kill_line'])])
        if not main:
            expected[expected_edge(row['endpoint_bytes'], row['def']['line'],
                                   row['expect_provisional'], row['kill_line'])] += 1
        if population != expected:
            errors.append(f'decision 32 edge population: missing {expected-population}, extra {population-expected}')
        return errors
    target = matches(edges, row, row['use_line'])
    endpoint_row = row
    endpoint_bytes = row.get('endpoint_bytes')
    if row.get('id') == 'W032':
        # The original published PIN lacks the geometry carried by the staged
        # EFFECT row. The equal-width amendment gives both the same endpoints.
        record = w032_record()
        endpoint_row = record['annotation']
        endpoint_bytes = record['fixed']['endpoint_bytes']
    if endpoint_bytes is not None:
        filename = endpoint_row['case'] + '.' + EXT[endpoint_row['lang']]
        target = [e for e in target if all(e[side].get('file') == filename and
                                           [e[side].get('start_byte'), e[side].get('end_byte')] == bounds
                                           for side, bounds in endpoint_bytes.items())]
    if row['tag'] == 'EFFECT':
        if 'use_start_byte' in row:
            target = [e for e in target if e['to'].get('start_byte') == row['use_start_byte']]
        if not main:
            for read in row['xread']:
                if fabricated_at(edges, row, read):
                    errors.append(f"fabricated def remains at line {read['line']}")
        control = row['historical_control']
        label = control['label'] if main else row['expect_provisional']
        kill = control['kill_line'] if main else row['kill_line']
        confidence = 'exact' if label == 'exact' else 'nameonly'
        if not check_set(target, label, kill) or any(
                e.get('confidence') != confidence or e.get('kill_line') != kill for e in target):
            errors.append(f"decision {decision_number(row['id'])} target edge mismatch")
    elif main and row['tag'] == 'RED' and row['kind'] == 'missing-def':
        if target: errors.append('missing-def target present on main')
    elif main and row['tag'] == 'RED' and row['kind'] == 'x-read':
        for read in row['xread']:
            fabricated = fabricated_at(edges, row, read)
            if not fabricated or (not read.get('use') and not any(e['to']['line'] > read['line'] and path_name(e['to']['path']) == row['path'] for e in fabricated)): errors.append(f"fabricated def absent at line {read['line']}")
            main_label = row.get('main', 'killed')
            main_kill = row['kill_line'] if 'main' in row else read['line']
            if not check_set(target, main_label, main_kill): errors.append(f"restoration does not match main={main_label} at line {read['line']}")
    elif row['kind'] == 'span':
        errors.append('span assertions require the Rust span invariant test')
    else:
        for read in row['xread']:
            if fabricated_at(edges, row, read): errors.append(f"fabricated def remains at line {read['line']}")
        if not check_set(target, row.get('expect', row.get('expect_provisional')), row['kill_line']): errors.append('target edge mismatch')
    return errors

def advisory(row, main):
    return not main and 'expect_provisional' in row and row['tag'] != 'EFFECT'


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--prism', required=True)
    parser.add_argument('--rows', required=True)
    parser.add_argument('--expect-main', action='store_true')
    parser.add_argument('--routing', help='complete mixed-state L2 manifest')
    parser.add_argument('--span-rows', default=str(HERE / 'span_rows.jsonl'))
    parser.add_argument('--strict-provisional', action='store_true', help='count a failing provisional row (a generated post-fix label) as a failure')
    parser.add_argument('--span-probe', help='compiled span_probe.rs linked to the tested Prism library')
    args = parser.parse_args()
    if args.routing and args.expect_main: parser.error('choose --routing or --expect-main')
    route = load_routing(args.routing) if args.routing else None
    rows = [json.loads(line) for line in Path(args.rows).read_text().splitlines() if line.strip()]
    complete = Path(args.rows).resolve() == HERE / 'rows.jsonl' and (HERE / 'anchors.json').exists()
    completed = route['completed'] if route else load_lock('completed_slices.json')['completed']
    entries = load_effects(HERE, completed=completed, subset_ids=None if complete else {r['id'] for r in rows})
    rows = check_rows(rows, entries, published=True, complete=complete)
    groups = defaultdict(list)
    for row in rows: groups[(row['lang'], row['case'])].append(row)
    passed = failed = prov_passed = prov_failed = 0
    for (lang, case), group in sorted(groups.items()):
        fixture = HERE / lang / (case + '.' + EXT[lang])
        source = fixture.read_text()
        with tempfile.TemporaryDirectory(prefix='xread-') as temp:
            shutil.copyfile(fixture, Path(temp) / fixture.name)
            env = dict(os.environ, PRISM_EDGES_BYTES='1')
            proc = subprocess.run([args.prism, 'nav', '--no-cache', 'dfg-stats', '--repo', temp, '--edges'], text=True, capture_output=True, env=env)
        if proc.returncode:
            print(f'{lang}/{case}: prism failed: {proc.stderr}', file=sys.stderr)
            failed += len(group); continue
        try: edges = [json.loads(line) for line in proc.stdout.splitlines() if line.strip()]
        except json.JSONDecodeError as exc:
            print(f'{lang}/{case}: invalid JSON: {exc}', file=sys.stderr)
            failed += len(group); continue
        for row in group:
            main_state = route['rows'][row['id']] == 'main' if route else args.expect_main
            errors = verify(row, edges, source, main_state)
            provisional = advisory(row, main_state) and not args.strict_provisional
            if errors:
                if provisional: prov_failed += 1; print(f"PROV-FAIL {row['id']}: {'; '.join(errors)}")
                else: failed += 1; print(f"FAIL {row['id']}: {'; '.join(errors)}")
            else:
                if provisional: prov_passed += 1; print(f"PROV-PASS {row['id']}")
                else: passed += 1; print(f"PASS {row['id']}")
    span_rows = [json.loads(line) for line in Path(args.span_rows).read_text().splitlines() if line.strip()]
    span_groups = defaultdict(list)
    for row in span_rows: span_groups[row['case']].append(row)
    for case, group in sorted(span_groups.items()):
        if not args.span_probe:
            for row in group: print(f"FAIL {row.get('id', case)}: span probe required")
            failed += len(group)
            continue
        lang, stem = case.split('/', 1)
        fixture = HERE / lang / (stem + '.' + EXT[lang])
        proc = subprocess.run([args.span_probe, str(fixture)], text=True, capture_output=True)
        if proc.returncode:
            print(f'{case}: span probe failed: {proc.stderr}', file=sys.stderr)
            failed += len(group)
            continue
        spans = set()
        for line in proc.stdout.splitlines():
            parts = line.split('\t', 4)
            if len(parts) != 5: raise ValueError(f'invalid span output: {line}')
            spans.add((int(parts[0]), int(parts[1]), int(parts[2]), ast.literal_eval(parts[3])))
        for row in group:
            key = (row['line'], row['start_byte'], row['end_byte'], row['path_text'])
            main_state = route['spans'][row['id']] == 'main' if route else args.expect_main
            ok = (key in spans) == main_state
            if ok: passed += 1; print(f"PASS {row.get('id', case)}")
            else: failed += 1; print(f"FAIL {row.get('id', case)}: unexpected span presence")
    print(f'{passed} passed, {failed} failed' + (f'; provisional (not gating): {prov_passed} pass, {prov_failed} fail' if prov_passed or prov_failed else ''))
    return 0 if rows and not failed else 1

if __name__ == '__main__': sys.exit(main())
