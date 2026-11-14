#!/usr/bin/env python3
"""Generate edge obligations from end-of-line fixture markers."""
import json
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
MARK = re.compile(r'@(\w+):(O|D|X|N|R|K|U)(?=\s|:|$)')
TOKEN = re.compile(r'(?<![A-Za-z0-9_]){}(?![A-Za-z0-9_])')

def generate():
    rows = []
    for lang, ext in [('c', 'c'), ('cpp', 'cpp'), ('java', 'java')]:
        for fixture in sorted((HERE / lang).glob('*.' + ext)):
            source = fixture.read_text()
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
                        m = re.fullmatch(r'([^\s#]+)(?:\s+tok=(\S+?)(?:#(\d+))?|#(\d+))?(?:\s+guard=(exact|sameline|cfg_incomplete|alias_unstable|call_nameonly))?', arg)
                        if not m: raise ValueError(f'{fixture}:{line_no}: invalid {typ} {rid}: {arg}')
                        path, spell, n1, n2, guard = m.groups()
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
                            if guard: item['guard'] = guard
                            if typ in ('X','N'):
                                item['use'] = typ == 'X'
                                rec['xread'].append(item)
                            else: rec['reads'].append(item)
                offset += len(line.encode())
            for rid, rec in records.items():
                if not rec.get('uses') or 'def' not in rec or not rec.get('owner') or 'path' not in rec: raise ValueError(f'{fixture}: incomplete row {rid}')
                for line_no, label, tag, kind, why, main_label in rec['uses']:
                    if tag == 'RED' and kind not in ('missing-def', 'span') and not rec['xread']: raise ValueError(f'{fixture}: RED {rid} lacks X/N')
                    if label == 'killed' and 'kill_line' not in rec: raise ValueError(f'{fixture}: missing K for {rid}')
                    rows.append({'lang': lang, 'case': fixture.stem, 'id': rid, 'tag': tag, 'kind': kind, 'path': rec['path'], 'def': rec['def'], 'use_line': line_no, 'expect': label, 'kill_line': rec.get('kill_line'), 'xread': rec['xread'], 'reads': rec['reads'], 'owner': rec['owner'], 'why': why, **({'main': main_label} if main_label else {})})
    return rows

if __name__ == '__main__':
    try:
        rows = generate()
        (HERE / 'rows.jsonl').write_text(''.join(json.dumps(row, separators=(',', ':')) + '\n' for row in rows))
        print(f'{len(rows)} rows')
    except ValueError as exc:
        sys.exit(str(exc))
