#!/usr/bin/env python3
"""Self-test of the truth labeller (truth.py): known cases with known labels. Needs clang; the Java cases need the compiled
truth_java.rs (env XREAD_TRUTH_JAVA=PATH), and are skipped without it.

    XREAD_TRUTH_JAVA=/tmp/truth_java python3 tests/fixtures/dfg_xread/test_truth.py
"""
import os
import re
import shutil
import tempfile
import unittest
from pathlib import Path

import truth

JAVA_BIN = os.environ.get('XREAD_TRUTH_JAVA')


def label_of(src, ext, token, nth=1, java_bin=None, after=0):
    """(label, role) of the nth whole-word `token` of the source at or after byte index `after` (a snippet is one file)."""
    with tempfile.TemporaryDirectory() as d:
        p = Path(d) / ('t.' + ext)
        p.write_bytes(src.encode())
        occs = truth.label_file(str(p), java_bin)
    hits = [m for m in re.finditer(r'(?<![A-Za-z0-9_])' + re.escape(token) + r'(?![A-Za-z0-9_])', src) if m.start() >= after]
    m = hits[nth - 1]
    start = len(src[:m.start()].encode())
    end = start + len(token.encode())
    found = truth.lookup(occs, start, end)
    assert found, f'no occurrence at {token}#{nth}: {[(o["text"], o["label"]) for o in occs if not o.get("range_only")]}'
    labels = {(o['label'], o['role']) for o in found}
    assert len(labels) == 1, f'{token}#{nth}: {labels}'
    return labels.pop()


@unittest.skipUnless(shutil.which('clang'), 'clang not installed')
class CTruth(unittest.TestCase):
    PRE = 'int g1(int);\nvoid w(int *);\nvoid bump(int &);\nvoid cr(const int &);\n'

    def c(self, body, token, nth=1, ext='c', pre=None):
        pre = self.PRE if pre is None else pre
        head = pre + 'int f(int o, int *p, int i, int q) {\n'
        return label_of(head + body + '\n}\n', ext, token, nth, after=len(head))

    # -- the six cases of the brief
    def test_initialiser_operand_is_read(self):
        self.assertEqual(self.c('int n = o + 0; return n;', 'o')[0], 'READ')

    def test_initialiser_update_is_write(self):
        self.assertEqual(self.c('int k = o++; return k;', 'o')[0], 'WRITE')

    def test_sizeof_update_is_unevaluated(self):
        label, role = self.c('int s = sizeof(o++); return s;', 'o')
        self.assertEqual(label, 'UNEVAL')

    def test_address_of_is_escape(self):
        self.assertEqual(self.c('int *u = &o; return *u;', 'o')[0], 'ESCAPE')

    def test_reference_binding_is_escape(self):
        self.assertEqual(self.c('int &r = o; return r;', 'o', ext='cpp')[0], 'ESCAPE')

    def test_string_literal_content_is_nonvar(self):
        src = 'int f(int o) {\n  const char *t = "o";\n  return o + (t != 0);\n}\n'
        self.assertEqual(label_of(src, 'c', 'o', nth=2)[0], 'NONVAR')

    # -- further shapes the policy depends on
    def test_declared_name_with_initialiser_is_write(self):
        self.assertEqual(self.c('int n = o; return n;', 'n'), ('WRITE', 'decl-name'))

    def test_declared_name_without_initialiser_is_not_a_write(self):
        self.assertEqual(self.c('int n; n = o; return n;', 'n'), ('NONVAR', 'decl-name-noinit'))

    def test_assignment_target_is_write(self):
        self.assertEqual(self.c('int n; n = o; return n;', 'n', 2), ('WRITE', 'assign-target'))

    def test_deref_store_operands_are_reads(self):
        self.assertEqual(self.c('*(p + i) = q; return 0;', 'p'), ('READ', 'deref-store-operand-arith'))
        self.assertEqual(self.c('*(p + i) = q; return 0;', 'i'), ('READ', 'deref-store-operand-arith'))
        self.assertEqual(self.c('*p = q; return 0;', 'p'), ('READ', 'deref-store-base'))

    def test_array_element_store_writes_the_array(self):
        self.assertEqual(self.c('int a[3]; a[i] = q; return 0;', 'a', 2)[0], 'WRITE')
        self.assertEqual(self.c('int a[3]; a[i] = q; return 0;', 'i'), ('READ', 'subscript-store-index'))

    def test_by_value_argument_reads_and_reference_argument_escapes(self):
        self.assertEqual(self.c('return g1(o);', 'o')[0], 'READ')
        self.assertEqual(self.c('bump(o); return 0;', 'o', ext='cpp')[0], 'ESCAPE')
        self.assertEqual(self.c('cr(o); return 0;', 'o', ext='cpp')[0], 'READ')

    def test_functor_object_is_an_escaping_lvalue_not_a_read(self):
        pre = 'struct M { double& operator()(int, int); };\n'
        src = pre + 'int f(M m, int n, int q) {\n  m(n, q) = 1.0;\n  return 0;\n}\n'
        self.assertEqual(label_of(src, 'cpp', 'm', 2)[0], 'ESCAPE')
        self.assertEqual(label_of(src, 'cpp', 'n', 2)[0], 'READ')

    def test_lambda_captures(self):
        body = 'auto a = [o]() { return o; }; auto b = [&o]() { return o; }; return a() + b();'
        self.assertEqual(self.c(body, 'o', 1, 'cpp')[0], 'READ')
        self.assertEqual(self.c(body, 'o', 3, 'cpp')[0], 'ESCAPE')

    def test_lambda_body_write_by_reference_and_by_copy(self):
        body = 'auto a = [&o]() { o++; }; auto b = [o]() mutable { o++; }; a(); b(); return 0;'
        self.assertEqual(self.c(body, 'o', 2, 'cpp'), ('WRITE', 'lambda-write-ref'))
        self.assertEqual(self.c(body, 'o', 4, 'cpp'), ('WRITE', 'lambda-write-copy'))

    def test_decltype_operand_is_unevaluated_and_vla_bound_is_read(self):
        self.assertEqual(self.c('decltype(o) d = 1; return d;', 'o', 1, 'cpp')[0], 'UNEVAL')
        self.assertEqual(self.c('int a[o]; return a[0];', 'o', 1)[1], 'vla-bound')

    def test_generic_controlling_expression_is_unevaluated(self):
        self.assertEqual(self.c('return _Generic(o, int: 1, default: 2);', 'o')[0], 'UNEVAL')

    def test_member_and_function_names_are_not_variables(self):
        pre = 'struct S { int x; };\n'
        src = pre + 'int h(int);\nint f(S s) {\n  return h(s.x);\n}\n'
        self.assertEqual(label_of(src, 'cpp', 'x', 2)[0], 'NONVAR')
        self.assertEqual(label_of(src, 'cpp', 'h', 2)[0], 'NONVAR')
        self.assertEqual(label_of(src, 'cpp', 's', 2)[0], 'READ')

    def test_comment_content_is_nonvar(self):
        src = 'int f(int o) {\n  int n = /* o */ 1;\n  return n + o;\n}\n'
        self.assertEqual(label_of(src, 'c', 'o', 2)[0], 'NONVAR')


@unittest.skipUnless(JAVA_BIN, 'set XREAD_TRUTH_JAVA to the compiled truth_java.rs')
class JavaTruth(unittest.TestCase):
    def j(self, body, token, nth=1):
        head = 'class T {\n  static int f(int o, int q, int[] a) {\n'
        return label_of(head + body + '\n  }\n}\n', 'java', token, nth, JAVA_BIN, after=len(head))

    def test_operand_is_read(self):
        self.assertEqual(self.j('int n = o + 0; return n;', 'o')[0], 'READ')

    def test_update_in_initialiser_is_write(self):
        self.assertEqual(self.j('int k = o++; return k;', 'o')[0], 'WRITE')

    def test_assignment_target_is_write(self):
        self.assertEqual(self.j('o = q; return o;', 'o'), ('WRITE', 'assign-target'))

    def test_string_literal_is_nonvar(self):
        self.assertEqual(self.j('String t = "o"; return o;', 'o', 1)[0], 'NONVAR')

    def test_method_and_type_names_are_not_variables(self):
        self.assertEqual(self.j('return Math.abs(o);', 'Math')[0], 'NONVAR')
        self.assertEqual(self.j('return Math.abs(o);', 'abs')[0], 'NONVAR')

    def test_declarator_without_value_is_not_a_write(self):
        self.assertEqual(self.j('int n; n = o; return n;', 'n'), ('NONVAR', 'decl-name-noinit'))

    def test_array_store_reads_the_reference(self):
        self.assertEqual(self.j('a[q] = o; return 0;', 'a', 1)[0], 'READ')

    def test_later_declarator_is_write(self):
        self.assertEqual(self.j('int a1 = o, b1 = o + 1; return b1;', 'b1')[0], 'WRITE')


if __name__ == '__main__':
    unittest.main()
