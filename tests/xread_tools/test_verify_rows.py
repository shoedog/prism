#!/usr/bin/env python3
"""Behavioral checks for edge obligations and adversarial aggregates."""
import copy
import unittest
import verify_rows as v

SOURCE = 'int f(int x) {\n  int n = x;\n  return x;\n}\n'

def endpoint(line, access, start, end=None):
    return {'line': line, 'path': {'base': 'x', 'fields': []}, 'access': access, 'start_byte': start, 'end_byte': start + 1 if end is None else end}

def edge(origin, use, doubt=None, kill=None):
    # origin is (line, start) or (line, start, end)
    result = {'from': endpoint(origin[0], 'def', origin[1], origin[2] if len(origin) > 2 else None), 'to': endpoint(use, 'use', 0),
              'confidence': 'exact' if doubt is None else 'nameonly', 'doubt': doubt}
    if kill is not None: result['kill_line'] = kill
    return result

class VerificationTests(unittest.TestCase):
    def setUp(self):
        self.row = {'owner': 'f', 'path': 'x', 'def': {'line': 1, 'start_byte': None},
                    'use_line': 3, 'expect': 'exact', 'kill_line': None,
                    'xread': [{'line': 2, 'start_byte': 5, 'end_byte': 6, 'use': True}],
                    'reads': [], 'tag': 'RED', 'kind': 'x-read'}
        self.guard = edge((1, 1), 2)
        self.restored = edge((1, 1), 3)
        self.killed = edge((1, 1), 3, 'killed', 2)
        self.fabricated = edge((2, 5), 3)

    def test_base_signature_and_fixed(self):
        self.assertEqual([], v.verify(self.row, [self.guard, self.killed, self.fabricated], SOURCE, True))
        self.assertEqual([], v.verify(self.row, [self.guard, self.restored], SOURCE, False))
        self.assertTrue(v.verify(self.row, [self.guard, self.killed], SOURCE, True))
        self.assertTrue(v.verify(self.row, [self.guard, self.restored, self.fabricated], SOURCE, False))

    def test_aggregate_and_access_fail_closed(self):
        self.assertTrue(v.verify(self.row, [self.guard, self.restored, self.killed], SOURCE, False))
        bad = copy.deepcopy(self.guard); bad['to']['access'] = 'def'
        self.assertTrue(v.verify(self.row, [bad, self.restored], SOURCE, False))
        bad = copy.deepcopy(self.killed); bad['kill_line'] = 7
        self.assertTrue(v.verify(self.row, [self.guard, bad, self.fabricated], SOURCE, True))

    def test_nonuse_does_not_require_read_guard(self):
        self.row['xread'][0]['use'] = False
        self.assertEqual([], v.verify(self.row, [self.killed, self.fabricated], SOURCE, True))
        self.assertTrue(v.verify(self.row, [self.killed, edge((2, 5), 1)], SOURCE, True))

    def test_main_exception_still_requires_defect(self):
        self.row['main'] = 'absent'
        self.assertEqual([], v.verify(self.row, [self.guard, self.fabricated], SOURCE, True))
        self.assertTrue(v.verify(self.row, [self.guard], SOURCE, True))
        self.assertTrue(v.verify(self.row, [self.guard, self.killed, self.fabricated], SOURCE, True))

    def test_missing_def_and_guard_labels(self):
        self.row.update(kind='missing-def', xread=[])
        self.assertEqual([], v.verify(self.row, [], SOURCE, True))
        self.assertTrue(v.verify(self.row, [self.restored], SOURCE, True))
        self.row.update(kind='control', tag='GREEN', reads=[{'line': 2, 'guard': 'cfg_incomplete'}])
        self.assertEqual([], v.verify(self.row, [edge((1, 1), 2, 'cfg_incomplete'), self.restored], SOURCE, True))
        self.assertTrue(v.verify(self.row, [self.guard, self.restored], SOURCE, True))

    def test_owner_header_forms(self):
        knr = 'int f(x)\n    int x;\n{\n  int n = x;\n  return n;\n}\nint g(int);\n'
        self.assertTrue(v.owner_contains(knr, 'f', 4))
        self.assertFalse(v.owner_contains(knr, 'f', 7))
        self.assertFalse(v.owner_contains(knr, 'g', 4))
        self.assertTrue(v.owner_contains(SOURCE, 'f', 2))
        self.assertFalse(v.owner_contains(SOURCE, 'missing', 2))

    def test_two_state_guard(self):
        # Contract section 9: the guard edge must exist in both states; --expect-main reads guard_main, a normal run guard_fixed.
        self.row['xread'][0].update(guard_main='sameline', guard_fixed='exact')
        main_guard = edge((1, 1), 2, 'sameline')
        self.assertEqual([], v.verify(self.row, [main_guard, self.killed, self.fabricated], SOURCE, True))
        self.assertEqual([], v.verify(self.row, [self.guard, self.restored], SOURCE, False))
        # The main label does not satisfy the fixed run, and the fixed label does not satisfy the main run.
        self.assertTrue(v.verify(self.row, [main_guard, self.restored], SOURCE, False))
        self.assertTrue(v.verify(self.row, [self.guard, self.killed, self.fabricated], SOURCE, True))
        # A missing guard edge fails in both states (the edge must exist, not merely carry no wrong label).
        self.assertTrue(v.verify(self.row, [self.killed, self.fabricated], SOURCE, True))
        self.assertTrue(v.verify(self.row, [self.restored], SOURCE, False))
        # A single-label guard keeps its one label in both states.
        del self.row['xread'][0]['guard_main'], self.row['xread'][0]['guard_fixed']
        self.row['xread'][0]['guard'] = 'sameline'
        self.assertEqual([], v.verify(self.row, [main_guard, self.killed, self.fabricated], SOURCE, True))
        self.assertEqual([], v.verify(self.row, [main_guard, self.restored], SOURCE, False))

    def test_absence_is_span_overlap_not_start_equality(self):
        # Contract section 11 (padded literal): the fabricated span [3, 9) starts before the token [5, 6) but covers it.
        padded = edge((2, 3, 9), 3)
        self.assertEqual([], v.verify(self.row, [self.guard, self.killed, padded], SOURCE, True))
        self.assertTrue(v.verify(self.row, [self.guard, self.restored, padded], SOURCE, False))
        # A span that only touches the token (half-open: ends at its start, or starts at its end) does not overlap.
        before = edge((2, 3, 5), 3); after = edge((2, 6, 9), 3)
        self.assertEqual([], v.verify(self.row, [self.guard, self.restored, before, after], SOURCE, False))
        self.assertTrue(v.verify(self.row, [self.guard, self.killed, before], SOURCE, True))
        self.assertTrue(v.verify(self.row, [self.guard, self.killed, after], SOURCE, True))
        # A zero-width fabricated span inside the token overlaps; one outside does not.
        self.assertTrue(v.verify(self.row, [self.guard, self.restored, edge((2, 5, 5), 3)], SOURCE, False))
        self.assertEqual([], v.verify(self.row, [self.guard, self.restored, edge((2, 6, 6), 3)], SOURCE, False))
        # Another line never overlaps, whatever its bytes.
        self.assertEqual([], v.verify(self.row, [self.guard, self.restored, edge((1, 5), 3)], SOURCE, False))

    def test_use_sourced_binding_edges_are_ignored(self):
        # Contract section 11: o@4 (use) -> x@2 (def) starts at the X bytes. It is neither an invalid edge nor a fabricated def.
        binding = {'from': endpoint(2, 'use', 5, 6), 'to': endpoint(1, 'def', 0), 'confidence': 'exact', 'doubt': None}
        self.assertEqual([], v.verify(self.row, [self.guard, self.restored, binding], SOURCE, False))
        # On main it does not stand in for the fabricated def (and its target cannot satisfy a restoration or guard either).
        self.assertTrue(v.verify(self.row, [self.guard, self.killed, binding], SOURCE, True))
        self.assertEqual([], v.verify(self.row, [self.guard, self.killed, self.fabricated, binding], SOURCE, True))
        # A use-sourced edge to a use is just as invisible.
        odd = {'from': endpoint(2, 'use', 5, 6), 'to': endpoint(3, 'use', 0), 'confidence': 'exact', 'doubt': None}
        self.assertEqual([], v.verify(self.row, [self.guard, self.restored, odd], SOURCE, False))
        # It cannot supply the restoration or the guard that a row requires.
        shadow = {'from': endpoint(1, 'use', 1), 'to': endpoint(3, 'use', 0), 'confidence': 'exact', 'doubt': None}
        self.assertTrue(v.verify(self.row, [self.guard, shadow], SOURCE, False))
        # Def -> def and unknown access kinds stay errors.
        bad = copy.deepcopy(self.restored); bad['to']['access'] = 'def'
        self.assertTrue(v.verify(self.row, [self.guard, self.restored, bad], SOURCE, False))
        bad = copy.deepcopy(self.restored); bad['from']['access'] = 'other'
        self.assertTrue(v.verify(self.row, [self.guard, self.restored, bad], SOURCE, False))

    def test_expect_main_requires_an_overlapping_fabricated_def_edge(self):
        # A def edge of the right path and line that does not overlap the token is no fabricated def on main.
        near = edge((2, 8, 9), 3)
        self.assertTrue(v.verify(self.row, [self.guard, self.killed, near], SOURCE, True))
        self.assertEqual([], v.verify(self.row, [self.guard, self.killed, edge((2, 4, 7), 3)], SOURCE, True))
        # Non-use (N) rows: the overlapping edge must lead to a later use of the path.
        self.row['xread'][0]['use'] = False
        self.assertEqual([], v.verify(self.row, [self.killed, edge((2, 4, 7), 3)], SOURCE, True))
        self.assertTrue(v.verify(self.row, [self.killed, near], SOURCE, True))

if __name__ == '__main__': unittest.main()
