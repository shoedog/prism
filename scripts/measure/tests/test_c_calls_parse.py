"""The libclang parse: what a record holds, and that the saved records are what it writes."""

from __future__ import annotations

from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from .. import c_calls
from ..c_calls_clang import Clang, ClangUnavailable
from ..c_calls_parse import call_arguments, parse_unit
from .c_calls_fixtures import Case, libclang, only, outcome, saved_units, target
from .helpers import write_tree


class PureTests(unittest.TestCase):
    """These need no libclang."""

    def split(self, text, end=None):
        data = text.encode()
        spans = call_arguments(data, 0, len(data) if end is None else end)
        return [data[start:stop].decode().strip() for start, stop in spans]

    def test_sdk_discovery_is_darwin_only_and_prefers_sdkroot(self):
        with patch.object(c_calls.platform, "system", return_value="Darwin") as system, \
                patch("subprocess.run") as xcrun, patch.dict("os.environ", clear=True) as env:
            env["SDKROOT"] = "/explicit sdk"
            self.assertEqual(c_calls.discover_sdkroot(), "/explicit sdk")
            xcrun.assert_not_called()
            del env["SDKROOT"]
            xcrun.return_value.stdout = "/detected sdk\n"
            xcrun.return_value.returncode = 0
            self.assertEqual(c_calls.discover_sdkroot(), "/detected sdk")
            self.assertEqual(xcrun.call_args.args[0], ["xcrun", "--show-sdk-path"])
            xcrun.return_value.returncode = 1
            self.assertIsNone(c_calls.discover_sdkroot())
            xcrun.side_effect = FileNotFoundError
            self.assertIsNone(c_calls.discover_sdkroot())
            system.return_value = "Linux"
            env["SDKROOT"] = "/explicit sdk"
            xcrun.reset_mock()
            self.assertIsNone(c_calls.discover_sdkroot())
            xcrun.assert_not_called()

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

    def program(self, files, *units):
        directory = TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        case = Case("program", fixtures=Path(directory.name))
        write_tree(case.repo, files)
        return case, [parse_unit(self.clang, unit, case.repo, case.root) for unit in units]

    def test_dirty_run_without_a_call_does_not_veto_a_dirty_run_with_one(self):
        case, records = self.program({
            "main.c": "int bad = undefined_thing;\nstatic int v = 1;\n"
                      "static int h(int x) { return x; }\n#include \"frag.c\"\n",
            "frag.c": "int k(void) { return h(v); }\n",
        }, dict(file="main.c"), dict(file="frag.c"))
        self.assertTrue(all(record["errors"] for record in records))
        site = case.site("frag.c", "h(v)", target("main.c", "h", 3))
        self.assertEqual(outcome(site, records[1:]), ("UNJUDGED", "no_call_read"))
        self.assertEqual(outcome(site, records), ("RIGHT", None))
        clean_without_call = dict(records[1], errors=0, diagnostics=[])
        self.assertEqual(outcome(site, [records[0], clean_without_call]),
                         ("UNJUDGED", "no_call_read"))

    def test_an_undefined_macro_callee_can_be_the_renamed_target(self):
        case, records = self.program({"use.c": """\
#define alias impl
static int alias(int);
#ifdef DEFINITION
static int alias(int x) { return x; }
#else
#define WRAP(x) alias(x)
int run(void) { return WRAP(1); }
#endif
"""}, dict(file="use.c"), dict(file="use.c", defines=["DEFINITION"]))
        self.assertEqual(records[0]["calls"][0]["callee"]["name"], "impl")
        self.assertEqual(records[1]["definitions"][0]["source_name"], "alias")
        site = case.site("use.c", "WRAP(1)", target("use.c", "alias", 4))
        self.assertEqual(outcome(site, records), ("UNJUDGED", "callee_without_definition"))

    def test_a_longer_call_abstains_only_for_the_reached_target(self):
        case, records = self.program({"use.c": """\
#define FUNC(n) real_##n
int FUNC(add)(int x) { return x + 1; }
int other(int x) { return x; }
int run(void) { return FUNC(add)(1); }
"""}, dict(file="use.c"))
        short = case.site("use.c", "FUNC(add)", target("use.c", "real_add", 2), nth=1)
        full = case.site("use.c", "FUNC(add)(1)", target("use.c", "real_add", 2))
        other = case.site("use.c", "FUNC(add)", target("use.c", "other", 3), nth=1)
        self.assertEqual(outcome(full, records), ("RIGHT", None))
        self.assertEqual(outcome(other, records), ("WRONG", None))
        self.assertEqual(outcome(short, records), ("UNJUDGED", "longer_call_reaches_target"))

    def test_external_linkage_can_leave_the_definition_unsettled(self):
        for declaration, definition, expected in (
                ("", "__attribute__((weak)) int f(void) { return 1; }", "UNJUDGED"),
                ("__attribute__((weak)) int f(void);", "int f(void) { return 1; }", "UNJUDGED"),
                ("__attribute__((weak)) int f(void);\nint f(void);",
                 "int f(void) { return 1; }", "UNJUDGED"),
                ("#pragma weak f\nint f(void);", "int f(void) { return 1; }", "UNJUDGED"),
                ('int f(void) __asm__("actual");', "int f(void) { return 1; }", "UNJUDGED"),
                ("int f(void);", "inline int f(void) { return 1; }", "UNJUDGED"),
                ("int f(void);", "int f(void); inline int f(void) { return 1; }", "RIGHT"),
                ("int f(void);", "inline int f(void) { return 1; }\nextern int f(void);", "RIGHT"),
                ("int f(void);", "[[gnu::weak]] int f(void) { return 1; }", "UNJUDGED"),
                ("int f(void);", "extern inline int f(void) { return 1; }", "RIGHT"),
                ("", "static inline int f(void) { return 1; }", "RIGHT")):
            with self.subTest(declaration=declaration, definition=definition):
                local = not declaration
                case, records = self.program({
                    "use.c": (definition if local else declaration) +
                    "\nint run(void) { return f(); }\n",
                    "def.c": definition,
                }, dict(file="use.c"), *([] if local else [dict(file="def.c")]))
                self.assertFalse(any(record["errors"] for record in records), records)
                site = case.site("use.c", "f()", target("use.c" if local else "def.c", "f", 1))
                reason = "uncertain_external_linkage" if expected == "UNJUDGED" else None
                self.assertEqual(outcome(site, records), (expected, reason))

    def test_fortified_strcpy_can_lower_to_strcpy(self):
        case, records = self.program({"use.c": """\
char *strcpy(char *d, const char *s) { char *p = d; while ((*d++ = *s++)) {} return p; }
#define strcpy(d, s) __builtin___strcpy_chk(d, s, __builtin_object_size(d, 0))
char *run(char *d, const char *s) { return strcpy(d, s); }
"""}, dict(file="use.c"))
        site = case.site("use.c", "strcpy(d, s)", target("use.c", "strcpy", 1), nth=1)
        start = site["source_span"]["start_byte"]
        end = site["source_span"]["end_byte"]
        self.assertEqual(records[0]["errors"], 0, records[0]["diagnostics"])
        self.assertCountEqual([c["callee"]["name"] for c in records[0]["calls"]
                               if c["start"] == start and c["end"] in (start, end)],
                              ["__builtin___strcpy_chk", "__builtin_object_size"])
        self.assertEqual(outcome(site, records), ("UNJUDGED", "callee_without_definition"))

    def test_repository_system_header_is_walked(self):
        case, records = self.program({
            "use.c": 'int f(void) { return 7; }\n#include "body.h"\n',
            "body.h": "#pragma GCC system_header\n#define f() f()\n"
                      "static inline int helper(void) { return f(); }\n",
        }, dict(file="use.c"))
        site = case.site("body.h", "f()", target("use.c", "f", 1), nth=2)
        self.assertEqual(outcome(site, records), ("RIGHT", None))

    def test_longer_call_with_unknown_callee_blocks_wrong(self):
        for expansion in ("fp", "missing", "(side(), fp)"):
            with self.subTest(expansion=expansion):
                case, records = self.program({"use.c": f"""\
static int f(int x) {{ return x; }}
static int (*fp)(int) = f;
static int side(void) {{ return 0; }}
int missing(int);
#define WRAP(x) {expansion}
int run(void) {{ return WRAP(0)(2); }}
"""}, dict(file="use.c"))
                self.assertEqual(records[0]["errors"], 0, records[0]["diagnostics"])
                site = case.site("use.c", "WRAP(0)", target("use.c", "f", 1))
                self.assertEqual(outcome(site, records), ("UNJUDGED", "longer_call_unresolved"))

    def test_call_through_a_field_of_the_macro_does_not_hide_its_own_call(self):
        case, records = self.program({"use.c": """\
struct T { void (*release)(void *); };
static struct T table;
static struct T *type_of(void *x) { (void)x; return &table; }
static struct T *TYPE(void *x) { return type_of(x); }
#define TYPE(x) type_of(x)
void run(void *x) { TYPE(x)->release(x); }
"""}, dict(file="use.c"))
        self.assertEqual(records[0]["errors"], 0, records[0]["diagnostics"])
        site = case.site("use.c", "TYPE(x)", target("use.c", "TYPE", 4), nth=1)
        self.assertEqual(outcome(site, records), ("WRONG", None))

    def test_repeated_header_calls_to_two_definitions_on_one_line_abstain(self):
        case, records = self.program({
            "use.c": 'static int f(void) { return 1; } static int g(void) { return 2; }\n'
                     '#define NAME one\n#define RUN() f()\n#include "body.h"\n#undef NAME\n'
                     '#undef RUN\n#define NAME two\n#define RUN() g()\n#include "body.h"\n',
            "body.h": "static int NAME(void) { return RUN(); }\n",
        }, dict(file="use.c"))
        self.assertEqual(records[0]["errors"], 0, records[0]["diagnostics"])
        site = case.site("body.h", "RUN()", target("use.c", "f", 1))
        self.assertEqual(outcome(site, records), ("UNJUDGED", "inclusions_differ"))

    def test_repeated_header_calls_to_one_definition_agree(self):
        case, records = self.program({
            "use.c": '#define NAME one\n#include "body.h"\n#undef NAME\n'
                     '#define NAME two\n#include "body.h"\n',
            "body.h": "static int NAME(void);\n#define C_(a) a##_run\n#define C(a) C_(a)\n"
                      "static int C(NAME)(void) { return NAME(); }\n"
                      "static int NAME(void) { return 1; }\n#undef C\n#undef C_\n",
        }, dict(file="use.c"))
        self.assertEqual(records[0]["errors"], 0, records[0]["diagnostics"])
        site = case.site("body.h", "NAME()", target("body.h", "NAME", 5))
        self.assertEqual(outcome(site, records), ("RIGHT", None))

    def test_repeated_header_calls_that_disagree_abstain(self):
        for second in ("f", "g"):
            with self.subTest(second=second):
                case, records = self.program({
                    "use.c": f"""\
int f(void) {{ return 1; }}
int g(void) {{ return 2; }}
#define NAME first
#include "body.h"
#undef NAME
#define NAME second
#define f {second}
#include "body.h"
""",
                    "body.h": "static int NAME(void) { return f(); }\n",
                }, dict(file="use.c"))
                self.assertEqual(records[0]["errors"], 0, records[0]["diagnostics"])
                site = case.site("body.h", "f()", target("use.c", "f", 1))
                expected = ("RIGHT", None) if second == "f" else ("UNJUDGED", "inclusions_differ")
                self.assertEqual(outcome(site, records), expected)

    def test_field_store_status_reports_disagreement_in_either_order(self):
        case, records = self.program({"use.c": """\
static int f(void) { return 1; }
struct A { int (*cb)(void); };
struct B { int (*cb)(void); };
#ifndef T
#define T A
#endif
static const struct T table = { .cb = f };
int run(void) { return table.cb(); }
"""}, dict(file="use.c"), dict(file="use.c", defines=["T=B"]))
        site = case.site("use.c", "table.cb()", target("use.c", "f", 1),
                         origin="IndirectResolution")
        self.assertEqual(only([site], records[:1])["store"]["status"], "only")
        for order in (records, records[::-1]):
            self.assertEqual(only([site], order)["store"],
                             dict(record=None, field=None, status="fields_differ"))

    def test_argument_origins_skip_continued_line_comments(self):
        for continued, expected in ((1, [0, 1]), (2, [0, 1]), (3, [None, None])):
            with self.subTest(continued=continued):
                comment = ", ( still comment \\\n" * continued + ", ) still comment\n"
                _, records = self.program({"use.c":
                    "static int f(int a, int b) { return a + b; }\n"
                    "int run(void) { return f(1 // " + comment + ", 2); }\n",
                }, dict(file="use.c"))
                self.assertEqual(records[0]["errors"], 0, records[0]["diagnostics"])
                call, = records[0]["calls"]
                self.assertEqual(call["args"], expected)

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
