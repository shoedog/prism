#!/usr/bin/env python3
"""Refusal checks of gen_rows.py (guard pairs, G24, G27). Needs the compiled span probe in $XREAD_SPAN_PROBE."""
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
PROBE = os.environ.get('XREAD_SPAN_PROBE')

@unittest.skipUnless(PROBE, 'XREAD_SPAN_PROBE not set')
class GeneratorRefusals(unittest.TestCase):
    def run_gen(self, source):
        with tempfile.TemporaryDirectory(prefix='xread-gen-') as temp:
            for name in ('gen_rows.py', 'fixture_root.py'):
                shutil.copyfile(HERE / name, Path(temp) / name)
            for lang in ('c', 'cpp', 'java'): (Path(temp) / lang).mkdir()
            (Path(temp) / 'c' / 'bad.c').write_text(source)
            run = subprocess.run([sys.executable, 'gen_rows.py', '--probe', PROBE], cwd=temp, text=True, capture_output=True,
                                 env=dict(os.environ, XREAD_FIXTURE_ROOT=temp))
            return run.returncode, run.stderr

    def fixture(self, read, extra=''):
        return f'int f(int o) {{ // @A:O f @A:D o\n    int n = o + 0; // {read}\n{extra}    return n + o; // @A:U:exact:RED/x-read:t\n}}\n'

    def test_accepts_a_two_state_guard(self):
        self.assertEqual(0, self.run_gen(self.fixture('@A:X o#1 guard_main=sameline guard_fixed=exact'))[0])

    def test_refuses_a_lone_or_mixed_guard(self):
        for read, why in [('@A:X o#1 guard_main=sameline', 'pair'), ('@A:X o#1 guard_fixed=exact', 'pair'),
                          ('@A:X o#1 guard=exact guard_main=sameline guard_fixed=exact', 'excludes')]:
            code, err = self.run_gen(self.fixture(read))
            self.assertNotEqual(0, code, read); self.assertIn(why, err)

    def test_refuses_a_twin_shaped_read_without_tok(self):
        code, err = self.run_gen('int f(int o) { // @A:O f @A:D o\n    int n = o; // @A:X o#1\n    return n + o; // @A:U:exact:RED/x-read:t\n}\n')
        self.assertNotEqual(0, code); self.assertIn('G24', err)
        self.assertEqual(0, self.run_gen('int f(int o) { // @A:O f @A:D o\n    int n = o; // @A:X o tok=o#1\n    return n + o; // @A:U:exact:RED/x-read:t\n}\n')[0])

    def test_refuses_fixture_hygiene_violations(self):
        one = 'int f(int o) { // @A:O f @A:D o\n    return o + (o++, 1); // @A:X o#1 @A:U:exact:RED/x-read:t\n}\n'
        parse = 'int f(int o) { // @A:O f @A:D o\n    int n n = o + 0; // @A:X o#1\n    return n + o; // @A:U:exact:RED/x-read:t\n}\n'
        cont = 'int f(int o) { // @A:O f @A:D o\n    int n =\n        o + 0; // @A:X o#1\n    return n + o; // @A:U:exact:RED/x-read:t\n}\n'
        for source, why in [(one, 'at least 2'), (parse, 'parse error'), (cont, "first line")]:
            code, err = self.run_gen(source)
            self.assertNotEqual(0, code); self.assertIn('G27', err); self.assertIn(why, err)

if __name__ == '__main__': unittest.main()
