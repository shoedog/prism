"""`measure oracle c-calls` end to end, on runs that `measure run --sites` wrote."""

from __future__ import annotations

import json
import os
import platform
import subprocess
import sys
import unittest

from ..inputs import sha256_file
from .c_calls_fixtures import Case, libclang, target, write_jsonl
from .helpers import DEFAULT_VERSION, REPO, Workbench, executable, write_tree


class CommandTests(Workbench):
    def setUp(self):
        super().setUp()
        self.case = Case("macro_forward")
        files = {path.name: path.read_bytes() for path in self.case.repo.iterdir()}
        self.make_corpus(files=files)
        self.units = self.work / "units.json"
        self.units.write_bytes((self.case.root / "units.json").read_bytes())

    def measured(self, name, sites, *args):
        """A run whose product printed `sites` as its call-site dump."""
        dump = self.work / f"{name}.sites.jsonl"
        write_jsonl(dump, sites)
        product = executable(self.work / f"prism-{name}", f"""
import sys
args = sys.argv[1:]
if args == ["--version"]:
    print({DEFAULT_VERSION!r})
elif "--dump-sites" in args:
    sys.stdout.write(open({str(dump)!r}).read())
else:
    print('{{"count":1}}')
""")
        out = self.work / name
        self.assert_exit(self.run_kit(*args, binary=product, out=out), 0)
        return out

    def oracle(self, run, *args, out="judged", repo=None, units=None, fixture_guard=False):
        arguments = ("oracle", "c-calls", "--run", run, "--repo", repo or self.source,
                     "--units", units or self.units, "--out", self.work / out, *args)
        if fixture_guard:
            script = ("import sys; from pathlib import Path; from measure import c_calls, cli; "
                      "c_calls.DEFAULT_GUARD = Path(sys.argv.pop(1)); raise SystemExit(cli.main())")
            return subprocess.run([sys.executable, "-c", script, str(self.guard), "--manifest",
                                   str(self.manifest), *map(str, arguments)], cwd=REPO / "scripts",
                                  env=self.env, capture_output=True, text=True, timeout=20)
        return self.kit(*arguments)

    def rows(self, name, out="judged"):
        text = (self.work / out / name).read_text(encoding="utf-8")
        return [json.loads(line) for line in text.splitlines()]

    def sites(self, name, line):
        return [self.case.site("use.c", "f(3)", target("lib.c", name, line))]

    def test_a_missing_libclang_ends_the_command_with_the_remedy(self):
        run = self.measured("head", self.sites("g", 4), "--sites")
        result = self.oracle(run, "--libclang", self.work / "absent.so")
        self.assert_exit(result, 3)
        self.assertIn("--libclang", result.stderr)
        self.assertFalse((self.work / "judged").exists())

    def test_verdicts_transitions_totals_and_receipt(self):
        clang = libclang()
        base = self.measured("base", self.sites("f", 3), "--sites")
        head = self.measured("head", self.sites("g", 4), "--sites")
        result = self.oracle(head, "--base", base)
        self.assert_exit(result, 0)
        row, = self.rows("verdicts.jsonl")
        self.assertEqual((row["target"]["name"], row["verdict"], row["state"]),
                         ("g", "RIGHT", "clean"))
        change, = self.rows("transitions.jsonl")
        self.assertEqual((change["old"]["verdict"], change["new"]["verdict"]), ("WRONG", "RIGHT"))
        totals = json.loads((self.work / "judged/totals.json").read_text())
        self.assertEqual(totals["direct"], {"exact": {"clean": {"RIGHT": 1}}})
        self.assertEqual(totals["transitions"], {"exact WRONG:macro -> exact RIGHT": 1})
        self.assertEqual(totals["units"], {"clean": 3, "with_errors": 0})
        receipt = json.loads((self.work / "judged/c-calls-receipt.json").read_text())
        self.assertEqual(receipt["libclang"], clang.info)
        self.assertEqual(sorted(receipt["artifacts"]),
                         ["parse.jsonl.gz", "totals.json", "transitions.jsonl", "verdicts.jsonl"])
        self.assertEqual(len(receipt["inputs"]["runs"]), 2)
        self.assertIn("direct exact clean: RIGHT 1", result.stdout)

    @unittest.skipUnless(platform.system() == "Darwin", "Darwin SDK headers")
    def test_sdkroot_reaches_the_worker_and_a_unit_can_override_it(self):
        libclang()
        sdk, override = self.work / "SDK with spaces", self.work / "other SDK"
        header = "usr/include/prism_sdk_test.h"
        for root, number in ((sdk, 1), (override, 2)):
            write_tree(root, {header: f"#define SDK_NUMBER {number}\n"})
        check = "#include <prism_sdk_test.h>\n#if SDK_NUMBER != EXPECTED\n#error wrong SDK\n#endif\n"
        commit = self.commit_files({"sdk.c": check})
        self.write_manifest({self.key: dict(self.entry, commit=commit)})
        units = [dict(file="sdk.c", defines=["EXPECTED=1"])]
        self.units.write_text(json.dumps({"units": units}), encoding="utf-8")
        head = self.measured("head", [], "--sites")
        self.env["SDKROOT"] = str(sdk)
        self.assert_exit(self.oracle(head, out="default-sdk", fixture_guard=True), 0)
        totals = json.loads((self.work / "default-sdk/totals.json").read_text())
        self.assertEqual(totals["units"], {"clean": 1, "with_errors": 0})
        units.append(dict(file="sdk.c", defines=["EXPECTED=2"], sysroot=str(override)))
        self.units.write_text(json.dumps({"units": units}), encoding="utf-8")
        result = self.oracle(head, fixture_guard=True)
        self.assert_exit(result, 0)
        totals = json.loads((self.work / "judged/totals.json").read_text())
        self.assertEqual(totals["units"], {"clean": 2, "with_errors": 0})
        receipt = json.loads((self.work / "judged/c-calls-receipt.json").read_text())
        self.assertEqual(receipt["sdkroot"], str(sdk))

    def test_majority_of_units_with_errors_warns_once_and_keeps_exit_zero(self):
        libclang()
        head = self.measured("head", [], "--sites")
        write_tree(self.source, {"bad.c": "#error example parse error\n"})
        units = [dict(file="bad.c"), dict(file="lib.c")]
        self.units.write_text(json.dumps({"units": units}), encoding="utf-8")
        result = self.oracle(head, out="half", fixture_guard=True)
        self.assert_exit(result, 0)
        self.assertNotIn("warning:", result.stderr)
        self.assertNotIn("warning", json.loads((self.work / "half/totals.json").read_text()))
        self.units.write_text(json.dumps({"units": units + units[:1]}), encoding="utf-8")
        result = self.oracle(head, fixture_guard=True)
        self.assert_exit(result, 0)
        warnings = [line for line in result.stderr.splitlines() if "warning:" in line]
        self.assertEqual(len(warnings), 1, result.stderr)
        warning, = warnings
        self.assertIn("2 of 3", warning)
        self.assertIn("example parse error", warning)
        totals = json.loads((self.work / "judged/totals.json").read_text())
        self.assertEqual(totals["warning"], warning.removeprefix("warning: "))

    def test_the_repository_must_hold_the_bytes_that_prism_read(self):
        libclang()
        head = self.measured("head", self.sites("g", 4), "--sites")
        (self.source / "use.c").write_text('#include "m.h"\n\nint run(void) { return f(3); }\n',
                                           encoding="utf-8")
        result = self.oracle(head)
        self.assert_exit(result, 2)
        self.assertIn("use.c", result.stderr)
        self.assertEqual(list((self.work / "judged").iterdir()), [])

    def test_a_unit_outside_the_run_is_listed_in_the_receipt(self):
        libclang()
        head = self.measured("head", self.sites("g", 4), "--sites")
        (self.source / "extra.c").write_text("int extra;\n", encoding="utf-8")
        units = json.loads(self.units.read_text(encoding="utf-8"))
        units["units"].append({"file": "extra.c"})
        self.units.write_text(json.dumps(units), encoding="utf-8")
        self.assert_exit(self.oracle(head), 0)
        receipt = json.loads((self.work / "judged/c-calls-receipt.json").read_text())
        self.assertEqual(receipt["inputs"]["files_not_in_run"], ["extra.c"])

    def test_a_base_run_of_another_corpus_is_refused(self):
        libclang()
        base = self.measured("base", self.sites("f", 3), "--sites")
        first = {self.key: self.entry}
        files = {path.name: path.read_bytes() for path in self.case.repo.iterdir()}
        self.source, self.key = self.work / "other", "Y"
        self.make_corpus(files=files)
        self.write_manifest({**first, self.key: self.entry})
        head = self.measured("head", self.sites("g", 4), "--sites")
        result = self.oracle(head, "--base", base)
        self.assert_exit(result, 2)
        self.assertIn("--base and --run differ", result.stderr)

    def test_linked_units_use_the_target_parent_and_refuse_main_file_escapes(self):
        libclang()
        head = self.measured("head", self.sites("g", 4), "--sites")
        units = self.work / "config" / "units.json"
        write_tree(units.parent, {"ov/pick.h": "#define PICK 1\n"})
        write_tree(self.source, {"check.c": "#include <pick.h>\n#if PICK != 1\n"
                                            "#error wrong overlay\n#endif\n"})
        contents = json.dumps({"units": [{"file": "check.c", "overlay": "ov"}]})
        units.write_text(contents, encoding="utf-8")
        linked = self.work / "linked.json"
        linked.symlink_to(units)
        self.assert_exit(self.oracle(head, units=linked, fixture_guard=True), 0)
        totals, = self.rows("totals.json")
        self.assertEqual(totals["units"], {"clean": 1, "with_errors": 0})
        receipt, = self.rows("c-calls-receipt.json")
        self.assertEqual(receipt["inputs"]["units_sha256"], sha256_file(units))

        outside = self.work / "outside.c"
        outside.write_text("int outside;\n", encoding="utf-8")
        (self.source / "linked.c").symlink_to(outside)
        units.write_text(json.dumps({"units": [{"file": "linked.c"}]}), encoding="utf-8")
        refusal = self.oracle(head, units=linked, out="refused", fixture_guard=True)
        self.assert_exit(refusal, 2)
        self.assertIn("linked.c is not a file below --repo", refusal.stderr)

    def test_refused_inputs(self):
        libclang()
        plain = self.measured("plain", self.sites("g", 4))
        result = self.oracle(plain)
        self.assert_exit(result, 2)
        self.assertIn("--sites", result.stderr)
        head = self.measured("head", self.sites("g", 4), "--sites")
        bad = self.work / "bad.json"
        for units, message in (
                ({"units": []}, "units"),
                ({"units": ["use.c"]}, "each unit"),
                ({"units": [{"file": "use.c", "extra": 1}]}, "extra"),
                ({"units": [{"file": "../use.c"}]}, "use.c"),
                ({"units": [{"file": "absent.c"}]}, "absent.c"),
                ({"units": [{"file": "use.c", "defines": "A"}]}, "defines"),
                ({"units": [{"file": "use.c", "sysroot": "nowhere"}]}, "sysroot"),
                ({"units": [{"file": "use.c", "overlay": "nowhere"}]}, "nowhere")):
            with self.subTest(units=units):
                bad.write_text(json.dumps(units), encoding="utf-8")
                result = self.oracle(head, units=bad)
                self.assert_exit(result, 2)
                self.assertIn(message, result.stderr)
        inside = self.oracle(head, out="corpus/judged")
        self.assert_exit(inside, 2)

    def test_a_host_quiet_marker_stops_before_the_parse(self):
        libclang()
        head = self.measured("head", self.sites("g", 4), "--sites")
        self.env["HOST_QUIET_DIR"] = str(self.work / "quiet")
        holder = [sys.executable, str(REPO / "scripts" / "hostquiet" / "host_quiet.py")]
        subprocess.run([*holder, "acquire", "--owner", "test", "--step", "c-calls",
                        "--expected-secs", "600", "--pid", str(os.getpid())],
                       env=self.env, check=True, capture_output=True)
        result = self.oracle(head)
        self.assert_exit(result, 75)
        self.assertIn("host-quiet", result.stderr)


if __name__ == "__main__":
    unittest.main()
