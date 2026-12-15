#!/usr/bin/env python3
"""Generate edge obligations from end-of-line fixture markers."""
import argparse
import json
import os
import re
import subprocess
import sys
from pathlib import Path

from fixture_root import fixture_root
from s1a_l2_effects import check_rows, load_effects

HERE = fixture_root()
MARK = re.compile(r'@(\w+):(O|D|X|N|R|K|U)(?=\s|:|$)')
TOKEN = re.compile(r'(?<![A-Za-z0-9_]){}(?![A-Za-z0-9_])')

GUARD_LABELS = 'exact|sameline|killed|cfg_incomplete|alias_unstable|call_nameonly'
OPTION = re.compile(r'\s+(guard|guard_main|guard_fixed)=(' + GUARD_LABELS + r')(?=\s|$)')

def twin_shaped(code, spell):
    """A bare `= SPELL` initialiser or right-hand side (G24): the declared or assigned name aliases the read, so its
    alias twin can coalesce with, and hide, a byte-keyed absence at the read."""
    return re.search(r'(?<![=!<>+\-*/%&|^])=\s*[(&*]*\s*' + TOKEN.pattern.format(re.escape(spell)) + r'\s*\)*\s*[;,)]', code) is not None

def hygiene(probe, fixture):
    """Run `span_probe --owners` (tree-sitter facts of the product's own parser) and return (owners, statements)."""
    if not probe: raise ValueError('G27 needs the compiled span probe: pass --probe PATH or set XREAD_SPAN_PROBE (see README)')
    out = subprocess.run([probe, '--owners', str(fixture)], text=True, capture_output=True)
    if out.returncode: raise ValueError(f'{fixture}: span probe failed: {out.stderr.strip()}')
    owners, stmts = [], []
    for line in out.stdout.splitlines():
        kind, *nums = line.split('\t')
        (owners if kind == 'owner' else stmts).append(tuple(int(n) for n in nums))
    return owners, stmts

def check_hygiene(fixture, rid, rec, owners, stmts, lines):
    """G27: the owner of a row holds at least two statements and no parse error, and every read marker sits on the
    first line of its innermost statement."""
    inside = [o for o in owners if o[0] <= rec['def']['line'] <= o[1]]
    if not inside: raise ValueError(f'{fixture}: G27 {rid}: no function holds the def line {rec["def"]["line"]}')
    start, end, errors, count = min(inside, key=lambda o: o[1] - o[0])
    if errors: raise ValueError(f'{fixture}: G27 {rid}: owner at lines {start}-{end} has {errors} parse error node(s)')
    if count < 2: raise ValueError(f'{fixture}: G27 {rid}: owner at lines {start}-{end} holds {count} statement(s), needs at least 2')
    for item in rec['xread'] + rec['reads']:
        if item['start_byte'] is None: continue
        around = [s for s in stmts if s[1] <= item['start_byte'] and item['end_byte'] <= s[2]]
        if not around: raise ValueError(f'{fixture}:{item["line"]}: G27 {rid}: marker is not inside any statement')
        first = min(around, key=lambda s: s[2] - s[1])[0]
        if first != item['line']: raise ValueError(f'{fixture}:{item["line"]}: G27 {rid}: marker is not on its statement\'s first line ({first})')

def apply_anchors(rows):
    """Layer 2: the anchors of anchors.json keep their hand-asserted `expect`; every other row's `expect` (a label predicted after the
    fix) becomes the generated, provisional `expect_provisional`. An anchor whose regenerated expect, kill_line or main label differs
    from the frozen decision is refused, so a marker edit can never re-bless it."""
    frozen = HERE / 'anchors.json'
    # An isolated generator fixture can omit the frozen anchor inventory.
    anchors = {a['id']: a for a in json.loads(frozen.read_text())['anchors']} if frozen.exists() else {}
    ids = {r['id'] for r in rows}
    missing = sorted(set(anchors) - ids)
    if missing: raise ValueError(f'anchors without a row: {missing}')
    for row in rows:
        a = anchors.get(row['id'])
        if a is None:
            row['expect_provisional'] = row.pop('expect')
            continue
        for key in ('expect', 'kill_line', 'path', 'use_line'):
            if row.get(key) != a[key]: raise ValueError(f"anchor {row['id']} drifted: {key} is {row.get(key)!r}, anchors.json freezes {a[key]!r}")
        if row.get('main') != a.get('main'): raise ValueError(f"anchor {row['id']} drifted: main is {row.get('main')!r}, anchors.json freezes {a.get('main')!r}")
        row['anchor'] = True
    return rows

def generate(probe=None, *, completed=()):
    rows = []
    for lang, ext in [('c', 'c'), ('cpp', 'cpp'), ('java', 'java')]:
        for fixture in sorted((HERE / lang).glob('*.' + ext)):
            source = fixture.read_text()
            owners, stmts = hygiene(probe, fixture)
            records = {}
            offset = 0
            owner = None
            for line_no, line in enumerate(source.splitlines(keepends=True), 1):
                code, sep, comment = line.partition('//')
                if lang == 'java':
                    match = re.match(r'^\s+[\w<>\[\], ]+\s+(\w+)\s*\(', code)
                else:
                    match = re.match(r'^[A-Za-z_].*?\b([A-Za-z_]\w*)\s*\(', code)
                if match:
                    owner = match.group(1)
                marks = list(MARK.finditer(comment)) if sep else []
                for index, mark in enumerate(marks):
                    rid, typ = mark.groups()
                    arg = comment[mark.end():marks[index + 1].start() if index + 1 < len(marks) else len(comment)].strip()
                    rec = records.setdefault(rid, {'xread': [], 'reads': [], 'uses': [], 'owner': owner})
                    if typ == 'O':
                        rec['owner'] = arg
                    elif typ == 'K':
                        if 'kill_line' in rec: raise ValueError(f'{fixture}:{line_no}: duplicate K {rid}')
                        rec['kill_line'] = line_no
                    elif typ == 'U':
                        parts = arg.lstrip(':').split(':')
                        if len(parts) != 3 or '/' not in parts[1]: raise ValueError(f'{fixture}:{line_no}: invalid U {rid}')
                        label, tagkind, why = parts
                        why_parts = why.split()
                        main_opts = [x[5:] for x in why_parts if x.startswith('main=')]
                        if len(main_opts) > 1 or (main_opts and (len(why_parts) < 2 or main_opts[0] not in {'exact','sameline','killed','cfg_incomplete','alias_unstable','call_nameonly','absent'})): raise ValueError(f'{fixture}:{line_no}: invalid main exception {rid}')
                        tag, kind = tagkind.split('/', 1)
                        if label not in {'exact','sameline','killed','cfg_incomplete','alias_unstable','call_nameonly','absent'} or tag not in {'RED','GREEN','PIN'} or kind not in {'x-read','missing-def','guard','control','pin','span'}: raise ValueError(f'{fixture}:{line_no}: invalid U {rid}')
                        rec['uses'].append((line_no, label, tag, kind, why_parts[0], main_opts[0] if main_opts else None))
                    else:
                        m = re.fullmatch(r'([^\s#]+)(?:\s+tok=(\S+?)(?:#(\d+))?|#(\d+))?((?:\s+guard(?:_main|_fixed)?=\w+)*)', arg)
                        if not m: raise ValueError(f'{fixture}:{line_no}: invalid {typ} {rid}: {arg}')
                        path, spell, n1, n2, opts = m.groups()
                        explicit_tok = spell is not None
                        options = {}
                        pos = 0
                        while pos < len(opts):
                            om = OPTION.match(opts, pos)
                            if not om: raise ValueError(f'{fixture}:{line_no}: invalid guard option {rid}: {opts.strip()}')
                            if om.group(1) in options: raise ValueError(f'{fixture}:{line_no}: duplicate {om.group(1)} {rid}')
                            options[om.group(1)] = om.group(2); pos = om.end()
                        if options and typ not in ('X', 'R'): raise ValueError(f'{fixture}:{line_no}: guard options only on X/R {rid}')
                        if ('guard_main' in options) != ('guard_fixed' in options): raise ValueError(f'{fixture}:{line_no}: guard_main and guard_fixed come as a pair {rid}')
                        if 'guard' in options and 'guard_main' in options: raise ValueError(f'{fixture}:{line_no}: guard excludes guard_main/guard_fixed {rid}')
                        if rec.get('path', path) != path: raise ValueError(f'{fixture}:{line_no}: inconsistent path {rid}')
                        rec['path'] = path
                        occurrence = n1 or n2
                        pin = typ != 'D' or spell is not None or occurrence is not None
                        start = end = None
                        if pin:
                            spell = spell or re.split(r'[.\[]', path)[0]
                            matches = list(TOKEN.pattern.format(re.escape(spell)) for _ in [0])
                            found = list(re.finditer(matches[0], code))
                            if occurrence is None:
                                if len(found) != 1: raise ValueError(f'{fixture}:{line_no}: ambiguous {rid}: {spell}')
                                occurrence = '1'
                            k = int(occurrence)
                            if k < 1 or k > len(found): raise ValueError(f'{fixture}:{line_no}: missing occurrence {rid}: {spell}#{k}')
                            hit = found[k-1]
                            start = offset + len(code[:hit.start()].encode())
                            end = offset + len(code[:hit.end()].encode())
                        if typ == 'D':
                            if 'def' in rec: raise ValueError(f'{fixture}:{line_no}: duplicate D {rid}')
                            rec['def'] = {'line': line_no, 'start_byte': start}
                        else:
                            item = {'line': line_no, 'start_byte': start, 'end_byte': end}
                            item.update(options)
                            if typ in ('X','N'):
                                item['use'] = typ == 'X'
                                rec['xread'].append(item)
                                rec.setdefault('twins', []).append((line_no, spell, explicit_tok, code))
                            else: rec['reads'].append(item)
                offset += len(line.encode())
            for rid, rec in records.items():
                if not rec.get('uses') or 'def' not in rec or not rec.get('owner') or 'path' not in rec: raise ValueError(f'{fixture}: incomplete row {rid}')
                check_hygiene(fixture, rid, rec, owners, stmts, source.splitlines())
                if 'kill_line' not in rec and any(v in ('killed',) for item in rec['xread'] + rec['reads'] for v in item.values()):
                    raise ValueError(f'{fixture}: guard label killed needs a K marker for {rid}')
                if any(kind == 'x-read' and tag == 'RED' for _, _, tag, kind, _, _ in rec['uses']):
                    for line_no, spell, explicit_tok, code in rec.get('twins', []):
                        if not explicit_tok and twin_shaped(code, spell): raise ValueError(f'{fixture}:{line_no}: G24 {rid}: twin-shaped line, pin the read with tok={spell}#k')
                for line_no, label, tag, kind, why, main_label in rec['uses']:
                    if tag == 'RED' and kind not in ('missing-def', 'span') and not rec['xread']: raise ValueError(f'{fixture}: RED {rid} lacks X/N')
                    if label == 'killed' and 'kill_line' not in rec: raise ValueError(f'{fixture}: missing K for {rid}')
                    rows.append({'lang': lang, 'case': fixture.stem, 'id': rid, 'tag': tag, 'kind': kind, 'path': rec['path'], 'def': rec['def'], 'use_line': line_no, 'expect': label, 'kill_line': rec.get('kill_line'), 'xread': rec['xread'], 'reads': rec['reads'], 'owner': rec['owner'], 'why': why, **({'main': main_label} if main_label else {})})
    rows = apply_anchors(rows)
    complete = (HERE / 'anchors.json').exists()
    entries = load_effects(HERE, completed=completed, subset_ids=None if complete else {r['id'] for r in rows})
    if 'S4a' not in completed and any(r['id']=='W032' for r in rows):
        from s1a_l2_effects import load_decision
        w32 = load_decision(HERE, '11.3', 's4a_l2_w032.v1.json', {'W032'}, {'W032'})['W032']
        for i, row in enumerate(rows):
            if row['id'] == 'W032':
                if row != w32['authored']:
                    raise ValueError('W032 source annotation drift')
                rows[i] = w32['annotation']
    return check_rows(rows, entries, authored=True, complete=complete)

if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('--probe', default=os.environ.get('XREAD_SPAN_PROBE'), help='compiled span_probe.rs (default: $XREAD_SPAN_PROBE)')
    parser.add_argument('--stage-s4a', action='store_true', help='print prospective S4a obligations')
    parser.add_argument('--stage-s3b', action='store_true', help='emit S3b rows on stdout, preserving the published inventory')
    try:
        args = parser.parse_args()
        rows = generate(args.probe, completed=('S3b','S4a') if args.stage_s4a else ('S3b',) if args.stage_s3b else ())
        encoded = ''.join(json.dumps(row, separators=(',', ':')) + '\n' for row in rows)
        if args.stage_s3b or args.stage_s4a:
            sys.stdout.write(encoded)
        else:
            (HERE / 'rows.jsonl').write_text(encoded)
            print(f'{len(rows)} rows')
    except ValueError as exc:
        sys.exit(str(exc))
