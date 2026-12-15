"""Decision 13 and exhaustive mechanical decision-11.3 sub-key coverage."""
import json

import pytest

import verdict
from gen_positions import truth_subrole
from test_verdict import tok


# CClassifier.unevaluated, its nonOdrUseReason fallback, hidden type/bound
# recovery, requires recovery and the lexical typeof/decltype fallback.
# typeid-glvalue is deliberately separate: decision 11.3 keeps it PIN.
NEVER_EVALUATED = (
    'sizeof-or-alignof', 'typeid-prvalue', 'noexcept', '_Generic-controlling',
    '_Generic-unselected', 'requires', 'builtin-assume', 'constant-unselected',
    'choose-unselected', 'builtin-constant-p', 'builtin-object-size',
    'builtin-classify-type', 'unevaluated', 'decltype', 'typeof',
    'prototype-bound', 'sizeof-pointer-bound',
)
INNER_LABELS = ('READ', 'ESCAPE', 'WRITE', 'NONVAR')
ASM_KEYS = ('WRITE|asm-output', 'WRITE|asm-output|read-write')
EITHER = {'WRITE|asm-output': {'decision': 'either'}}


def span(path='o', covered=None):
    return {'kind': 'span', 'path': path,
            'covered': covered if covered is not None else
            [{'text': 'o', 'policy_key': 'WRITE|asm-output'}]}


@pytest.mark.parametrize('state,paths', [
    ('none', []), ('exact', ['o']), ('wide', ['o']),
    ('wide', ['other']), ('overlap', ['other']),
])
def test_either_accepts_every_main_state(state, paths):
    p = tok('WRITE|asm-output', state, paths)
    assert verdict.derive(EITHER, p) == 'GREEN'
    assert verdict.expected_after(EITHER, p) == 'either'
    assert verdict.needs_change(EITHER, p) is False


def test_loader_accepts_fifth_decision(tmp_path):
    p = tmp_path / 'policy.json'
    p.write_text(json.dumps({'entries': [{'key': 'WRITE|asm-output', 'decision': 'either'}]}))
    assert verdict.load_policy(p) == {'WRITE|asm-output': {'key': 'WRITE|asm-output', 'decision': 'either'}}
    p.write_text(json.dumps({'entries': [{'key': 'WRITE|asm-output', 'decision': 'invalid'}]}))
    with pytest.raises(ValueError, match='unknown decision'):
        verdict.load_policy(p)


def test_either_spans_and_restrictive_controls():
    table = dict(EITHER, read={'decision': 'must-not-define'},
                 write={'decision': 'must-define'}, pin={'decision': 'keep-as-today'},
                 unknown={'decision': 'undecided'})
    for p in (span(), span('unmatched')):
        assert verdict.derive(table, p) == 'GREEN'
        assert verdict.expected_after(table, p) == 'either'
    # A matching optional def justifies a span even when it also covers a read.
    p = span(covered=span()['covered'] + [{'text': 'r', 'policy_key': 'read'}])
    assert verdict.derive(table, p) == 'GREEN'
    assert verdict.expected_after(table, p) == 'either'
    # An optional token cannot justify a different path over a required read.
    p['path'] = 'fabricated'
    assert verdict.derive(table, p) == 'RED'
    assert verdict.expected_after(table, p) == 'absent'
    # Explicit obligations outrank optional ones, independent of covered order.
    for key, want, after in [('write', 'GREEN', 'present'), ('pin', 'PIN', 'present')]:
        covered = span()['covered'] + [{'text': 'o', 'policy_key': key}]
        for order in (covered, list(reversed(covered))):
            p = span(covered=order)
            assert verdict.derive(table, p) == want
            assert verdict.expected_after(table, p) == after
    assert verdict.derive(table, span(covered=[])) == 'RED'
    assert verdict.derive(table, span('unmatched', span()['covered'] +
                                   [{'text': 'x', 'policy_key': 'unknown'}])) == 'QUARANTINED'


def test_either_never_adds_a_cell_target_constraint():
    table = dict(EITHER, read={'decision': 'must-not-define'})
    optional = tok('WRITE|asm-output', 'none', [])
    change = tok('read', 'exact', ['o'])
    unchanged = tok('read', 'none', [])
    unknown = tok('unknown', 'none', [])
    for p in (change, unchanged, optional, span()):
        assert verdict.cell_consistent(table, [optional, p]) is True
    assert verdict.cell_consistent(table, [optional, change, unchanged]) is True
    assert verdict.cell_consistent(table, [optional, unknown]) is None
    assert verdict.cell_consistent(table, []) is None


@pytest.mark.parametrize('key', ASM_KEYS)
def test_asm_entries_have_owner_authority(key):
    entry = verdict.load_policy()[key]
    assert entry['decision'] == 'either'
    assert entry['source'] == 'owner 2026-11-16 decision 13'
    assert entry['status'] == 'owner'
    assert 'note' not in entry


@pytest.mark.parametrize('kind', NEVER_EVALUATED)
@pytest.mark.parametrize('inner', INNER_LABELS)
def test_every_never_evaluated_sub_form_has_an_explicit_entry(kind, inner):
    sub = truth_subrole({'uneval': kind, 'inner': inner})
    context = {'form':'assignment', 'type_dependent_operand':True}
    if kind == 'typeof':
        context['typeof_operand'] = 'fixed'
    key = verdict.policy_key('UNEVAL','uneval-operand',sub,context)
    entry = verdict.load_policy()[key]
    assert entry['decision'] == 'must-not-define'
    assert verdict.derive({key: entry}, tok(key, 'exact', ['o'])) == 'RED'
    assert verdict.derive({key: entry}, tok(key, 'none', [])) == 'GREEN'


def test_legacy_read_write_and_type_dependent_exception():
    table = verdict.load_policy()
    key = verdict.policy_key('UNEVAL', 'uneval-operand', truth_subrole({'sub': 'read-write'}))
    assert table[key]['decision'] == 'must-not-define'
    assert table[key]['source'] == 'owner 2026-11-16 decision 11.3 (mechanical)'
    for inner in INNER_LABELS:
        assert table[f'UNEVAL|uneval-operand|typeid-glvalue:{inner}']['decision'] == 'keep-as-today'
        assert table[f'{inner}|evaluation-context|type-dependent']['decision'] == 'keep-as-today'
