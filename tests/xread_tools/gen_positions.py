#!/usr/bin/env python3
"""Generate the layer-1 position rows (positions.jsonl) of the #818 X-READ matrix.

A position row is ONE source token of a fixture with
  - its cell key (cellprobe.rs: the walk situation, lang|capture_root|parent.field|leaf_kind|eval|mask|text_class|co_walk),
  - main's span state, MEASURED (state exact | wide | overlap | none, and the paths of the covering spans),
  - a truth label with role and basis (truth.py: clang for C/C++, the javac-rule for Java, the lexer for literals and comments),
  - its authored provenance (marker letters, edge-row ids and the old authored RED/GREEN/PIN tag, kept for the disagreement report only).
The verdict RED/GREEN/PIN/QUARANTINED is NOT stored: it is derived from truth + policy.json + main state (verdict.py, mirrored by
tests/ast/xread_positions_test.rs).

Sources of positions: the X/N/R/D markers of the fixtures (as gen_rows.py reads them), positions_manual.jsonl (scenarios the edge
channel refused or only partly covers) and the 52 span obligations of span_rows.jsonl (a span that is exactly one token merges into
that token's row; the others are `kind: span` rows, judged over the tokens they cover).

usage: gen_positions.py --bins DIR [--check]     DIR holds span_probe, cellprobe, truth_java (build_tools.sh).
       --check compares with the committed positions.jsonl and exits 1 on a difference (no write).
"""
import argparse
import json
import re
import subprocess
import sys
from collections import Counter, defaultdict
from pathlib import Path

import truth
import verdict
import policy_context

from fixture_root import fixture_root

HERE = fixture_root()
import gen_rows  # noqa: E402  (marker grammar shared with the edge generator)

EXT = {'c': 'c', 'cpp': 'cpp', 'java': 'java'}
SEVERITY = {'WRITE': 0, 'ESCAPE': 1, 'READ': 2, 'UNEVAL': 3, 'NONVAR': 4}
STORE_ROLES = ('deref-store-base', 'arrow-store-base', 'subscript-store-base', 'store-operand', 'target-callee', 'callee', 'update-nested-init', 'update-nested-expr')
DECLISH = ('decl-name', 'decl-name-binding', 'decl-name-pattern', 'decl-name-cond', 'decl-name-noinit', 'decl-name-rangefor',
           'decl-name-catch', 'param-name', 'assign-target', 'assign-target-partial', 'assign-nested-init')


def fixtures():
    for lang in ('c', 'cpp', 'java'):
        for p in sorted((HERE / lang).glob('*.' + EXT[lang])):
            yield lang, p


def rel(p):
    return f'{p.parent.name}/{p.stem}'


# ------------------------------------------------------------------ marker positions

def token_hit(code, spell, occurrence, what):
    found = list(re.finditer(gen_rows.TOKEN.pattern.format(re.escape(spell)), code))
    if occurrence is None:
        if len(found) != 1:
            raise ValueError(f'{what}: ambiguous token {spell}')
        occurrence = 1
    if not 1 <= occurrence <= len(found):
        raise ValueError(f'{what}: no occurrence {spell}#{occurrence}')
    return found[occurrence - 1]


def marker_positions(path):
    """Yield dicts {line, start, end|None, typ, rid, path, spell} for every X/N/R/D marker (D without a token has start None)."""
    source = path.read_text()
    offset = 0
    for line_no, line in enumerate(source.splitlines(keepends=True), 1):
        code, sep, comment = line.partition('//')
        marks = list(gen_rows.MARK.finditer(comment)) if sep else []
        for index, mark in enumerate(marks):
            rid, typ = mark.groups()
            if typ not in ('X', 'N', 'R', 'D'):
                continue
            arg = comment[mark.end():marks[index + 1].start() if index + 1 < len(marks) else len(comment)].strip()
            m = re.fullmatch(r'([^\s#]+)(?:\s+tok=(\S+?)(?:#(\d+))?|#(\d+))?((?:\s+guard(?:_main|_fixed)?=\w+)*)', arg)
            occurrence = (m.group(3) or m.group(4)) if m else None
            spell = m.group(2) if m else None
            pth = m.group(1)
            pinned = typ != 'D' or spell is not None or occurrence is not None
            start = end = None
            if pinned:
                spell = spell or re.split(r'[.\[]', pth)[0]
                hit = token_hit(code, spell, int(occurrence) if occurrence else None, f'{path}:{line_no} {rid}')
                start = offset + len(code[:hit.start()].encode())
                end = offset + len(code[:hit.end()].encode())
            yield dict(line=line_no, start=start, end=end, typ=typ, rid=rid, path=pth, spell=spell or re.split(r'[.\[]', pth)[0])
        offset += len(line.encode())


def manual_positions(fixture_rel, path):
    source = path.read_bytes()
    lines = source.split(b'\n')
    starts = [0]
    for ln in lines:
        starts.append(starts[-1] + len(ln) + 1)
    for m in MANUAL.get(fixture_rel, []):
        text = lines[m['line'] - 1].decode()
        code = text.partition('//')[0] if '"""' not in text else text
        hit = token_hit(code, m['tok'], m['nth'], f"{fixture_rel}:{m['line']} {m['id']}")
        start = starts[m['line'] - 1] + len(code[:hit.start()].encode())
        yield dict(line=m['line'], start=start, end=start + len(m['tok'].encode()), typ='M', rid=m['id'], path=m['tok'], spell=m['tok'], note=m.get('note', ''))


# ------------------------------------------------------------------ tool runs

def run_cellprobe(bins, files):
    out = subprocess.run([str(bins / 'cellprobe'), *map(str, files)], env={'XINV_MODE': 'leaves', 'PATH': '/usr/bin:/bin'}, text=True, capture_output=True, check=True).stdout
    leaves = defaultdict(list)
    for line in out.splitlines():
        r = json.loads(line)
        if r['rec'] == 'leaf':
            leaves[r['f']].append(r)
    return leaves


def cell_key(r):
    return '|'.join([r['lang'], r['root'], f"{r['parent']}.{r['field']}", r['lk'], r['ev'], r['mask'], r['tc'], r['co']])


def cells_at(leaves, start, end):
    ex = [r for r in leaves if r['s'] == start and r['e'] == end]
    if not ex:
        ex = [r for r in leaves if r['s'] < end and r['e'] > start]
        # keep the tightest enclosing leaves
        if ex:
            width = min(r['e'] - r['s'] for r in ex)
            ex = [r for r in ex if r['e'] - r['s'] == width]
    return ex


def spans_of(bins, path):
    out = subprocess.run([str(bins / 'span_probe'), '--root', str(path)], text=True, capture_output=True, check=True).stdout
    spans = set()
    for line in out.splitlines():
        a = line.split('\t', 4)
        spans.add((int(a[1]), int(a[2]), json.loads(a[3])))
    return sorted(spans)


def main_state(spans, start, end, text):
    """exact: a span with exactly the token's range; wide: a span containing it; overlap: a span that only intersects it; none."""
    cover = [(s, e, p) for s, e, p in spans if s < end and start < e]
    exact = [c for c in cover if (c[0], c[1]) == (start, end)]
    wide = [c for c in cover if c[0] <= start and end <= c[1] and (c[0], c[1]) != (start, end)]
    state = 'exact' if exact else 'wide' if wide else 'overlap' if cover else 'none'
    return {'state': state, 'paths': sorted({p for _, _, p in cover})}


def pick_truth(found):
    labels = sorted({(o['label'], o['role'], o.get('uneval'), o.get('inner')) for o in found}, key=lambda t: (SEVERITY[t[0]], t[1]))
    first = next(o for o in found if (o['label'], o['role'], o.get('uneval'), o.get('inner')) == labels[0])
    return first, len(labels) > 1


def truth_subrole(occ):
    """Preserve conditional/read-write subroles as well as UNEVAL's inner label."""
    if occ.get('uneval'):
        return f"{occ['uneval']}:{occ.get('inner')}"
    return occ.get('sub')


# ------------------------------------------------------------------ main

MANUAL = defaultdict(list)


def authored_rows(root):
    from s1a_l2_effects import check_rows, load_effects
    entries = load_effects(root)
    rows = [json.loads(line) for line in (root / 'rows.jsonl').read_text().splitlines()]
    check_rows(rows, entries)
    # L1 provenance follows the original markers on the declaration positions.
    return {r['id']: entries[r['id']]['annotation'] if r['id'] in entries else r for r in rows}


def build(bins):
    for l in (HERE / 'positions_manual.jsonl').read_text().splitlines():
        m = json.loads(l)
        MANUAL[m['fixture']].append(m)
    rows = authored_rows(HERE)
    span_rows = [json.loads(l) for l in (HERE / 'span_rows.jsonl').read_text().splitlines()]
    files = [p for _, p in fixtures()]
    leaves_all = run_cellprobe(bins, files)
    positions = {}      # (fixture, start, end) -> position dict
    unresolved = []
    stats = Counter()
    for lang, p in fixtures():
        f = rel(p)
        occs = truth.label_file(p, str(bins / 'truth_java'))
        spans = spans_of(bins, p)
        leaves = leaves_all.get(str(p), [])
        src = p.read_bytes()
        syntax = policy_context.contexts(p) if lang != 'java' else {}

        def context_for(o):
            c = dict(syntax.get((o['start'], o['end']), {}))
            recs = cells_at(leaves, o['start'], o['end'])
            if lang == 'java':
                c.update(policy_context.java_member_context(o, recs))
            # Java and clang-hidden operands retain their unambiguous syntactic
            # role/detail when no AST occurrence is exposed at the source bytes.
            if not c and o['role'].startswith('update-'):
                c = {'form': 'path-update' if 'partial' in o.get('detail', '') else 'plain-update',
                     'declaration': o['role'] == 'update-nested-init'}
            if lang != 'java' and o['role'] == 'decl-name':
                if recs and (any(r['parent'] == 'function_declarator' for r in recs) or
                             not any('declaration' in r['root'] or 'init_declarator' in r['root'] for r in recs)):
                    c['misparsed'] = True
            return c

        def add(item, how):
            start, end = item['start'], item['end']
            key = (f, start, end)
            pos = positions.get(key)
            if pos is None:
                text = src[start:end].decode(errors='replace')
                found = truth.lookup(occs, start, end)
                if found:
                    t, conflict = pick_truth(found)
                    tr = dict(truth=t['label'], role=t['role'], basis=t['basis'])
                    tr['policy_context'] = context_for(t)
                    if truth_subrole(t):
                        tr['sub'] = truth_subrole(t)
                    if t.get('detail'):
                        tr['detail'] = t['detail']
                    if conflict:
                        tr['conflict'] = sorted({f"{o['label']}|{o['role']}" for o in found})
                else:
                    tr = dict(truth='NONVAR', role='no-occurrence', basis='no-variable-occurrence-at-range')
                recs = cells_at(leaves, start, end)
                keys = sorted({cell_key(r) for r in recs})
                rooted = [cell_key(r) for r in recs if not r['root'].startswith('NONE')]
                pos = dict(fixture=f, lang=lang, kind='token', line=item['line'], start=start, end=end, text=text,
                           cell=(rooted or keys or [None])[0], cells=keys,
                           main=main_state(spans, start, end, text), **tr, rows=[], markers=[], authored=[], manual=[], span_ids=[])
                positions[key] = pos
            pos['markers'].append(how['typ']) if how['typ'] not in pos['markers'] else None
            if how['typ'] == 'M':
                pos['manual'].append(how['rid'])
            else:
                if how['rid'] not in pos['rows']:
                    pos['rows'].append(how['rid'])
            return pos

        for mk in marker_positions(p):
            if mk['start'] is None:
                # a real-def marker without a token: the declaration, parameter or assignment of the path's base name on that line
                cands = [o for o in occs if o['line'] == mk['line'] and o['text'] == mk['spell'] and not o.get('range_only')]
                # prefer the token that writes or declares the name, then a store-base proxy or call-shaped target, then any occurrence
                for pref in (lambda o: o['role'] in DECLISH, lambda o: o['label'] == 'WRITE', lambda o: o['role'] in STORE_ROLES):
                    narrowed = [o for o in cands if pref(o)]
                    if narrowed:
                        cands = narrowed
                        break
                if not cands:
                    unresolved.append(f"{f}:{mk['line']} {mk['rid']} D {mk['path']}: no token spelled {mk['spell']}")
                    continue
                cands.sort(key=lambda o: o['start'])
                mk = dict(mk, start=cands[0]['start'], end=cands[0]['end'], inferred=len(cands) > 1)
            add(mk, mk)
        for mk in manual_positions(f, p):
            add(mk, mk)
        # authored provenance
        for pos in [x for k, x in positions.items() if k[0] == f]:
            for rid in pos['rows']:
                r = rows.get(rid)
                if not r:
                    continue
                kinds = set()
                for typ in pos['markers']:
                    pass
                pos['authored'].append({'row': rid, 'tag': r['tag'], 'kind': r['kind']})
        # span rows of this fixture
        for sr in [s for s in span_rows if s['case'] == f]:
            start, end = sr['start_byte'], sr['end_byte']
            key = (f, start, end)
            if key in positions:
                positions[key]['span_ids'].append(sr['id'])
                stats['span_row_merged_into_token'] += 1
                continue
            covered = []
            for o in occs:
                if o.get('range_only') or not (start <= o['start'] and o['end'] <= end):
                    continue
                c = dict(text=o['text'], start=o['start'], end=o['end'], truth=o['label'], role=o['role'])
                c['policy_context'] = context_for(o)
                if truth_subrole(o):
                    c['sub'] = truth_subrole(o)
                covered.append(c)
            present = any((s, e, pth) == (start, end, sr['path_text']) for s, e, pth in spans)
            positions[key] = dict(fixture=f, lang=lang, kind='span', line=sr['line'], start=start, end=end,
                                  text=src[start:end].decode(errors='replace'), path=sr['path_text'], span_ids=[sr['id']],
                                  main={'present': present}, covered=covered, rows=[], markers=['S'], authored=[{'row': sr['id'], 'tag': 'RED', 'kind': 'span'}], manual=[])
    return positions, unresolved, stats, rows


def finish(positions):
    out = []
    for key in sorted(positions, key=lambda k: (k[0], k[1], k[2])):
        pos = positions[key]
        if pos['kind'] == 'token':
            pos['policy_key'] = verdict.policy_key(pos['truth'], pos['role'], pos.get('sub'), pos.get('policy_context'))
        else:
            for c in pos['covered']:
                c['policy_key'] = verdict.policy_key(c['truth'], c['role'], c.get('sub'), c.get('policy_context'))
        pos['id'] = f"{key[0]}@{key[1]}" + (f"-{key[2]}" if pos['kind'] == 'span' else '')
        out.append(pos)
    return out


def check_rows_cover_edge_rows(positions, rows):
    """Every marked occurrence of rows.jsonl (xread, reads and pinned defs) is a position row."""
    have = {(k[0].split('/')[0], k[0].split('/')[1], k[1], k[2]) for k in positions if positions[k]['kind'] == 'token'}
    missing = []
    for r in rows.values():
        for it in r['xread'] + r['reads']:
            if it['start_byte'] is not None and (r['lang'], r['case'], it['start_byte'], it['end_byte']) not in have:
                missing.append((r['id'], it['line'], it['start_byte']))
    return missing


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--bins', required=True, help='directory with span_probe, cellprobe, truth_java')
    ap.add_argument('--check', action='store_true')
    args = ap.parse_args()
    bins = Path(args.bins)
    positions, unresolved, stats, rows = build(bins)
    missing = check_rows_cover_edge_rows(positions, rows)
    if missing:
        sys.exit(f'edge-row markers without a position row: {missing[:10]}')
    out = finish(positions)
    text = ''.join(json.dumps(p, separators=(',', ':'), sort_keys=True) + '\n' for p in out)
    target = HERE / 'positions.jsonl'
    if args.check:
        sys.exit(0 if target.read_text() == text else 'positions.jsonl differs from the regenerated rows')
    target.write_text(text)
    (HERE / 'positions_unresolved.txt').write_text(''.join(u + '\n' for u in unresolved))
    print(f'{len(out)} position rows ({Counter(p["kind"] for p in out)}); unresolved D markers: {len(unresolved)}; {dict(stats)}')


if __name__ == '__main__':
    main()
