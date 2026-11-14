#!/usr/bin/env python3
"""Check edge obligations against a Prism binary, with one process per case."""
import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from collections import defaultdict
from pathlib import Path

HERE = Path(__file__).resolve().parent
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

def check_set(edges, label, kill=None):
    return not edges if label == 'absent' else bool(edges) and all(label_matches(e, label, kill) for e in edges)

def owner_contains(source, owner, line):
    # Fail closed if the owner's header or its closing brace cannot be located.
    lines = source.splitlines()
    hits = [i for i, text in enumerate(lines) if re.search(r'\b' + re.escape(owner) + r'\s*\(', text.partition('//')[0]) and '{' in text.partition('//')[0]]
    if len(hits) != 1: return False
    start = hits[0]; depth = 0
    for i in range(start, len(lines)):
        code = lines[i].partition('//')[0]
        depth += code.count('{') - code.count('}')
        if depth <= 0: return start + 1 <= line <= i + 1
    return False

def verify(row, edges, source, main):
    errors = []
    if not owner_contains(source, row['owner'], row['def']['line']): errors.append('def outside owner or owner ambiguous')
    for e in edges:
        if e['from'].get('access') != 'def' or e['to'].get('access') != 'use': errors.append('invalid access kinds'); break
    for read in row['xread'] + row['reads']:
        if read in row['reads'] or read.get('use'):
            if not check_set(matches(edges, row, read['line']), 'exact'): errors.append(f"read guard at line {read['line']}")
    target = matches(edges, row, row['use_line'])
    if main and row['tag'] == 'RED' and row['kind'] == 'missing-def':
        if target: errors.append('missing-def target present on main')
    elif main and row['tag'] == 'RED' and row['kind'] == 'x-read':
        for read in row['xread']:
            fabricated = [e for e in edges if path_name(e['from']['path']) == row['path'] and e['from']['line'] == read['line'] and e['from'].get('start_byte') == read['start_byte']]
            if not fabricated or (not read.get('use') and not any(e['to']['line'] > read['line'] and path_name(e['to']['path']) == row['path'] for e in fabricated)): errors.append(f"fabricated def absent at line {read['line']}")
            if not check_set(target, 'killed', read['line']): errors.append(f"restoration not killed at line {read['line']}")
    elif row['kind'] == 'span':
        errors.append('span assertions require the Rust span invariant test')
    else:
        for read in row['xread']:
            if any(path_name(e['from']['path']) == row['path'] and e['from']['line'] == read['line'] and e['from'].get('start_byte') == read['start_byte'] for e in edges): errors.append(f"fabricated def remains at line {read['line']}")
        if not check_set(target, row['expect'], row['kill_line']): errors.append('target edge mismatch')
    return errors

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--prism', required=True)
    parser.add_argument('--rows', required=True)
    parser.add_argument('--expect-main', action='store_true')
    args = parser.parse_args()
    rows = [json.loads(line) for line in Path(args.rows).read_text().splitlines() if line.strip()]
    groups = defaultdict(list)
    for row in rows: groups[(row['lang'], row['case'])].append(row)
    passed = failed = 0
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
            errors = verify(row, edges, source, args.expect_main)
            if errors:
                failed += 1; print(f"FAIL {row['id']}: {'; '.join(errors)}")
            else:
                passed += 1; print(f"PASS {row['id']}")
    print(f'{passed} passed, {failed} failed')
    return 0 if rows and not failed else 1

if __name__ == '__main__': sys.exit(main())
