"""The libclang parse: what a record holds, and that the saved records are what it writes."""

from __future__ import annotations

from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from .. import c_calls
from ..c_calls_clang import Clang, ClangUnavailable
from ..c_calls_parse import call_arguments, parse_unit
from .c_calls_fixtures import Case, libclang, saved_units


class PureTests(unittest.TestCase):
    """These need no libclang."""

    def split(self, text, end=None):
        data = text.encode()
        spans = call_arguments(data, 0, len(data) if end is None else end)
        return [data[start:stop].decode().strip() for start, stop in spans]

    def test_a_parse_worker_that_fails_is_a_refusal_with_its_message(self):
        with TemporaryDirectory() as stage:
            job = dict(libclang=str(Path(stage) / "absent.so"), repo=stage, base=stage, units=[],
                       out=str(Path(stage) / "parse.jsonl.gz"))
            with self.assertRaises(c_calls.Refusal) as refused:
                c_calls.parse_units(job, Path(stage))
        self.assertEqual(refused.exception.code, 1)
        self.assertIn("parse failed", str(refused.exception))
        self.assertIn("libclang", str(refused.exception))

    def test_written_arguments_of_a_call(self):
        self.assertEqual(self.split("f(a, g(b, c), d[1, 2], {3, 4})"),
                         ["a", "g(b, c)", "d[1, 2]", "{3, 4}"])
        self.assertEqual(self.split('f(")", \',\', /* ,( */ x, "\\"")'),
                         ['")"', "','", "/* ,( */ x", '"\\""'])
        self.assertEqual(self.split("p->ops[i](x, y)"), ["x", "y"])
        self.assertEqual(self.split("f \\\n(x, y)"), ["x", "y"])  # a line continuation
        self.assertEqual(self.split("f(x // ,\n)"), ["x // ,"])

    def test_calls_without_written_arguments(self):
        self.assertEqual(self.split("f()"), [])
        self.assertEqual(self.split("INIT"), [])
        self.assertEqual(self.split("f(a"), [])

    def test_an_empty_range_reads_the_parentheses_after_the_name(self):
        self.assertEqual(self.split("f /* c */ (a, b) + 1", end=0), ["a", "b"])
        self.assertEqual(self.split("f + (a)", end=0), [])

    def test_a_missing_libclang_names_the_remedy(self):
        for arguments in (dict(path="/nonexistent/libclang.so"),
                          dict(environ={"PRISM_LIBCLANG": "/nonexistent/libclang.so"})):
            with self.assertRaisesRegex(ClangUnavailable, "--libclang|PRISM_LIBCLANG"):
                Clang(**arguments)


class ParseTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.clang = libclang()

    def parse(self, case, units="units"):
        return [parse_unit(self.clang, unit, case.repo, case.root) for unit in case.units(units)]

    def comparable(self, records):
        """Messages differ between libclang versions; everything else is what the tests rest on."""
        return [dict(record, diagnostics=[(d["file"], d["line"]) for d in record["diagnostics"]])
                for record in records]

    def test_saved_records_are_what_a_parse_writes(self):
        for name, units in saved_units():
            with self.subTest(case=name, units=units):
                case = Case(name)
                self.assertEqual(self.comparable(self.parse(case, units)),
                                 self.comparable(case.records(units)))

    def test_libclang_is_named_by_version_and_digest(self):
        info = self.clang.info
        self.assertRegex(info["version"], r"clang version \d+")
        self.assertRegex(info["sha256"], r"^[0-9a-f]{64}$")
        self.assertTrue(info["path"].startswith("/"), info)

    def test_includes_macros_and_diagnostics(self):
        record = self.parse(Case("macro_forward"))[0]
        self.assertEqual(record["includes"], [{"file": "use.c", "line": 1, "written": "m.h",
                                               "opened": "m.h"}])
        self.assertEqual([(m["name"], m["definition"]) for m in record["macros"]],
                         [("f", {"file": "m.h", "line": 3})])
        self.assertEqual((record["errors"], sorted(record["read"])), (0, ["m.h", "use.c"]))
        broken = self.parse(Case("error_file"))[0]
        self.assertGreater(broken["errors"], 0)
        self.assertIn("types.h", broken["diagnostics"][0]["message"])
        self.assertEqual(broken["includes"][0]["opened"], None)

    def test_a_call_inside_a_macro_argument_has_its_own_place(self):
        record = self.parse(Case("macro_argument"))[0]
        source = (Case("macro_argument").repo / "use.c").read_bytes()
        start = source.index(b"f(1)")
        self.assertEqual([(call["start"], call["end"], call["callee"]["name"])
                          for call in record["calls"]], [(start, start + 4, "f")])

    def test_skipped_lines_and_definitions(self):
        record = self.parse(Case("macro_without_call"))[0]
        source = (Case("macro_without_call").repo / "use.c").read_bytes()
        skipped = record["skipped"]["use.c"]
        self.assertTrue(any(start < source.index(b"f(1)") < end for start, end in skipped))
        definitions = {d["name"]: (d["start_line"], d["line"], d["end_line"], d["linkage"])
                       for d in record["definitions"]}
        self.assertEqual(definitions["g"], (7, 7, 7, "internal"))
        self.assertNotIn("never", definitions)

    def test_a_command_line_define_and_an_overlay_reach_the_parse(self):
        from tempfile import TemporaryDirectory
        from pathlib import Path

        with TemporaryDirectory() as directory:
            root = Path(directory)
            repo, overlay = root / "repo", root / "generated"
            repo.mkdir()
            overlay.mkdir()
            (overlay / "config.h").write_text("#define VALUE 1\n", encoding="utf-8")
            (repo / "u.c").write_text('#include "config.h"\n#ifdef EXTRA\n'
                                      "int f(void) { return VALUE; }\n#endif\n", encoding="utf-8")
            unit = dict(file="u.c", defines=["EXTRA"], overlay="generated")
            record = parse_unit(self.clang, unit, repo, root)
            self.assertEqual(record["errors"], 0, record["diagnostics"])
            self.assertEqual([d["name"] for d in record["definitions"]], ["f"])
            self.assertEqual(record["includes"][0]["opened"], str((overlay / "config.h").resolve()))
            plain = parse_unit(self.clang, dict(file="u.c", overlay="generated"), repo, root)
            self.assertEqual(plain["definitions"], [])


if __name__ == "__main__":
    unittest.main()
