"""Scope and product-step credit with positive and negative controls."""

from __future__ import annotations

from copy import deepcopy
import shutil
import subprocess

from .comparator_fixtures import edge
from .gate_fixtures import GateWorkbench, require_gate
from .helpers import write_tree


class GateCreditTests(GateWorkbench):
    def assert_credit(self, scope, product_steps):
        self.assertEqual((self.result()["claim_scope"], self.result()["product_steps"]),
                         (scope, product_steps))

    def test_same_id_and_aliases_are_identity_controls_only(self):
        """gate-016: self-reference and aliases of an intact receipt cannot be a differential."""
        require_gate("gate_credit")
        single = self.plan([self.run_step(), self.edge_step(head="base")], base=self.fake)
        self.gate(single, pin=self.pin(single), expected=2)
        self.assert_credit("none", [])
        self.next_output("declared")
        single["steps"][-1]["identity_control"] = True
        self.gate(single, pin=self.pin(single))
        self.assert_credit("control", [])

        alias = self.work / "same-run-link"
        target = self.prior_run(single, "base", self.work / "prior", gate_pin=self.pin(single),
                                prediction=self.prediction)
        alias.symlink_to(target, target_is_directory=True)
        pair = self.pair(head=self.fake, head_options={"binary": "base"})
        pair = self.reuse(self.reuse(pair, "base", target), "head", alias)
        pair["steps"][-1]["allow_empty"] = True
        self.next_output("same-prior")
        self.gate(pair, pin=self.pin(pair), expected=2)
        self.assert_credit("none", [])
        self.assert_no_launch()

    def test_fresh_same_digest_and_trace_only_are_identity_controls(self):
        """gate-026, f3: distinct paths, step IDs and trace settings cannot grant product scope."""
        require_gate("gate_credit")
        copy = self.work / "copy-of-base"
        shutil.copy2(self.fake, copy)
        for mode in ("edges", "stats"):
            for trace in (False, True):
                step = (self.edge_step() if mode == "edges" else
                        {"id": "compare", "do": "diff-stats", "base": "base", "head": "head",
                         "expect": {"deltas": 0}})
                plan = self.pair(head=copy, step=step,
                                 head_options={"trace_env": ["PRISM_FIXTURE_TRACE=1"]} if trace else None)
                step["allow_empty"] = True
                for declared in (False, True):
                    with self.subTest(mode=mode, trace=trace, declared=declared):
                        self.next_output(f"{mode}-{trace}-{declared}")
                        if declared:
                            step["identity_control"] = True
                        self.gate(plan, pin=self.pin(plan), expected=0 if declared else 2)
                        self.assert_credit("control" if declared else "none", [])
                        if declared:
                            self.assertEqual(self.step("compare")["claim_scope"], "control")
        plan = self.pair(head=copy)
        replacement = self.product("head")
        self.next_output("genuinely-distinct")
        overrides = {"head": replacement}
        self.gate(plan, pin=self.pin(plan, overrides=overrides), overrides=overrides)
        self.assert_credit("product", ["compare"])
        self.assertEqual(self.step("compare")["metrics"]["changed_keys"], 0)

    def test_trace_switch_that_changes_edges_never_earns_credit(self):
        """f3: a trace-only switch does not distinguish arms even if it changes the edge stream."""
        require_gate("gate_credit")
        replacement = edge(sb=200)
        from .gate_fixtures import jsonl

        action = "if os.getenv('PRISM_FIXTURE_TRACE'): sys.stdout.buffer.write(" + repr(jsonl([replacement])) + ")"
        binary = self.product("base", actions={"edges": action})
        plan = self.pair(base=binary, head=binary, head_options={"trace_env": ["PRISM_FIXTURE_TRACE=1"]})
        self.gate(plan, pin=self.pin(plan), expected=2)
        self.assert_credit("none", [])
        self.next_output("declared")
        plan["steps"][-1]["identity_control"] = True
        self.gate(plan, pin=self.pin(plan))
        self.assertEqual(self.step("compare")["metrics"]["changed_keys"], 1)
        self.assert_credit("control", [])

    def test_empty_edge_waiver_never_enters_product_steps(self):
        """gate-014, gate-025: empty arms fail or consume a waiver; populated equal arms can earn credit."""
        require_gate("gate_credit")
        plan = self.pair(base=self.product("base", edges=[]), head=self.product("head", edges=[]))
        self.gate(plan, pin=self.pin(plan), expected=1)
        self.assert_credit("none", [])
        self.assertEqual(self.step("compare")["metrics"]["base_edges"], 0)
        plan["steps"][-1]["allow_empty"] = True
        self.next_output("control")
        self.gate(plan, pin=self.pin(plan))
        self.assert_credit("control", [])
        self.assertEqual(self.step("compare")["claim_scope"], "control")
        self.assertIn("compare", self.report())
        mixed = deepcopy(plan)
        mixed["binaries"].update({name: {"path": str(self.product(name)),
                                         "expect_version": mixed["binaries"]["base"]["expect_version"]}
                                  for name in ("goodbase", "goodhead")})
        mixed["steps"].extend([self.run_step("goodbase"), self.run_step("goodhead"),
                               self.edge_step(id="populated", base="goodbase", head="goodhead",
                                              allow_empty=True)])
        self.next_output("mixed")
        self.gate(mixed, pin=self.pin(mixed))
        self.assert_credit("product", ["populated"])
        self.assertEqual(self.step("populated")["metrics"]["changed_keys"], 0)
        self.assertEqual(self.step("populated")["metrics"]["head_edges"], 1)

        self.next_output("failed-child")
        self.classifier.write_text('CLASSES = []\n')
        self.gate(plan, pin=self.pin(plan), expected=2)
        self.assert_credit("none", [])

    def test_descriptive_steps_have_execution_scope(self):
        """n2-12, n4-7: a changed counter with no allow-list is descriptive and has zero forbidden."""
        require_gate("gate_credit")
        counter = {"id": "compare", "do": "diff-stats", "base": "base", "head": "head"}
        plan = self.pair(head=self.product("head", dfg={"count": 2}), step=counter)
        self.gate(plan, pin=self.pin(plan))
        self.assertEqual((self.step("compare")["metrics"]["deltas"],
                          self.step("compare")["metrics"]["forbidden"]), (1, 0))
        self.assert_credit("execution", [])
        self.next_output("edge-no-claim")
        edges = self.edge_step()
        edges.pop("expect")
        plan = self.pair(step=edges)
        self.gate(plan, pin=self.pin(plan))
        self.assert_credit("execution", [])

    def test_metadata_only_is_not_counter_parity_evidence(self):
        """n1-15: schema metadata alone earns no parity credit on either table."""
        require_gate("gate_credit")
        stats = dict(id="compare", do="diff-stats", base="base", head="head",
                     expect={"deltas": 0})
        schema = {"schema_version": 1}
        for name, left, right, expected in (
            ("metadata", schema, schema, 1),
            ("one-sided", {"schema_version": 1, "count": 7}, schema, 1),
            ("counter", {"schema_version": 1, "count": 7}, {"schema_version": 1, "count": 7}, 0),
        ):
            with self.subTest(name=name):
                self.next_output(name)
                # Admit one delta per table in the one-sided case so the
                # coverage minimum, rather than the threshold, distinguishes it.
                stats["expect"]["deltas"] = 2 if name == "one-sided" else 0
                base = self.product("base", dfg=left, call=left)
                head = self.product("head", dfg=right, call=right)
                plan = self.pair(base=base, head=head, step=stats)
                self.gate(plan, pin=self.pin(plan), expected=expected)
                self.assert_credit("none" if expected else "product", [] if expected else ["compare"])

    def test_oracle_explicit_wrong_total_is_a_negative_control(self):
        """gate-015, n1-16: a matching positive WRONG expectation earns only control."""
        require_gate("gate_credit")
        from .gate_oracle_fixtures import oracle_fixture

        with oracle_fixture(self) as oracle:
            plan = oracle.edges([("binding", "other", "WRONG")], expect={"denominators.wrong": 1})
            self.gate(plan, pin=self.pin(plan))
            self.assertEqual(self.step("grade")["metrics"]["denominators"]["wrong"], 1)
            self.assert_credit("control", [])

    def test_oracle_quality_requires_nonvacuous_bound_and_correct_in_scope(self):
        """n3-11, n2-12: a vacuous bound and absent claims cannot earn product credit."""
        require_gate("gate_credit")
        from .gate_oracle_fixtures import oracle_fixture

        with oracle_fixture(self) as oracle:
            for label, verdict, bound, earns in (("wrong-vacuous", "WRONG", [1, 1], False),
                                                   ("correct-vacuous", "CORRECT", [1, 1], False),
                                                   ("correct-bounded", "CORRECT", [0, 1], True),
                                                   ("no-claim", "CORRECT", None, False)):
                with self.subTest(label=label):
                    self.next_output(label)
                    options = {} if bound is None else {
                        "quality": [{"scope": {}, "max_wrong": bound, "min_decided": 1}]}
                    plan = oracle.edges([("binding", "other", verdict)], **options)
                    self.gate(plan, pin=self.pin(plan))
                    self.assertEqual(self.result()["product_steps"], ["grade"] if earns else [])
                    if earns or bound is None:
                        self.assertEqual(self.step("grade")["claim_scope"],
                                         "product" if earns else "execution")
                    else:
                        self.assertIn(self.step("grade")["claim_scope"], ("execution", "control"))

    def test_forbidden_claim_without_allow_list_earns_no_product(self):
        """n4-7 (S5 fold 1): `forbidden` is only defined against an allow-list; without one it is no claim."""
        require_gate("gate_credit")
        base = self.product("base", dfg={"count": 1}, call={"count": 1})
        head = self.product("head", dfg={"count": 2}, call={"count": 2})
        for path in ("forbidden", "tables.dfg.forbidden", "tables.call.forbidden"):
            with self.subTest(path=path):
                self.next_output(path.replace(".", "-"))
                stats = dict(id="compare", do="diff-stats", base="base", head="head", expect={path: 0})
                plan = self.pair(base=base, head=head, step=stats)
                self.gate(plan, pin=self.pin(plan))
                self.assertEqual(self.step("compare")["metrics"]["deltas"], 2)
                self.assert_credit("execution", [])
        # Control: the same claim against a declared allow-list is a performed check.
        allow = self.work / "allow.txt"
        allow.write_text("count\n")
        self.next_output("allow-control")
        stats = dict(id="compare", do="diff-stats", base="base", head="head", allow=allow.name,
                     expect={"forbidden": 0})
        plan = self.pair(base=base, head=head, step=stats)
        self.gate(plan, pin=self.pin(plan))
        self.assert_credit("product", ["compare"])
        # Control: a claim about the observed deltas is a claim without an allow-list.
        self.next_output("deltas-control")
        stats = dict(id="compare", do="diff-stats", base="base", head="head",
                     expect={"forbidden": 0, "deltas": 2})
        plan = self.pair(base=base, head=head, step=stats)
        self.gate(plan, pin=self.pin(plan))
        self.assert_credit("product", ["compare"])

    def test_coverage_restating_expectations_are_not_a_claim(self):
        """O6 (S5 fold 1): expecting only the coverage minimum itself earns execution."""
        require_gate("gate_credit")
        for label, expect, scope in (
            ("edges-coverage-only", {"base_edges": {"min": 1}, "head_edges": {"min": 1}}, "execution"),
            ("edges-claim", {"base_edges": {"min": 1}, "unattributed": 0}, "product"),
        ):
            with self.subTest(label=label):
                self.next_output(label)
                plan = self.pair(step=self.edge_step(expect=expect))
                self.gate(plan, pin=self.pin(plan))
                self.assert_credit(scope, ["compare"] if scope == "product" else [])
        for label, expect, scope in (
            ("stats-coverage-only", {"base_leaves": {"min": 1}, "tables.dfg.head_leaves": {"min": 1}}, "execution"),
            ("stats-claim", {"base_leaves": {"min": 1}, "deltas": 0}, "product"),
        ):
            with self.subTest(label=label):
                self.next_output(label)
                stats = dict(id="compare", do="diff-stats", base="base", head="head", expect=expect)
                plan = self.pair(step=stats)
                self.gate(plan, pin=self.pin(plan))
                self.assert_credit(scope, ["compare"] if scope == "product" else [])

    def test_known_limit_incompatible_pinned_receipts_are_refused_at_the_comparator_step(self):
        """known-s5-5 (S5 fold 2): unequal authenticated input digests with no tree pins are caught at the step."""
        require_gate("gate_credit")
        other = self.work / "corpus2"
        other.mkdir()
        write_tree(other, {"b.ts": "export const b = 1;\n"})
        subprocess.run(["git", "-C", str(other), "init", "-q"], check=True, env=self.env)
        subprocess.run(["git", "-C", str(other), "add", "-A"], check=True, env=self.env)
        subprocess.run(["git", "-C", str(other), "-c", "user.name=Test", "-c", "user.email=t@example.invalid",
                        "-c", "commit.gpgsign=false", "commit", "-qm", "fixture"], check=True, env=self.env)
        commit = subprocess.check_output(["git", "-C", str(other), "rev-parse", "HEAD"], env=self.env).decode().strip()
        self.write_manifest({self.key: self.entry, "Y": dict(self.entry, commit=commit, local=[other.name])})
        stats = dict(id="compare", do="diff-stats", base="base", head="head", expect={"deltas": 0})
        plan = self.pair(step=stats)
        plan["steps"][1]["corpus"] = "Y"
        self.gate(plan, pin=self.pin(plan), expected=2)
        self.assertEqual([self.step(ident)["status"] for ident in ("base", "head", "compare")],
                         ["pass", "pass", "refused"])
        self.assertIn("different corpus input digests", str(self.step("compare")["failures"]))
        self.assertEqual(self.result()["product_steps"], [])
        # Control: the same corpus on both arms passes the same comparator.
        self.next_output("same-corpus")
        plan = self.pair(step=stats)
        self.gate(plan, pin=self.pin(plan))
        self.assertEqual(self.result()["product_steps"], ["compare"])

    def test_failed_or_refused_gate_leaves_no_step_scope(self):
        """O7 (S5 fold 1): no step of an unsuccessful gate keeps a product or execution scope."""
        require_gate("gate_credit")
        plan = self.pair(step=self.edge_step(expect={"unattributed": 1}))
        plan["steps"].append(self.run_step("later", binary="base"))
        self.gate(plan, pin=self.pin(plan), expected=1)
        self.assertEqual(self.step("compare")["status"], "fail")
        self.assertEqual({row["claim_scope"] for row in self.result()["steps"]}, {"none"})
        self.assert_credit("none", [])

    def test_vacuous_quality_cannot_launder_wrong_verdicts_into_product(self):
        """O1 (S5 fold 1): WRONG outside every non-vacuous quality bound blocks product credit."""
        require_gate("gate_credit")
        from .gate_oracle_fixtures import oracle_fixture

        grades = [("binding", "other", "CORRECT")] + [("binding", "other", "WRONG")] * 3
        vacuous = [{"scope": {}, "max_wrong": [1, 1], "min_decided": 1}]
        with oracle_fixture(self) as oracle:
            for label, expect in (("tuple", {"tuples.binding.other.CORRECT": 1}),
                                  ("global", {"denominators.correct": 1})):
                with self.subTest(label=label):
                    self.next_output(label)
                    plan = oracle.edges(grades, quality=vacuous, expect=expect)
                    self.gate(plan, pin=self.pin(plan))
                    self.assertEqual(self.step("grade")["metrics"]["denominators"]["wrong"], 3)
                    self.assertEqual(self.result()["product_steps"], [])
                    self.assertIn(self.step("grade")["claim_scope"], ("execution", "control"))
            # Control: the same verdicts inside a non-vacuous bound that they satisfy still earn product.
            self.next_output("bounded-control")
            bounded = [{"scope": {"relation": "binding", "property": "other"},
                        "max_wrong": [3, 4], "min_decided": 1}]
            plan = oracle.edges(grades, quality=bounded, expect={"tuples.binding.other.CORRECT": 1})
            self.gate(plan, pin=self.pin(plan))
            self.assertEqual(self.result()["product_steps"], ["grade"])

    def test_vacuous_bound_earns_no_product_on_every_oracle_credit_path(self):
        """S5 fold 3 F3: a sole `{"min": 0}` is no claim on any path; a real bound on each path is one."""
        require_gate("gate_credit")
        from measure import gate_credit

        paths = gate_credit.ORACLE_CREDIT_PATHS
        # Pinned so that adding a path to the table is a reviewed change to this test.
        self.assertEqual(len(paths), 16)
        names = {gate_credit.RELATION: "binding", gate_credit.PROPERTY: "other",
                 gate_credit.CONFIDENCE: "exact", gate_credit.KIND: "call"}
        for template in paths:
            path = tuple(names.get(part, part) for part in template)
            kind = None if "missing_kind" in path else path[path.index("kinds") + 1] if "kinds" in path else None
            row = dict(relation="binding", property="other", confidence="exact", kind=kind, graded=1,
                       CORRECT=1, WRONG=0, UNDECIDED=0, INADMISSIBLE=0)
            metrics = {"denominators": {"correct": 1, "wrong": 0, "scopes": [row]}}
            with self.subTest(path=".".join(path)):
                text = ".".join(path)
                for bound, earns in (({"min": 0}, False), ({"min": -2}, False), ({"min": 1}, True),
                                     ({"min": 0, "max": 5}, True), ({"max": 0}, True)):
                    step = {"do": "oracle ts-edges", "expect": {text: bound}}
                    credit = gate_credit.oracle_credit(step, metrics)
                    self.assertEqual(credit == "product", earns, (bound, credit))
                    if not earns:
                        self.assertEqual(credit, "execution")

    def test_oracle_vacuous_bound_through_the_gate_earns_no_product(self):
        """S5 fold 3 F3: the same rule holds end to end, for a scoped path and a global path."""
        require_gate("gate_credit")
        from .gate_oracle_fixtures import oracle_fixture

        with oracle_fixture(self) as oracle:
            for label, path, bound, earns in (
                    ("tuple-vacuous", "tuples.binding.other.WRONG", {"min": 0}, False),
                    ("tuple-real", "tuples.binding.other.CORRECT", {"min": 1}, True),
                    ("global-vacuous", "denominators.wrong", {"min": 0}, False),
                    ("global-real", "denominators.correct", {"min": 1}, True)):
                with self.subTest(label=label):
                    self.next_output(label)
                    plan = oracle.edges([("binding", "other", "CORRECT")], expect={path: bound})
                    self.gate(plan, pin=self.pin(plan))
                    self.assertEqual(self.result()["product_steps"], ["grade"] if earns else [])
