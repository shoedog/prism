"""Prediction custody, the independent decision pin, and decision.json bytes."""

from __future__ import annotations

from copy import deepcopy
import json
import os
import shutil

from .comparator_fixtures import edge
from .gate_fixtures import GateWorkbench, canonical, digest, require_gate
from .helpers import sha256_of


class GateDecisionTests(GateWorkbench):
    def test_missing_or_non_utf8_prediction_even_in_retrospective(self):
        """gate-004: the named prediction must exist and decode in both modes."""
        require_gate("gate_decision")
        plan = self.plan([self.run_step()], base=self.fake)
        for label, content in (("missing", None), ("non-utf8", b"broken \xff")):
            for retrospective in (False, True):
                with self.subTest(label=label, retrospective=retrospective):
                    self.next_output(f"{label}-{retrospective}")
                    if content is None:
                        self.prediction.unlink(missing_ok=True)
                    else:
                        self.prediction.write_bytes(content)
                    self.gate(plan, expected=2, retrospective=retrospective)
                    self.assertEqual(self.result()["result"], "refused")
                    if content is None:
                        self.assertIn("prediction-missing", self.report() + self.diagnostic)
                    self.assert_no_launch()

    def test_reuse_compares_prediction_bytes_not_mtime(self):
        """gate-001, gate-010, terra-gate-002, astra-gate-002: mtime is inert and CRLF changes custody."""
        require_gate("gate_decision")
        plan = self.plan([self.run_step()], base=self.fake)
        pin = self.pin(plan)
        prior = self.prior_run(plan, "base", self.work / "old", gate_pin=pin,
                               prediction=self.prediction)
        plan = self.reuse(plan, "base", prior)
        original = self.prediction.read_bytes()
        stamp = self.prediction.stat()
        os.utime(self.prediction, ns=(stamp.st_atime_ns, stamp.st_mtime_ns + 2_000_000_000))
        self.next_output("same-bytes")
        self.gate(plan, pin=pin)
        self.assertIn("prediction-digest-matched", self.report() + self.diagnostic)
        self.assert_no_product_execution()
        stamp = self.prediction.stat()
        self.prediction.write_bytes(original.replace(b"\n", b"\r\n"))
        os.utime(self.prediction, ns=(stamp.st_atime_ns, stamp.st_mtime_ns))
        self.assertEqual(self.prediction.stat().st_mtime_ns, stamp.st_mtime_ns)
        for retrospective in (False, True):
            self.next_output(f"changed-bytes-{retrospective}")
            self.gate(plan, expected=2, retrospective=retrospective)
            self.assertIn("prediction-digest-mismatch", self.report() + self.diagnostic)
            self.assert_no_launch()

    def assert_no_product_execution(self):
        self.assertEqual(self.fake_log(), [])
        self.assertFalse(self.guard_events.exists())

    def test_missing_old_prediction_digest_refuses_prospective(self):
        """gate-002, gate-005: an intact standalone run with no prediction is legacy evidence."""
        require_gate("gate_decision")
        plan = self.plan([self.run_step()], base=self.fake)
        plan = self.reuse(plan, "base", self.prior_run(plan, "base", self.work / "legacy"))
        self.next_output("prospective")
        self.gate(plan, expected=2)
        self.assertIn("prediction-digest-missing", self.report() + self.diagnostic)
        self.assert_no_launch()
        self.next_output("retrospective")
        self.gate(plan, expected=1, retrospective=True)
        self.assertEqual(self.result()["result"], "retrospective")
        self.assertEqual(self.result()["claim_scope"], "none")
        self.assertEqual(self.result()["product_steps"], [])
        self.assert_no_product_execution()

    def test_legacy_receipt_survives_the_publication_recheck_in_a_retrospective_gate(self):
        """SOL3 (S5 fold 2): a legacy receipt admitted by its step is readmitted the same way at publication."""
        require_gate("gate_decision")
        for variant in ("omitted", "explicit-null"):
            with self.subTest(variant=variant):
                plan = self.plan([self.run_step()], base=self.fake)
                prior = self.prior_run(plan, "base", self.work / f"legacy-{variant}")
                path = prior / "receipt.json"
                record = json.loads(path.read_text(encoding="utf-8"))
                for field in ("prediction", "gate_sha256", "gate_step_id"):
                    if variant == "omitted":
                        record.pop(field, None)
                    else:
                        record[field] = None
                path.write_text(json.dumps(record), encoding="utf-8")
                legacy = self.reuse(plan, "base", prior)
                self.next_output(f"retrospective-{variant}")
                self.gate(legacy, expected=1, retrospective=True)
                result = self.result()
                self.assertEqual((result["result"], result["exit"], result["claim_scope"]),
                                 ("retrospective", 1, "none"))
                self.assertEqual(self.step("base")["status"], "pass")
                # Control: the same receipt is refused before any launch in a prospective gate.
                self.next_output(f"prospective-{variant}")
                self.gate(legacy, expected=2)
                self.assertIn("invalid receipt record" if variant == "omitted" else "prediction-digest-missing",
                              self.report() + self.diagnostic)
                self.assert_no_launch()

    def test_prediction_rechecked_between_steps_and_at_close(self):
        """gate-003, sol2-gate-001: a real final or intermediate child changes prediction bytes."""
        require_gate("gate_decision")
        original = self.prediction.read_bytes()
        mutator = f"Path({str(self.prediction)!r}).write_bytes(b'changed prediction\\n')"
        for final in (False, True):
            with self.subTest(final=final):
                self.prediction.write_bytes(original)
                binary = self.product("base", actions={"edges": mutator})
                steps = [self.run_step()]
                if not final:
                    steps.append(self.run_step("later", binary="base"))
                self.next_output(f"changed-{final}")
                self.gate(self.plan(steps, base=binary), expected=2)
                self.assertIn("prediction-changed", self.report() + self.diagnostic)
                self.assertEqual(self.prediction.read_bytes(), b"changed prediction\n")
                self.assertEqual(self.result()["result"], "refused")
                self.assertEqual([row["command"] for row in self.fake_log()],
                                 ["version", "dfg-stats", "call-stats", "edges"])
                if not final:
                    self.assertEqual(self.step("later")["status"], "not_run")

    def test_decision_bytes_and_locator_independence_with_real_reuse(self):
        """gate-010, astra-gate-001, sol2-gate-002, n4-5: exact canonical decision survives moves."""
        require_gate("gate_decision")
        plan = self.pair()
        plan["lane"] = "décision"
        original = canonical(self.projection(plan))
        pin = digest(original)
        self.gate(plan, pin=pin)
        self.assertEqual((self.out / "decision.json").read_bytes(), original)
        self.assertEqual(self.result()["gate_sha256"], pin)
        self.assertEqual(self.result()["decision_pin"], pin)
        old = self.out / "base"
        moved = self.work / "relocated-receipt"
        shutil.copytree(old, moved, symlinks=True)
        executable = self.work / "relocated-binary"
        shutil.copy2(self.fake, executable)
        relocated_guard = self.guard.with_name("moved guard")
        shutil.copy2(self.guard, relocated_guard)
        self.prediction = self.prediction.rename(self.prediction.with_name("copied-prediction.md"))
        relocated = self.reuse(plan, "base", moved)
        relocated["prediction"] = self.prediction.name
        for step in relocated["steps"][:2]:
            step["memguard"] = str(relocated_guard)
        self.next_output("relocated")
        self.gate(relocated, pin=pin, overrides={"base": executable})
        self.assertEqual((self.out / "decision.json").read_bytes(), original)
        self.assertEqual(self.result()["gate_sha256"], pin)
        self.assertEqual({row["arm"] for row in self.fake_log()}, {"head"})

    def test_manifest_local_and_corpora_root_are_locators(self):
        """n2-14: the effective manifest binds the declared content fields, ignoring local."""
        require_gate("gate_decision")
        plan = self.plan([{"id": "inventory", "do": "corpora-list"}, self.run_step()], base=self.fake)
        original = canonical(self.projection(plan))
        pin = digest(original)
        self.gate(plan, pin=pin)
        self.assertEqual((self.out / "decision.json").read_bytes(), original)
        moved = self.work / "relocated-corpora"
        moved.mkdir()
        self.source.rename(moved / "moved-corpus")
        self.entry["local"] = ["moved-corpus"]
        self.write_manifest()
        self.next_output("moved-corpus")
        self.gate(plan, roots=[moved], pin=pin)
        self.assertEqual((self.out / "decision.json").read_bytes(), original)
        self.entry["history"] = not self.entry["history"]
        self.write_manifest()
        self.next_output("changed-registration")
        self.gate(plan, pin=pin, expected=2)
        self.assert_no_launch()

    def test_fresh_differential_requires_registered_pin(self):
        """gate-022: an edited all-fresh gate and edited prediction cannot reuse an old pin."""
        require_gate("gate_decision")
        base = self.product("base", edges=[edge(), edge(sb=155), edge(sb=156), edge(sb=157)])
        head = self.product("head", edges=[edge()])
        self.classifier.write_text('CLASSES=["counted"]\ndef classify(change, context): return None\n')
        plan = self.pair(base=base, head=head)
        pin = self.pin(plan)
        self.gate(plan, pin=pin, expected=1)
        self.assertEqual(self.step("compare")["metrics"]["unattributed"], 3)
        changed = deepcopy(plan)
        changed["steps"][-1]["expect"]["unattributed"] = {"max": 3}
        for label, test_pin in (("missing", None), ("stale", pin), ("malformed", "Z" * 64)):
            self.next_output(label)
            self.gate(changed, pin=test_pin, expected=2)
            self.assert_no_launch()
        self.prediction.write_bytes(b"Changed after measurement.\n")
        self.next_output("also-edited-prediction")
        self.gate(changed, pin=pin, expected=2)
        self.assert_no_launch()
        self.next_output("retrospective")
        self.gate(changed, retrospective=True, expected=1)
        self.assertEqual((self.result()["result"], self.result()["product_steps"]), ("retrospective", []))
        self.assertEqual(self.result()["prediction_sha256"], sha256_of(self.prediction))

    def test_non_regular_quiet_helper_refuses_before_any_launch(self):
        """known-s1-1 (gate side): a pipe-backed helper is refused at decision custody, never hashed."""
        require_gate("gate_decision")
        plan = self.pair()
        pin = self.pin(plan)
        self.quiet_helper.unlink()
        os.mkfifo(self.quiet_helper)
        self.gate(plan, expected=2, pin=pin)
        self.assert_no_launch()
        self.assertIn("regular file", self.diagnostic)

    def test_custom_guard_with_no_quiet_helper_is_admitted_with_a_null_helper_digest(self):
        """S5 fold 4 item 4: FORMATS section 2 records a null helper digest when the helper is absent."""
        require_gate("gate_decision")
        plan = self.pair()
        bare = self.work / "lone" / "bin"
        bare.mkdir(parents=True)
        guard = bare / "guard"
        shutil.copy2(self.guard, guard)
        for step in plan["steps"][:2]:
            step["memguard"] = str(guard)
        pin = self.pin(plan)
        self.gate(plan, pin=pin)
        files = json.loads((self.out / "decision.json").read_text(encoding="utf-8"))["files"]
        self.assertIsNone(files["base/quiet_helper"])
        self.assertIsNone(files["head/quiet_helper"])
        self.assertEqual(self.result()["decision_pin"], pin)

    def test_quiet_helper_appearing_after_an_absent_binding_fails_the_recheck(self):
        """S5 fold 4 item 4: absence is bound, so a helper created during the gate is a change."""
        require_gate("gate_decision")
        bare = self.work / "lone" / "bin"
        bare.mkdir(parents=True)
        guard = bare / "guard"
        appear = (f"import pathlib\nhelper = pathlib.Path({str(bare.parent / 'hostquiet')!r})\n"
                  "helper.mkdir(exist_ok=True)\n(helper / 'host_quiet.py').write_text('# appeared')\n")
        shutil.copy2(self.guard, guard)
        self.make_guard(hook=appear)
        shutil.copy2(self.guard, guard)
        plan = self.pair()
        for step in plan["steps"][:2]:
            step["memguard"] = str(guard)
        # the projection is computed with the helper absent, as the gate binds it
        pin = digest(canonical(self.projection(plan)))
        self.gate(plan, pin=pin, expected=2)
        self.assertIn("changed", self.report() + self.diagnostic)

    def test_helper_digest_follows_run_py_for_every_absent_class_layout(self):
        """S5 fold 5 (h): ENOENT, ENOTDIR and ELOOP are all an absent helper, as in run.quiet_helper_hash."""
        require_gate("gate_decision")
        from measure import gate_decision, run

        def layout(label):
            guard = self.work / f"h-{label}" / "bin" / "guard"
            guard.parent.mkdir(parents=True)
            shutil.copy2(self.guard, guard)
            return guard, guard.parent.parent / "hostquiet"

        absent, _ = layout("absent")
        notdir, hostquiet = layout("notdir")
        hostquiet.write_text("a file where the directory should be")
        loop, hostquiet = layout("loop")
        hostquiet.symlink_to(hostquiet.name)
        for label, guard in (("absent", absent), ("notdir", notdir), ("loop", loop)):
            with self.subTest(label=label):
                self.assertIsNone(run.quiet_helper_hash(guard))
                self.assertIsNone(gate_decision.helper_digest(guard))
        # Controls: a regular helper has the same digest in both; a pipe still refuses in the gate.
        regular, hostquiet = layout("regular")
        hostquiet.mkdir()
        (hostquiet / "host_quiet.py").write_text("# helper")
        self.assertEqual(gate_decision.helper_digest(regular), run.quiet_helper_hash(regular))
        pipe, hostquiet = layout("pipe")
        hostquiet.mkdir()
        os.mkfifo(hostquiet / "host_quiet.py")
        with self.assertRaises(ValueError):
            gate_decision.helper_digest(pipe)
