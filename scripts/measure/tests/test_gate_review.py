"""Review gate admission, structured arguments, and population accounting."""

from __future__ import annotations

from copy import deepcopy
import json
from pathlib import Path
import re
import shutil
from unittest.mock import patch

from measure import gate_review_args

from .gate_fixtures import GateFixture, GateWorkbench, QUIET, read_json, require_gate, section
from .helpers import DEFAULT_VERSION, sha256_of
from .test_population import METRICS, ReviewFixture, spec_for


class GateReviewTests(GateFixture, ReviewFixture):
    def make_arm(self, role, *args, version=DEFAULT_VERSION, **options):
        binary = super().make_arm(role, *args, **options)
        old = repr(DEFAULT_VERSION + f" fixture {role}" + chr(10))
        source = binary.read_text()
        self.assertIn(old, source)
        banner = f"slicing 1.2.3 ({version})\n"
        binary.write_text(source.replace(old, repr(banner)))
        return binary

    def review_plan(self, **options):
        step = dict(id="review", do="review-diff", population=self.population.name,
                    clones=str(self.clones), arms=[dict(name=name, binary=name, args=[])
                                                   for name in ("base", "head")],
                    expect={"ok": {"min": 1}, "presence_changes": 0})
        step.update(options)
        return self.plan([step], **self.binaries)

    def gate_review(self, plan, expected=0, *, pin=None):
        self.gate(plan, expected=expected, pin=self.pin(plan) if pin is None else pin)
        return self.step("review")

    def test_review_child_versions_structured_arguments_and_clean_environment(self):
        """n3-9, n2-11, n4-19, gate-024: real review child records pinned arms and literal argv."""
        require_gate("gate_steps")
        self.make_population()
        self.env["PRISM_TEST_INHERITED"] = "must not reach the product"
        self.env["PRISM_EDGES_BYTES"] = "1"
        self.env["GIT_CONFIG_GLOBAL"] = "/dev/null"
        plan = self.review_plan()
        arm = plan["steps"][0]["arms"][1]
        arm["args"] = ["--taint-source", "src.ts:3"]
        step = self.gate_review(plan)
        self.assertEqual((step["status"], step["metrics"]["ok"]), ("pass", 1))
        review = read_json(self.out / "review/review-receipt.json")
        self.assertEqual((review["gate_sha256"], review["gate_step_id"]), (self.pin(plan), "review"))
        self.assertEqual(review["arms"]["head"]["arm_args"], ["--taint-source", "src.ts:3"])
        log = self.attempts()
        self.assertEqual([row["role"] for row in log], ["base", "head"])
        self.assertIn("src.ts:3", log[1]["argv"])
        for row in self.fake_log():
            self.assertFalse(any(key.startswith("PRISM_") for key in row["env"]))
        inputs = json.dumps(self.record("review")["inputs"], sort_keys=True)
        self.assertIn("PRISM_TEST_INHERITED", inputs)
        self.assertIn("PRISM_EDGES_BYTES", inputs)
        self.assertNotIn(self.env["PRISM_TEST_INHERITED"], inputs)

    def test_review_version_pin_is_checked_for_each_arm(self):
        """n3-9/n2-13: fresh review arms with incorrect or invalid pins cannot contribute."""
        require_gate("gate_steps")
        self.make_population()
        for role in ("base", "head"):
            self.next_output(f"invalid-{role}")
            plan = self.review_plan()
            plan["binaries"][role]["expect_version"] = "abc"
            self.gate_review(plan, 2)
            self.assert_no_launch()
            self.next_output(f"mismatch-{role}")
            self.make_arm(role, version="f" * 12)
            failed = self.gate_review(self.review_plan(), 2)
            self.assertEqual(failed["claim_scope"], "none")
            self.assertEqual(self.result()["product_steps"], [])
            self.assertFalse(any(row["role"] == role for row in self.attempts()))
            self.make_arm(role)
        self.next_output("both-matching")
        self.gate_review(self.review_plan())

    def test_review_credit_requires_eligible_lines_and_a_declared_claim(self):
        """f5, n2-12: zero-line review is control; a populated unstated claim is execution."""
        require_gate("gate_credit")
        self.make_population(spec=spec_for({}), edits={"README.md": "no selected source lines\n"})
        step = self.gate_review(self.review_plan())
        self.assertEqual((step["metrics"]["ok"], step["claim_scope"]), (1, "control"))
        self.assertEqual(self.result()["product_steps"], [])
        self.next_output("populated")
        self.parent = self.commit
        self.make_population()
        plan = self.review_plan()
        step = self.gate_review(plan)
        self.assertEqual((step["metrics"]["ok"], step["claim_scope"]), (1, "product"))
        self.next_output("descriptive")
        plan["steps"][0].pop("expect")
        self.assertEqual(self.gate_review(plan)["claim_scope"], "execution")

    def test_reused_run_binds_population_and_clones_path_is_a_locator(self):
        """gate-011, n4-5: a clone move preserves the decision; population registration does not."""
        require_gate("gate_decision")
        self.make_population()
        runner = GateWorkbench()
        runner.setUp()
        self.addCleanup(runner.doCleanups)
        population = runner.work / self.population.name
        shutil.copyfile(self.population, population)
        plan = self.review_plan()
        plan["steps"].insert(0, runner.run_step("analysis"))
        plan["binaries"]["analysis"] = {"path": str(runner.fake), "expect_version": DEFAULT_VERSION}
        pin = runner.pin(plan)
        previous = runner.prior_run(plan, "analysis", runner.work / "prior", gate_pin=pin,
                                    prediction=runner.prediction)
        plan = runner.reuse(plan, "analysis", previous)
        clones = self.clones.rename(self.clones.with_name("relocated clones"))
        plan["steps"][-1]["clones"] = str(clones)
        runner.next_output("relocated")
        runner.gate(plan, pin=pin)
        self.assertEqual(runner.result()["gate_sha256"], pin)
        self.assertEqual(runner.result()["product_steps"], ["review"])
        self.assertEqual(runner.fake_log(), [])
        self.log.unlink()

        population.write_bytes(population.read_bytes() + b"\n")
        runner.next_output("changed-population")
        new_pin = runner.pin(plan)
        self.assertNotEqual(new_pin, pin)
        runner.gate(plan, expected=2, pin=new_pin)
        runner.assert_no_launch()
        self.assertEqual(self.fake_log(), [])

    def test_duplicate_spec_digests_count_ordinals_and_distinct_diffs_separately(self):
        """n1-28: two successful ordinals for the same spec count as one distinct diff."""
        require_gate("gate_credit")
        self.make_population(ordinals=(1, 2))
        plan = self.review_plan(expect={"ok": {"min": 2}, "presence_changes": 0})
        step = self.gate_review(plan)
        self.assertEqual((step["metrics"]["ok"], step["claim_scope"]), (2, "product"))
        population = section(self.report(), "Population and denominators")
        self.assertRegex(population, r"(?i)2\s+of\s+2")
        self.assertRegex(population, r"(?i)(?:1\s+distinct diff|distinct diff[s ]*[:=]\s*1)")

    def same_binary(self, left, right, **options):
        plan = self.review_plan(**{"review_args": "--algorithm taint", **options})
        plan["binaries"]["head"]["path"] = plan["binaries"]["base"]["path"]
        plan["steps"][0]["arms"][0]["args"], plan["steps"][0]["arms"][1]["args"] = left, right
        return plan

    def test_review_arguments_outside_the_closed_grammar_refuse_at_preflight(self):
        """n4-2, S5 fold 2: only four options are admitted; anything else refuses naming the option."""
        require_gate("gate_credit")
        self.make_population()
        refused = (
            ("review-min-severity", ["--review-min-severity", "suggestion"], "--review-min-severity"),
            ("min-severity-equals", ["--review-min-severity=suggestion"], "--review-min-severity"),
            ("no-cache", ["--no-cache"], "--no-cache"),
            ("cache-dir", ["--cache-dir", "isolated cache"], "--cache-dir"),
            ("full-slices", ["--review-full-slices"], "--review-full-slices"),
            ("caller-depth", ["--caller-depth", "3"], "--caller-depth"),
            ("files", ["--files=absent.ts"], "--files"),
            ("files-spaced", ["--files", "absent.ts"], "--files"),
            ("short-algorithm", ["-a", "taint"], "-a"),
            ("spiral", ["--spiral-max-ring", "3"], "--spiral-max-ring"),
            ("barrier-depth", ["--barrier-depth", "3"], "--barrier-depth"),
            ("compile-commands", ["--compile-commands", "cc.json"], "--compile-commands"),
            ("old-repo", ["--old-repo", "old"], "--old-repo"),
            ("abbreviation", ["--resol", "scoped"], "--resol"),
            ("positional", ["taint"], "taint"),
        )
        for label, args, option in refused:
            for where in ("arm", "shared"):
                with self.subTest(label=label, where=where):
                    plan = self.review_plan()
                    if where == "arm":
                        plan["steps"][0]["arms"][1]["args"] = args
                    else:
                        plan["steps"][0]["review_args"] = " ".join(["--algorithm taint", *args])
                    for declared in (False, True):
                        self.next_output(f"{label}-{where}-{declared}")
                        plan["steps"][0]["identity_control"] = declared
                        self.gate_review(plan, 2)
                        self.assert_no_launch()
                        self.assertIn(f"review option outside the gate grammar: {option}", self.diagnostic)
        bad_values = (
            ("source-not-file-line", ["--taint-source", "std::exec"]),
            ("source-no-line", ["--taint-source", "src.ts"]),
            ("source-letters", ["--taint-source", "src.ts:x"]),
            ("algorithm-unknown", ["--algorithm", "nosuch"]),
            ("algorithm-alias", ["--algorithm", "taint_analysis"]),
            ("algorithm-empty-member", ["--algorithm", "taint,"]),
            ("algorithm-preset-in-list", ["--algorithm", "review,taint"]),
            ("resolution-unknown", ["--resolution", "both"]),
            ("resolution-case", ["--resolution", "Scoped"]),
            ("confidence-unknown", ["--min-confidence", "none"]),
            ("missing-value", ["--min-confidence"]),
        )
        for label, args in bad_values:
            with self.subTest(label=label):
                plan = self.review_plan(review_args="--algorithm taint")
                plan["steps"][0]["arms"][1]["args"] = [a for a in args]
                if args[0] == "--algorithm":
                    plan["steps"][0]["review_args"] = ""
                self.next_output(f"value-{label}")
                self.gate_review(plan, 2)
                self.assert_no_launch()
                self.assertIn(args[0], self.diagnostic)
        # Control: the grammar's own options are admitted and distinguish arms.
        self.next_output("grammar-control")
        plan = self.same_binary([], ["--taint-source", "src.ts:3"])
        self.assertEqual(self.gate_review(plan)["claim_scope"], "product")

    def test_same_binary_arms_need_a_difference_in_normalised_grammar(self):
        """n4-2, O3, S5 fold 2: spelling is not a difference; the normalised effective grammar is."""
        require_gate("gate_credit")
        self.make_population()
        same = (
            ("equals-spelling", ["--resolution", "scoped"], ["--resolution=scoped"], "--algorithm taint"),
            ("reordered", ["--resolution", "scoped", "--min-confidence", "exact"],
             ["--min-confidence=exact", "--resolution=scoped"], "--algorithm taint"),
            ("algorithm-case", ["--algorithm=taint"], ["--algorithm=Taint"], "--resolution scoped"),
            ("algorithm-upper", ["--algorithm", "taint"], ["--algorithm", "TAINT"], "--resolution scoped"),
            ("taint-source-set", ["--taint-source", "a.ts:1", "--taint-source", "b.ts:2"],
             ["--taint-source=b.ts:2", "--taint-source", "a.ts:1", "--taint-source", "a.ts:1"],
             "--algorithm taint"),
            ("taint-source-line-spelling", ["--taint-source", "a.ts:1"], ["--taint-source", "a.ts:01"],
             "--algorithm taint"),
            # S5 fold 3 F1: resolution and the confidence floor never reach the forced JSON findings.
            ("scoped-vs-nominal", ["--resolution", "scoped"], ["--resolution", "nominal"], "--algorithm taint"),
            ("scoped-vs-nominal-equals", ["--resolution=scoped"], ["--resolution=nominal"],
             "--algorithm taint"),
            ("default-spelling", [], ["--resolution", "nominal"], "--algorithm taint"),
            ("min-confidence", [], ["--min-confidence", "exact"], "--algorithm taint"),
            ("min-confidence-values", ["--min-confidence", "nameonly"], ["--min-confidence", "exact"],
             "--algorithm taint"),
            # Fold 3 F4 (Opus r3 item 1): lists are sets, and traversal-only members emit no findings.
            ("list-order", ["--algorithm", "taint,absence"], ["--algorithm", "absence,taint"], ""),
            ("list-order-case", ["--algorithm", "taint,absence"], ["--algorithm=ABSENCE,Taint"], ""),
            ("traversal-added", ["--algorithm", "taint"], ["--algorithm", "taint,originaldiff"], ""),
            ("traversal-only-lists", ["--algorithm", "originaldiff,leftflow"],
             ["--algorithm", "thin,originaldiff"], ""),
            ("preset-vs-list", ["--algorithm", "review"], ["--algorithm", ",".join(sorted(
                gate_review_args.REVIEW_SUITE))], ""),
        )
        for label, left, right, shared in same:
            with self.subTest(label=label):
                plan = self.same_binary(left, right, review_args=shared)
                self.next_output(f"refused-{label}")
                self.gate_review(plan, 2)
                self.assert_no_launch()
                self.assertIn("identity_control", self.diagnostic)
                self.next_output(f"declared-{label}")
                plan["steps"][0]["identity_control"] = True
                self.assertEqual(self.gate_review(plan)["claim_scope"], "control")
        earned = (
            ("taint-sources", ["--taint-source", "a.ts:1"], ["--taint-source", "b.ts:1"]),
            ("taint-source-line", ["--taint-source", "a.ts:1"], ["--taint-source", "a.ts:2"]),
            ("taint-source-added", ["--taint-source", "a.ts:1"],
             ["--taint-source", "a.ts:1", "--taint-source", "b.ts:1"]),
            # The closed positive list: a difference in the finding-producing algorithm set.
            ("algorithm-added", ["--algorithm", "taint"], ["--algorithm", "taint,absence"], ""),
            ("algorithm-swapped", ["--algorithm", "taint"], ["--algorithm", "absence"], ""),
            ("preset-vs-subset", ["--algorithm", "review"], ["--algorithm", "taint,absence"], ""),
        )
        for label, left, right, *shared in earned:
            with self.subTest(label=label):
                plan = self.same_binary(left, right, **({"review_args": shared[0]} if shared else {}))
                self.next_output(f"earned-{label}")
                self.assertEqual(self.gate_review(plan)["claim_scope"], "product")
        # A shared algorithm and an arm algorithm are one option: the product rejects the repeat.
        self.next_output("duplicate-single-valued")
        plan = self.review_plan()
        plan["steps"][0]["arms"][1]["args"] = ["--algorithm", "fullflow"]
        self.gate_review(plan, 2)
        self.assertIn("duplicate review option: --algorithm", self.diagnostic)
        # An inactive taint source (the algorithm cannot run taint) is no treatment.
        self.next_output("inactive-taint-source")
        plan = self.review_plan(review_args="--algorithm leftflow")
        plan["binaries"]["head"]["path"] = plan["binaries"]["base"]["path"]
        plan["steps"][0]["arms"][1]["args"] = ["--taint-source", "src.ts:3"]
        self.gate_review(plan, 2)
        self.assertIn("identity_control", self.diagnostic)
        # Different executables always distinguish arms, but their arguments stay in the grammar.
        self.next_output("different-executables-same-args")
        plan = self.review_plan()
        self.assertEqual(self.gate_review(plan)["claim_scope"], "product")
        self.next_output("different-executables-outside-grammar")
        plan["steps"][0]["arms"][1]["args"] = ["--caller-depth", "3"]
        self.gate_review(plan, 2)
        self.assertIn("review option outside the gate grammar: --caller-depth", self.diagnostic)

    def test_review_preflight_refuses_unrunnable_ineffective_and_unrepresentable_arguments(self):
        """S5 fold 3 F2/F4: one reason per class, before any launch; each class has a passing control."""
        require_gate("gate_credit")
        self.make_population()
        operand = "review algorithm needs operands the grammar cannot supply: "
        cases = (
            ("chop", ["--algorithm", "chop"], operand + "chop"),
            ("conditioned", ["--algorithm=conditioned"], operand + "conditioned"),
            ("delta", ["--algorithm", "DELTA"], operand + "delta"),
            ("all-preset", ["--algorithm", "all"], operand + "all"),
            ("list-with-chop", ["--algorithm", "taint,chop"], operand + "chop"),
            ("list-with-delta", ["--algorithm", "delta,absence"], operand + "delta"),
            ("source-overflow", ["--algorithm", "taint", "--taint-source", "src.ts:18446744073709551616"],
             "taint source line outside the representable range"),
            ("source-overflow-shared-valid", ["--algorithm", "taint", "--taint-source", "a.ts:1",
                                              "--taint-source", "b.ts:99999999999999999999"],
             "taint source line outside the representable range"),
            ("floor-on-traversal", ["--algorithm", "originaldiff", "--min-confidence", "exact"],
             "confidence floor has no effect on traversal-only algorithms"),
            ("floor-on-traversal-list", ["--min-confidence=nameonly", "--algorithm", "leftflow,thin"],
             "confidence floor has no effect on traversal-only algorithms"),
            ("floor-without-algorithm", ["--min-confidence", "exact"],
             "confidence floor has no effect on traversal-only algorithms"),
            ("repeat", ["--algorithm", "taint,taint"], "repeated algorithm in a list"),
            ("repeat-traversal", ["--algorithm", "originaldiff,originaldiff"],
             "repeated algorithm in a list"),
            ("repeat-case", ["--algorithm", "taint,absence,TAINT"], "repeated algorithm in a list"),
        )
        for label, args, reason in cases:
            for where in ("arm", "shared"):
                with self.subTest(label=label, where=where):
                    plan = self.review_plan(review_args="")
                    if where == "arm":
                        plan["steps"][0]["arms"][1]["args"] = args
                    else:
                        plan["steps"][0]["review_args"] = " ".join(args)
                    for declared in (False, True):
                        self.next_output(f"{label}-{where}-{declared}")
                        plan["steps"][0]["identity_control"] = declared
                        self.gate_review(plan, 2)
                        self.assert_no_launch()
                        self.assertIn(reason, self.diagnostic)
        controls = (
            ("plain-taint", ["--algorithm", "taint"]),
            ("taint-absence", ["--algorithm", "taint,absence"]),
            ("floor-with-taint", ["--algorithm", "taint", "--min-confidence", "exact"]),
            ("floor-with-mixed-list", ["--algorithm", "originaldiff,taint", "--min-confidence", "exact"]),
            ("boundary-source", ["--algorithm", "taint", "--taint-source", "src.ts:18446744073709551615"]),
        )
        for label, args in controls:
            with self.subTest(control=label):
                self.next_output(f"control-{label}")
                plan = self.review_plan(review_args=" ".join(args))
                self.assertEqual(self.gate_review(plan)["status"], "pass")

    def test_every_algorithm_class_matches_the_grammar_tables(self):
        """S5 fold 3 F2/F4: operand, finding and traversal-only names partition the algorithm list."""
        names = gate_review_args.ALGORITHMS
        groups = (gate_review_args.FINDING, frozenset(gate_review_args.OPERANDS), gate_review_args.TRAVERSAL)
        self.assertEqual(frozenset().union(*groups), names)
        self.assertEqual(sum(len(group) for group in groups), len(names))
        self.assertEqual(sorted(gate_review_args.TRAVERSAL), sorted((
            "originaldiff", "parentfunction", "leftflow", "fullflow", "thin", "relevant", "barrier",
            "spiral", "circular", "quantum", "horizontal", "vertical", "angle", "3d", "gradient", "phantom")))
        for name in gate_review_args.TRAVERSAL:
            with self.assertRaisesRegex(ValueError, "confidence floor has no effect"):
                gate_review_args.effective(["--algorithm", name, "--min-confidence", "exact"])
        for name in gate_review_args.FINDING:
            gate_review_args.effective(["--algorithm", name, "--min-confidence", "exact"])
        for name in gate_review_args.OPERANDS:
            with self.assertRaisesRegex(ValueError, "needs operands the grammar cannot supply: " + name):
                gate_review_args.effective(["--algorithm", name])

    def test_bounds_that_cannot_fail_are_not_claims(self):
        """F2 (S5 fold 2): input-determined fields and zero lower bounds earn execution at most."""
        require_gate("gate_credit")
        self.make_population()
        cases = (
            ("min-zero-only", {"ok": {"min": 1}, "ambiguous_bags": {"min": 0}}, "execution"),
            ("min-negative", {"ok": {"min": 1}, "presence_changes": {"min": -3}}, "execution"),
            ("population", {"ok": {"min": 1}, "population": 1}, "execution"),
            ("selected", {"ok": {"min": 1}, "selected": {"min": 1}}, "execution"),
            ("sample-size", {"ok": {"min": 1}, "sample_size": 1}, "execution"),
            ("seed", {"ok": {"min": 1}, "seed": {"min": 1}}, "execution"),
            ("distinct-diffs", {"ok": {"min": 1}, "distinct_diffs": {"min": 1}}, "execution"),
            ("max-zero", {"ok": {"min": 1}, "ambiguous_bags": {"max": 0}}, "product"),
            ("min-and-max", {"ok": {"min": 1}, "presence_changes": {"min": 0, "max": 0}}, "product"),
            ("exact-zero", {"ok": {"min": 1}, "presence_changes": 0}, "product"),
        )
        for label, expect, scope in cases:
            with self.subTest(label=label):
                self.next_output(label)
                step = self.gate_review(self.review_plan(expect=expect))
                self.assertEqual(step["claim_scope"], scope)
                self.assertEqual(self.result()["product_steps"], ["review"] if scope == "product" else [])

    def test_missing_clones_or_repo_refuse_before_any_launch(self):
        """O5 (S5 fold 1): an unavailable clone locator is refused in preflight, not by a later step."""
        require_gate("gate_decision")
        self.make_population()
        empty = self.work / "empty-clones"
        empty.mkdir()
        for label, clones in (("missing-directory", self.work / "no-such-clones"),
                              ("missing-repo", empty)):
            with self.subTest(label=label):
                plan = self.review_plan(clones=str(clones))
                self.next_output(label)
                self.gate_review(plan, 2)
                self.assert_no_launch()
                self.assertIn("clones", self.diagnostic)
        self.next_output("only-unselected-repo-not-required")
        self.gate_review(self.review_plan(only=[1]))

    def test_partial_population_names_each_refusal_without_zero_filling(self):
        """gate-014, known-s4-5: the 100 ok / 20 gitlink-refused accounting is explicit."""
        require_gate("gate_steps")
        self.make_population(ordinals=range(1, 121))
        self.git("update-index", "--add", "--cacheinfo", f"160000,{self.commit},vendor/dep")
        self.git("-c", "user.name=Test", "-c", "user.email=test@example.invalid",
                 "-c", "commit.gpgsign=false", "commit", "-q", "--amend", "--no-edit")
        bad_commit, bad_tree = self.git("rev-parse", "HEAD"), self.git("rev-parse", "HEAD^{tree}")
        for row in self.registration["diffs"][100:]:
            row.update(commit=bad_commit, tree=bad_tree)
        self.write_population()
        step = self.gate_review(self.review_plan(sample=0, allow_empty=True), 1)
        self.assertEqual((step["child_exit"], step["metrics"]["ok"]), (1, 100))
        refused = list(range(101, 121))
        self.assertEqual(step["metrics"]["refused_ordinals"], refused)
        rows = [json.loads(line) for line in (self.out / "review/per-diff.jsonl").read_bytes().splitlines()]
        self.assertEqual([row["ordinal"] for row in rows if row["status"] == "ok"], list(range(1, 101)))
        self.assertEqual([row["ordinal"] for row in rows if row["status"] == "refused"], refused)
        population = section(self.report(), "Population and denominators")
        self.assertIn("100 of 120", population)
        self.assertIn("gitlink", population)
        self.assertRegex(population, r"scope `population`")
        limits = section(self.report(), "Limits")
        self.assertRegex(limits, r"(?i)unmeasured")
        self.assertIn("gitlink", limits)
        self.assertIn(json.dumps(refused, separators=(",", ":")), limits)
        for row in rows[100:]:
            self.assertTrue(all(row[key] is None for key in METRICS))
            self.assertIn("gitlink", row["reason"])
            self.assertRegex(population, rf"\b{row['ordinal']}\b")
        self.assertEqual(self.result()["product_steps"], [])
        self.next_output("only-refused")
        step = self.gate_review(self.review_plan(only=[101], allow_empty=True), 1)
        self.assertEqual((step["metrics"]["ok"], step["metrics"]["refused_ordinals"]), (0, [101]))
        self.assertRegex(section(self.report(), "Population and denominators"), r"scope `subset`")

    def test_review_population_binary_and_row_identity_mismatch_refuse(self):
        """known-s4-3, known-s4-5: gate expectations independently bind the live receipt and row identity."""
        require_gate("gate_steps")
        from measure import review_diff, review_receipt

        self.make_population()
        plan = self.review_plan()
        self.gate_review(plan)
        real_publish = review_diff.publish
        for kind in ("population", "binary", "row-tree"):
            with self.subTest(kind=kind):
                self.next_output(kind)

                def publish(out, stage, registered, arms, rows, size, seed, artifacts, gate, step):
                    arms, rows = deepcopy(arms), deepcopy(rows)
                    if kind == "population":
                        substitute = self.work / "alternate-population.json"
                        substitute.write_bytes(self.population.read_bytes() + b"\n")
                        registered = review_diff.population.load(substitute)
                    elif kind == "binary":
                        arms["head"]["binary"]["sha256"] = "f" * 64
                    else:
                        for arm in rows[0]["arms"].values():
                            arm["input_before_sha256"] = arm["input_after_sha256"] = "f" * 64
                    real_publish(out, stage, registered, arms, rows, size, seed, artifacts, gate, step)
                    review_receipt.admit(out, population=substitute if kind == "population" else self.population)

                with patch.object(review_diff, "publish", side_effect=publish):
                    self.gate_review(plan, 2)
                self.assertEqual(self.result()["result"], "refused")
                self.assertEqual(self.result()["product_steps"], [])

    def test_review_guard_and_quiet_helper_identity_mismatch_refuse(self):
        """known-s4-3, known-s4-5: a live child measuring under a substituted guard input cannot pass."""
        require_gate("gate_steps")
        from measure import review_diff

        self.make_population()
        plan = self.review_plan()
        self.gate_review(plan)
        original_init = review_diff.ReviewExecution.__init__
        for kind in ("guard", "quiet-helper"):
            with self.subTest(kind=kind):
                self.next_output(f"substituted-{kind}")
                other = self.work / kind / "bin/guard"
                other.parent.mkdir(parents=True)
                shutil.copy2(self.guard, other)
                helper = other.parent.parent / "hostquiet/host_quiet.py"
                helper.parent.mkdir()
                shutil.copyfile(self.quiet_helper, helper)
                path = other if kind == "guard" else helper
                with path.open("ab") as fixture:
                    fixture.write(b"\n# not the registered launch input\n")

                def swapped(execution, stage, guard, arms):
                    original_init(execution, stage, other, arms)

                with patch.object(review_diff.ReviewExecution, "__init__", swapped):
                    self.gate_review(plan, 2)
                self.assertEqual(self.result()["result"], "refused")
                self.assertEqual(self.result()["product_steps"], [])

    def test_review_gate_refuses_contradictory_quiet_states(self):
        """known-s4-5: quiet event, reason, and tail must agree across selected ordinals."""
        require_gate("gate_steps")
        from measure import review_diff, review_receipt
        from .test_review_diff import ReviewFoldOneTests

        self.make_population(ordinals=(1, 2))
        plan = self.review_plan()
        live_guard = self.guard.read_bytes()
        self.make_guard({"review": (75, QUIET)})
        step = self.gate_review(plan, 75)
        self.assertEqual(step["status"], "refused")
        self.assertEqual(step["metrics"]["refused_ordinals"], [1, 2])
        real_publish = review_diff.publish
        for kind in ("success-after-quiet", "wrong-reason", "wrong-tail", "no-event",
                     "nonquiet-guard-refused"):
            with self.subTest(kind=kind):
                self.next_output(kind)
                if kind == "success-after-quiet":
                    self.guard.write_bytes(live_guard)

                def publish(out, stage, registered, arms, rows, size, seed, artifacts, gate, step):
                    arms, rows, artifacts = deepcopy(arms), deepcopy(rows), dict(artifacts)
                    if kind == "success-after-quiet":
                        ReviewFoldOneTests.quiet_first_ordinal(self)(rows, {"arms": arms, "artifacts": artifacts})
                    elif kind == "wrong-reason":
                        rows[0]["reason"] = "review-guard-failed"
                    elif kind == "wrong-tail":
                        rows[1]["reason"] = "review-input-changed"
                    elif kind == "no-event":
                        rows[0]["arms"]["base"]["guard_status"] = None
                    else:
                        rows[0]["reason"] = "review-guard-failed"
                        rows[0]["arms"]["base"]["guard_status"] = {
                            "kind": "guard_error", "launched": False, "child_exit": None}
                    real_publish(out, stage, registered, arms, rows, size, seed, artifacts, gate, step)
                    review_receipt.admit(out, population=self.population)

                with patch.object(review_diff, "publish", side_effect=publish):
                    self.gate_review(plan, 2)
                self.assertEqual(self.result()["result"], "refused")
                self.make_guard({"review": (75, QUIET)})

    def test_review_head_launch_requires_usable_base_and_matching_pre_arm_input(self):
        """known-s4-5: a failed head still needs a decodable base envelope and equal pre-arm state."""
        require_gate("gate_steps")
        from measure import receipt, review_diff, review_receipt

        self.make_population()
        self.make_arm("head", exit_code=7)
        plan = self.review_plan()
        step = self.gate_review(plan, 1)
        self.assertEqual((step["status"], step["child_exit"]), ("fail", 1))
        real_publish = review_diff.publish
        for case in ("bad-envelope", "different-pre-arm"):
            with self.subTest(case=case):
                self.next_output(case)

                def publish(out, stage, registered, arms, rows, size, seed, artifacts, gate, step):
                    arm = rows[0]["arms"]
                    if case == "bad-envelope":
                        name = arm["base"]["output"]
                        (stage / name).write_bytes(b"not a findings envelope\n")
                        artifacts[name] = receipt.artifact(stage / name)
                        arm["base"]["output_sha256"] = artifacts[name]["sha256"]
                    else:
                        arm["head"]["input_before_sha256"] = "a" * 64
                    real_publish(out, stage, registered, arms, rows, size, seed, artifacts, gate, step)
                    review_receipt.admit(out, population=self.population)

                with patch.object(review_diff, "publish", side_effect=publish):
                    self.gate_review(plan, 2)
                self.assertEqual(self.result()["result"], "refused")

    def test_persistent_review_executable_change_overrides_child_exit(self):
        """n3-10, known-s4-2: the gate boundary catches persistent review executable drift."""
        require_gate("gate_steps")
        self.make_population()
        action = "p = Path(sys.argv[0]); p.write_bytes(p.read_bytes() + b'# changed' + bytes([10]))"
        binary = self.make_arm("head", after_read=action)
        plan = self.review_plan()
        before = sha256_of(binary)
        self.gate_review(plan, 2)
        self.assertNotEqual(sha256_of(binary), before)
        self.assertEqual(self.result()["result"], "refused")
        self.assertEqual(self.result()["product_steps"], [])

    def test_known_limit_transient_guard_change_during_quiet_version(self):
        """known-limit known-s4-2, known-s4-6: the IC-4 boundary cannot see a restored launch input."""
        require_gate("gate_steps")
        self.make_population()
        path = str(self.quiet_helper)
        for transient in (True, False):
            with self.subTest(transient=transient):
                self.quiet_helper.write_bytes(b"# fixture helper\n")
                self.next_output(f"quiet-drift-{transient}")
                hook = (f"p = Path({path!r}); original = p.read_bytes(); "
                        "p.write_bytes(original + b'# drift' + bytes([10])); "
                        + ("p.write_bytes(original)" if transient else "pass"))
                self.make_guard({"version": (75, QUIET)}, hook=hook)
                self.gate_review(self.review_plan(), 75 if transient else 2)
                self.assertEqual(self.result()["result"], "host_quiet" if transient else "refused")
                self.assertEqual(self.quiet_helper.read_bytes() == b"# fixture helper\n", transient)
