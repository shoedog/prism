#!/usr/bin/env python3
"""Policy lookup and verdict derivation for the #818 position rows (the Python mirror of tests/ast/xread_positions_test.rs).

A position row carries a TRUTH label (truth.py), a ROLE and main's span state. policy.json maps (truth, role[, sub]) to a decision:
    must-define      a def span at this token is legitimate (the variable is written here)
    must-not-define  no def span may originate at this token
    keep-as-today    out of scope for #818: main's behaviour must not move
    undecided        the owner has not ruled (rows are QUARANTINED: reported, not gating)
    either           a def or no def is acceptable (GREEN; no cell action constraint)
The verdict is derived, never authored:
    token row:  must-not-define -> RED if main has any span at the token, else GREEN
                must-define     -> GREEN if a span there names the token's own variable, else RED (a missing def)
                keep-as-today   -> PIN
                undecided       -> QUARANTINED
                either          -> GREEN; the post-fix state may change freely
    span row:   a span is JUSTIFIED when a covered token whose decision is must-define or keep-as-today is exactly the span's path;
                otherwise it is a fabricated def (a nonsense path or a def of a read): RED when it covers a must-not-define or a
                must-define token or no token, QUARANTINED when it covers an undecided one, else PIN (keep-as-today tokens only).
                A matching either token also justifies a span (GREEN, presence optional).
                Required matching tokens take precedence over optional ones. A span covering
                only either tokens is GREEN with optional presence; other restrictions remain.
Policy lookup order: `truth|role|sub`, `truth|role`, `truth|*`; no entry means undecided and is reported by the test.
"""
import json
import re
from collections import Counter
from pathlib import Path

from fixture_root import fixture_root

HERE = fixture_root()
DECISIONS = ('must-define', 'must-not-define', 'keep-as-today', 'undecided', 'either')


def policy_key(truth, role, sub=None, context=None):
    """Qualify only policy-relevant syntax; semantic UNEVAL takes precedence.

    Unknown write form remains on an explicit undecided base entry. Qualifiers
    are ordinary third components, so the Rust mirror's existing lookup works.
    """
    c = context or {}
    if truth == 'UNEVAL' and (sub or '').startswith('typeof:') and c.get('typeof_operand') != 'fixed':
        return 'UNKNOWN|typeof-evidence'
    if truth != 'UNEVAL':
        if c.get('typeof_operand') == 'unknown':
            return 'UNKNOWN|typeof-evidence'
        if c.get('type_dependent_operand'):
            return f'{truth}|evaluation-context|type-dependent'
        form = c.get('form')
        if role == 'callee-object':
            sub = 'syntax=assignment-target' if c.get('target') else 'syntax=value'
        elif role == 'member-name' and c.get('bare_member'):
            if form == 'assignment':
                sub = 'syntax=bare-assignment'
            elif form == 'plain-update':
                sub = 'form=plain-update:' + ('declaration' if c.get('declaration') else 'other')
            elif c.get('target'):
                sub = 'syntax=assignment-target'
        elif role.startswith(('lambda-write-', 'update-')) or form == 'path-update':
            if form == 'plain-update':
                sub = 'form=plain-update:' + ('declaration' if c.get('declaration') else 'other')
            elif form:
                sub = 'form=' + form
        elif role.startswith('decl-name') and c.get('misparsed'):
            sub = 'decl=' + c.get('decl_type', 'unknown') + '-misparse'
    return f'{truth}|{role}' + (f'|{sub}' if sub else '')


def load_policy(path=None):
    doc = json.loads(Path(path or HERE / 'policy.json').read_text())
    table = {}
    for e in doc['entries']:
        if e['decision'] not in DECISIONS:
            raise ValueError(f"policy entry {e['key']}: unknown decision {e['decision']}")
        if e['key'] in table:
            raise ValueError(f"policy entry {e['key']} is duplicated")
        table[e['key']] = e
    return table


def lookup(table, key):
    """The most specific entry for a policy key (`truth|role|sub`), or None."""
    parts = key.split('|', 2)
    candidates = [key]
    if len(parts) == 3:
        candidates.append(f'{parts[0]}|{parts[1]}')
    candidates.append(f'{parts[0]}|*')
    for c in candidates:
        if c in table:
            return table[c]
    return None


def decision(table, key):
    e = lookup(table, key)
    return e['decision'] if e else 'undecided'


def core(text):
    """The variable a marked token names: its first identifier (`*p` -> p, ` o ` -> o), else the text itself."""
    m = re.search(r'[A-Za-z_][A-Za-z0-9_]*', text)
    return m.group() if m else text


def at_token(pos):
    """A span ORIGINATES at the token: it equals it, partly overlaps it, or contains it and is the token's own variable (a
    declarator chain `*u`, a padded literal). A wide span with another path (`a[]` over `a[o]`, `n = s.f + o` over a declarator) is
    a span of the enclosing construct, judged by the span rows, not a def at this token."""
    state, paths = pos['main']['state'], pos['main']['paths']
    return state in ('exact', 'overlap') or (state == 'wide' and core(pos['text']) in paths)


def token_defined(pos):
    state = pos['main']['state']
    return state in ('exact', 'wide') and core(pos['text']) in pos['main']['paths']


def span_justification(decs, pos):
    """Required matching paths outrank optional ones, regardless of token order."""
    for want in ('must-define', 'keep-as-today', 'either'):
        if any(c['text'] == pos['path'] and d == want for c, d in decs):
            return want
    return None


def derive(table, pos):
    if pos['kind'] == 'token':
        d = decision(table, pos['policy_key'])
        if d == 'undecided':
            return 'QUARANTINED'
        if d == 'keep-as-today':
            return 'PIN'
        if d == 'either':
            return 'GREEN'
        if d == 'must-not-define':
            return 'RED' if at_token(pos) else 'GREEN'
        return 'GREEN' if token_defined(pos) else 'RED'
    decs = [(c, decision(table, c['policy_key'])) for c in pos['covered']]
    just = span_justification(decs, pos)
    if just:
        return 'PIN' if just == 'keep-as-today' else 'GREEN'
    names = [d for _, d in decs]
    if 'must-not-define' in names or 'must-define' in names or not decs:
        return 'RED'
    if 'undecided' in names:
        return 'QUARANTINED'
    if all(d == 'either' for d in names):
        return 'GREEN'
    return 'PIN'


def expected_after(table, pos):
    """Post-fix expectation (the assertion mode that is wired but OFF until a design exists); None for a quarantined row."""
    v = derive(table, pos)
    if v == 'QUARANTINED':
        return None
    if pos['kind'] == 'span':
        decs = [(c, decision(table, c['policy_key'])) for c in pos['covered']]
        if span_justification(decs, pos) == 'either' or (decs and all(d == 'either' for _, d in decs)):
            return 'either'
        return 'present' if v in ('GREEN', 'PIN') else 'absent'
    d = decision(table, pos['policy_key'])
    return {'must-not-define': 'no-span', 'must-define': 'defined', 'keep-as-today': 'unchanged', 'either': 'either'}[d]


def summary(table, positions):
    by = Counter()
    for p in positions:
        by[(p['lang'], p['kind'], derive(table, p))] += 1
    return {f'{l}|{k}|{v}': n for (l, k, v), n in sorted(by.items())}


def needs_change(table, pos):
    """Historical delta from main; not decision 12.1's cell target.

    None retains the unknown denominator for quarantined evidence.
    """
    v = derive(table, pos)
    return None if v == 'QUARANTINED' else v == 'RED'


def cell_consistent(table, positions):
    """Decision 12.1: compare correct targets, independently of main."""
    positions = list(positions)
    if not positions:
        return None
    def target(p):
        d = decision(table, p['policy_key']) if p['kind'] == 'token' else expected_after(table, p)
        if d in ('must-define', 'present'): return True
        if d in ('must-not-define', 'absent'): return False
        return p['truth'] == 'WRITE' if p.get('truth') else None
    actions = {target(p) for p in positions if expected_after(table, p) != 'either'}
    return None if None in actions else len(actions) <= 1


def pin_matches(actual, baseline, row, selector):
    """Compare frozen identities, including empty owners and duplicate counts."""
    from freeze_positions import selected
    if actual.keys() != baseline.keys() or selector['indices'].keys() != baseline.keys(): return False
    if any(actual[k]['range'] != baseline[k]['range'] for k in baseline): return False
    for owner, indices in selector['indices'].items():
        want = Counter(tuple(baseline[owner]['spans'][i]) for i in indices
                       if row.get('kind') != 'span' or selected(baseline[owner]['spans'][i], row, selector))
        got = Counter(tuple(s) for s in actual[owner]['spans'] if selected(s, row, selector))
        if want != got: return False
    return True


def holds(spans, row, want):
    """Independent non-PIN policy check over original contribution tuples."""
    from gen_positions import main_state
    a, b = row['start'], row['end']
    if want == 'either': return True
    if row['kind'] == 'span':
        return (want == 'present') == any(s[:3] == [a, b, row['path']] for s in spans)
    if want == 'defined':
        return any(s[2] == core(row['text']) and (s[:2] == [a, b] or s[:3] in row.get('bindings', [])) for s in spans)
    if want != 'no-span': raise ValueError('PIN requires root/owner observations')
    return not at_token(dict(row, main=main_state([s[:3] for s in spans], a, b, row['text'])))
