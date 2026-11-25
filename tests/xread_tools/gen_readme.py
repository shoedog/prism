#!/usr/bin/env python3
"""Regenerate the inventory block of README.md (between the GENERATED markers) from the data files, so no count is hand-written.

The historical main inventory is independent of the dated S3b staging amendment outside the markers.

usage: gen_readme.py [--check]     --check exits 1 when the committed block is stale (no write)."""
import json
import re
import sys
from collections import Counter, defaultdict
from pathlib import Path

import report_positions
import verdict

from fixture_root import fixture_root

HERE = fixture_root()
BEGIN, END = '<!-- BEGIN GENERATED INVENTORY (gen_readme.py) -->', '<!-- END GENERATED INVENTORY -->'


def jl(name):
    return [json.loads(l) for l in (HERE / name).read_text().splitlines() if l.strip()]


def table(header, rows):
    out = ['| ' + ' | '.join(header) + ' |', '|' + '|'.join('---' for _ in header) + '|']
    out += ['| ' + ' | '.join(str(c).replace('|', '\\|') for c in r) + ' |' for r in rows]
    return '\n'.join(out)


def block():
    rows, spans, parity, anchors = jl('rows.jsonl'), jl('span_rows.jsonl'), jl('parity/parity_rows.jsonl'), json.loads((HERE / 'anchors.json').read_text())['anchors']
    issue = jl('anchors_issue.jsonl')
    P = jl('positions.jsonl')
    pol = verdict.load_policy()
    table_p = pol
    out = []
    fx = Counter()
    families = defaultdict(Counter)
    for lang, ext in (('c', 'c'), ('cpp', 'cpp'), ('java', 'java')):
        for p in sorted((HERE / lang).glob('*.' + ext)):
            fx[lang] += 1
            families[lang][re.match(r'[a-z]+', p.stem).group()] += 1
    out.append('### Fixtures\n')
    out.append(table(['language', 'fixtures', 'by family (t terra, s second writer, p Opus, w sol, m layer-1 additions)'],
                     [(l, fx[l], ', '.join(f'{k} {n}' for k, n in sorted(families[l].items()))) for l in ('c', 'cpp', 'java')]))
    goldens = sorted((HERE / 'goldens').rglob('*.edges.jsonl'))
    edges = sum(len(g.read_text().splitlines()) for g in goldens)
    out.append(f'\n{len(goldens)} edge goldens ({edges} edges in total), one per fixture; {len(parity)} parity rows (one fixture per language).\n')
    out.append('### Layer 1: position rows (`positions.jsonl`)\n')
    kinds = Counter((p['lang'], p['kind']) for p in P)
    out.append(table(['language', 'token rows', 'span rows', 'total'], [(l, kinds[(l, 'token')], kinds[(l, 'span')], kinds[(l, 'token')] + kinds[(l, 'span')]) for l in ('c', 'cpp', 'java')] + [('all', sum(v for (_, k), v in kinds.items() if k == 'token'), sum(v for (_, k), v in kinds.items() if k == 'span'), len(P))]))
    labels = ['WRITE', 'READ', 'ESCAPE', 'UNEVAL', 'NONVAR']
    by = Counter((p['lang'], p['truth']) for p in P if p['kind'] == 'token')
    out.append('\nToken rows by language and truth label:\n')
    out.append(table(['language'] + labels, [(l, *[by[(l, t)] for t in labels]) for l in ('c', 'cpp', 'java')] + [('all', *[sum(by[(l, t)] for l in ('c', 'cpp', 'java')) for t in labels])]))
    vs = Counter((p['lang'], verdict.derive(pol, p)) for p in P)
    vn = ['RED', 'GREEN', 'PIN', 'QUARANTINED']
    out.append('\nDerived verdicts (token and span rows together; never authored):\n')
    out.append(table(['language'] + vn, [(l, *[vs[(l, v)] for v in vn]) for l in ('c', 'cpp', 'java')] + [('all', *[sum(vs[(l, v)] for l in ('c', 'cpp', 'java')) for v in vn])]))
    out.append('\nOld marker letter against truth label (X read with a fabricated def, N non-use, R required read, D real def, M manual position):\n')
    ct = report_positions.crosstab(P)
    out.append(table(['marker'] + labels, [(m, *[ct[m].get(t, 0) for t in labels]) for m in ct if m != 'S']))
    states = Counter((p['main']['state']) for p in P if p['kind'] == 'token')
    out.append('\nMain span state of the token rows: ' + ', '.join(f'{k} {states[k]}' for k in ('exact', 'wide', 'overlap', 'none')) + '.\n')
    dec = Counter(e['decision'] for e in table_p.values())
    statuses = Counter(e['status'] for e in table_p.values())
    out.append(f"### Policy (`policy.json`): {len(pol)} entries ({statuses['owner']} owner, {statuses['provisional']} provisional)\n")
    out.append(', '.join(f'{k} {dec[k]}' for k in verdict.DECISIONS) + '.\n')
    und = defaultdict(int)
    for p in P:
        keys = [p['policy_key']] if p['kind'] == 'token' else [c['policy_key'] for c in p['covered']]
        for k in keys:
            e = verdict.lookup(pol, k)
            if e and e['decision'] == 'undecided':
                und[e['key']] += 1
    out.append('Undecided entries (rows under them are quarantined) with the owner decision each waits for:\n')
    out.append(table(['entry', 'rows', 'waits for'], [(k, und.get(k, 0), pol[k].get('note', '').replace('owner decision pending: ', '')) for k in sorted(k for k, e in pol.items() if e['decision'] == 'undecided')]))
    out.append('\n### Layer 2: edge rows\n')
    lt = Counter((r['lang']) for r in rows)
    tk = Counter((r['tag']) for r in rows)
    kd = Counter((r['kind']) for r in rows)
    out.append(f"`rows.jsonl`: {len(rows)} edge rows (C {lt['c']}, C++ {lt['cpp']}, Java {lt['java']}); active tags RED {tk['RED']}, GREEN {tk['GREEN']}, PIN {tk['PIN']}, EFFECT {tk['EFFECT']}; kinds " + ', '.join(f'{k} {n}' for k, n in sorted(kd.items())) + '.')
    out.append(f"{len(anchors)} are hand-asserted anchors (`anchors.json`, frozen), plus {len(issue)} issue-effect edge assertions (`anchors_issue.jsonl`); the other {len(rows) - len(anchors)} carry a generated `expect_provisional`. Decision 19 gates the {tk['EFFECT']} EFFECT rows in both states. `span_rows.jsonl`: {len(spans)} span obligations (C {sum(1 for s in spans if s['case'].startswith('c/'))}, C++ {sum(1 for s in spans if s['case'].startswith('cpp/'))}, Java {sum(1 for s in spans if s['case'].startswith('java/'))}); {sum(1 for p in P if p['kind'] == 'token' and p['span_ids'])} of them merged into token rows (the rest are span rows).\n")
    g = Counter(a['group'] for a in anchors)
    out.append(table(['anchor group', 'rows'], sorted(g.items())))
    return '\n'.join(out) + '\n'


def main():
    path = HERE / 'README.md'
    text = path.read_text()
    new = re.sub(re.escape(BEGIN) + '.*?' + re.escape(END), lambda m: BEGIN + '\n\n' + block() + '\n' + END, text, flags=re.S)
    if '--check' in sys.argv:
        sys.exit(0 if new == text else 'README.md inventory block is stale: run gen_readme.py')
    path.write_text(new)
    print('README.md inventory regenerated')


if __name__ == '__main__':
    main()
