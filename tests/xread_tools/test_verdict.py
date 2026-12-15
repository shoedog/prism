#!/usr/bin/env python3
"""Checks of verdict.py (policy lookup and the derived RED/GREEN/PIN/QUARANTINED verdict) and of the committed policy and rows."""
import json
import unittest
from pathlib import Path

import verdict

from fixture_root import fixture_root

HERE = fixture_root()
TABLE = {k: {'key': k, 'decision': d} for k, d in {
    'READ|init-value': 'must-not-define', 'WRITE|decl-name': 'must-define', 'NONVAR|param-name': 'keep-as-today',
    'READ|vla-bound': 'undecided', 'UNEVAL|uneval-operand|sizeof-or-alignof:READ': 'must-not-define', 'UNEVAL|*': 'keep-as-today'}.items()}


def tok(key, state, paths, text='o'):
    return {'kind': 'token', 'policy_key': key, 'text': text, 'main': {'state': state, 'paths': paths}}


class Verdicts(unittest.TestCase):
    def test_lookup_is_most_specific_first(self):
        self.assertEqual('must-not-define', verdict.decision(TABLE, 'UNEVAL|uneval-operand|sizeof-or-alignof:READ'))
        self.assertEqual('keep-as-today', verdict.decision(TABLE, 'UNEVAL|uneval-operand|typeid-glvalue:WRITE'))
        self.assertEqual('undecided', verdict.decision(TABLE, 'ESCAPE|init-value'))

    def test_must_not_define(self):
        self.assertEqual('RED', verdict.derive(TABLE, tok('READ|init-value', 'exact', ['o'])))
        self.assertEqual('GREEN', verdict.derive(TABLE, tok('READ|init-value', 'none', [])))
        # a wide span of the enclosing construct is not a def at the token
        self.assertEqual('GREEN', verdict.derive(TABLE, tok('READ|init-value', 'wide', ['a[]'])))
        # but the token's own variable named by a wide span (a padded literal, a declarator chain) is
        self.assertEqual('RED', verdict.derive(TABLE, tok('READ|init-value', 'wide', ['o'])))
        self.assertEqual('RED', verdict.derive(TABLE, tok('READ|init-value', 'overlap', ['no'])))

    def test_must_define(self):
        self.assertEqual('GREEN', verdict.derive(TABLE, tok('WRITE|decl-name', 'exact', ['n'], 'n')))
        self.assertEqual('GREEN', verdict.derive(TABLE, tok('WRITE|decl-name', 'wide', ['u'], '*u')))
        self.assertEqual('RED', verdict.derive(TABLE, tok('WRITE|decl-name', 'none', [], 'b')))
        self.assertEqual('RED', verdict.derive(TABLE, tok('WRITE|decl-name', 'wide', ['n = s.x'], 'n')))

    def test_keep_and_undecided(self):
        self.assertEqual('PIN', verdict.derive(TABLE, tok('NONVAR|param-name', 'exact', ['o'])))
        self.assertEqual('PIN', verdict.derive(TABLE, tok('NONVAR|param-name', 'none', [])))
        self.assertEqual('QUARANTINED', verdict.derive(TABLE, tok('READ|vla-bound', 'exact', ['o'])))
        self.assertIsNone(verdict.expected_after(TABLE, tok('READ|vla-bound', 'exact', ['o'])))

    def test_expected_after_per_decision(self):
        self.assertEqual('no-span', verdict.expected_after(TABLE, tok('READ|init-value', 'exact', ['o'])))
        self.assertEqual('defined', verdict.expected_after(TABLE, tok('WRITE|decl-name', 'none', [], 'b')))
        self.assertEqual('unchanged', verdict.expected_after(TABLE, tok('NONVAR|param-name', 'exact', ['o'])))

    def test_span_rows(self):
        def span(path, covered):
            return {'kind': 'span', 'path': path, 'covered': [dict(text=t, policy_key=k) for t, k in covered]}
        # a def named exactly by a covered must-define token is justified
        self.assertEqual('GREEN', verdict.derive(TABLE, span('n', [('n', 'WRITE|decl-name')])))
        # a nonsense path over a declarator and a read is fabricated
        self.assertEqual('RED', verdict.derive(TABLE, span('n = s.x', [('n', 'WRITE|decl-name'), ('s', 'READ|init-value')])))
        self.assertEqual('QUARANTINED', verdict.derive(TABLE, span('a[]', [('o', 'READ|vla-bound')])))
        self.assertEqual('PIN', verdict.derive(TABLE, span('f', [('o', 'NONVAR|param-name')])))
        self.assertEqual('RED', verdict.derive(TABLE, span('int', [])))
        self.assertEqual('absent', verdict.expected_after(TABLE, span('n = s.x', [('s', 'READ|init-value')])))
        self.assertEqual('present', verdict.expected_after(TABLE, span('n', [('n', 'WRITE|decl-name')])))


class CommittedData(unittest.TestCase):
    def test_policy_sources_and_owner_decisions(self):
        doc = json.loads((HERE / 'policy.json').read_text())
        self.assertIn('PROVISIONAL', doc['status'])
        table = verdict.load_policy()
        self.assertTrue(all(e['status'] in ('provisional', 'owner') and e['source'] for e in table.values()))
        for key in ('READ|target-callee', 'ESCAPE|target-callee', 'NONVAR|target-callee'):
            self.assertEqual('keep-as-today', table[key]['decision'], key)
            self.assertEqual('owner', table[key]['status'])
        self.assertEqual('must-not-define', table['READ|vla-bound']['decision'])
        self.assertEqual('must-not-define', table['READ|init-member-subscript']['decision'])
        # Capture mode alone cannot settle a write form.
        self.assertEqual('undecided', table['WRITE|lambda-write-copy']['decision'])

    def test_every_policy_key_of_the_rows_has_an_entry(self):
        table = verdict.load_policy()
        for line in (HERE / 'positions.jsonl').read_text().splitlines():
            p = json.loads(line)
            keys = [p['policy_key']] if p['kind'] == 'token' else [c['policy_key'] for c in p['covered']]
            for k in keys:
                self.assertIsNotNone(verdict.lookup(table, k), k)

    def test_committed_counts_match_the_derivation(self):
        table = verdict.load_policy()
        rows = [json.loads(l) for l in (HERE / 'positions.jsonl').read_text().splitlines()]
        expected = json.loads((HERE / 'positions_expected.json').read_text())
        self.assertEqual(expected['verdicts'], verdict.summary(table, rows))


if __name__ == '__main__':
    unittest.main()
