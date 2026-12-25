"""Issue #992: a Git submodule pointer (gitlink) is an opaque entry of the section 2 digest.

Decision record: FORMATS-DECISIONS.md, 2026-12-02. Real git fixtures. Run them with
HOME=/nonexistent GIT_CONFIG_GLOBAL=/dev/null so that no user configuration reaches git."""

from __future__ import annotations

import hashlib
import json
import os
from types import SimpleNamespace

from measure import inputs, receipt

from .helpers import Workbench, fixture_digest
from .test_population import AFTER, STANDARD_SPEC, ReviewFixture

POINTER_A = "a" * 40
POINTER_B = "b" * 40
PATH = "submodule"


class GitlinkCorpus(Workbench):
    def point(self, pointer, path=PATH):
        """Commit a gitlink at `path`. The pointed commit is deliberately absent from the repository."""
        self.git("update-index", "--add", "--cacheinfo", f"160000,{pointer},{path}")
        self.git("-c", "user.name=Test", "-c", "user.email=test@example.invalid",
                 "-c", "commit.gpgsign=false", "commit", "-qm", "gitlink")
        self.entry["commit"] = self.git("rev-parse", "HEAD")
        self.write_manifest()

    def measured(self, name):
        out = self.work / name
        self.assert_exit(self.run_kit(out=out), 0)
        return json.loads((out / "receipt.json").read_bytes())["corpus"], out


class AdmissionTests(GitlinkCorpus):
    def test_index_pin_compares_gitlink_object_mode_and_path(self):
        self.point(POINTER_A)
        self.assert_exit(self.verify(), 0)
        for mode, oid, path in (("160000", POINTER_B, PATH),
                                ("160000", POINTER_A, "moved"),
                                ("100644", self.git("rev-parse", "HEAD:a.ts"), PATH)):
            with self.subTest(mode=mode, oid=oid, path=path):
                self.git("update-index", "--force-remove", PATH)
                self.git("update-index", "--add", "--cacheinfo", f"{mode},{oid},{path}")
                self.assert_exit(self.verify(), 3)
                self.git("update-index", "--force-remove", path)
                self.git("update-index", "--add", "--cacheinfo", f"160000,{POINTER_A},{PATH}")
        self.assert_exit(self.verify(), 0)

    def test_a_gitlink_is_admitted_with_its_pointer_bound_whatever_the_disk_holds(self):
        self.point(POINTER_A)
        expected = fixture_digest(self.source, gitlinks={PATH: POINTER_A})
        for state in ("empty", "populated"):
            with self.subTest(state=state):
                directory = self.source / PATH
                directory.mkdir(exist_ok=True)
                if state == "populated":
                    (directory / "content.ts").write_text("export const unbound = 1;\n")
                    (directory / ".git").write_text("gitdir: ../.git/modules/submodule\n")
                self.assert_exit(self.verify(), 0)
                corpus, out = self.measured("run-" + state)
                self.assertEqual(corpus["input_sha256"], expected)
                self.assertEqual(corpus["gitlinks"], {PATH: POINTER_A})
                # The private snapshot never carries submodule content: an empty directory.
                self.assertEqual(sorted(os.listdir(out / "snapshot" / PATH)), [])

    def test_the_pointer_moves_the_digest_and_the_disk_state_does_not(self):
        self.point(POINTER_A)
        first, _ = self.measured("pointer-a")
        (self.source / PATH).mkdir()
        (self.source / PATH / "content.ts").write_text("not part of the digest\n")
        with_content, _ = self.measured("pointer-a-populated")
        self.point(POINTER_B)
        (self.source / PATH / "content.ts").unlink()
        second, _ = self.measured("pointer-b")
        self.assertEqual(first["input_sha256"], with_content["input_sha256"])
        self.assertNotEqual(first["input_sha256"], second["input_sha256"])
        self.assertEqual(second["input_sha256"], fixture_digest(self.source, gitlinks={PATH: POINTER_B}))
        self.assertEqual(second["gitlinks"], {PATH: POINTER_B})

    def test_cleanliness_outside_the_gitlink_is_still_enforced(self):
        # Submodule state is ignored by the status check, nothing else is.
        self.point(POINTER_A)
        (self.source / PATH).mkdir()
        (self.source / PATH / ".git").write_text("gitdir: elsewhere\n")
        self.assert_exit(self.verify(), 0)
        (self.source / "untracked.ts").write_text("x\n")
        self.assert_exit(self.verify(), 3)
        (self.source / "untracked.ts").unlink()
        (self.source / "a.ts").write_text("changed\n")
        self.assert_exit(self.verify(), 3)

    def test_a_tree_without_a_gitlink_keeps_its_digest_and_records_none(self):
        # Control: the rule only adds a record for a gitlink.
        corpus, _ = self.measured("plain")
        self.assertEqual(corpus["input_sha256"], fixture_digest(self.source))
        self.assertNotIn("gitlinks", corpus)

    def test_gitlink_free_digest_is_unchanged(self):
        # Byte-for-byte the earlier rule: files and links only, nothing is added for directories.
        self.fresh_tree(files={"a.ts": "a", "sub/b.ts": "b"}, links={"alias.ts": "a.ts"})
        digest = hashlib.sha256()
        for name, kind, value in ((b"a.ts", b"F", b"a"), (b"alias.ts", b"L", b"a.ts"), (b"sub/b.ts", b"F", b"b")):
            digest.update(kind + len(name).to_bytes(8, "big") + name + len(value).to_bytes(8, "big") + value)
        self.assertEqual(inputs.bind_tree(self.source).sha256, digest.hexdigest())
        self.assertEqual(inputs.bind_tree(self.source, gitlinks={}).sha256, digest.hexdigest())

    def test_a_registered_extraction_cannot_pin_a_tree_with_a_gitlink(self):
        # An extraction has no pointers: its pin, computed from the Git tree, does not verify.
        self.point(POINTER_A)
        pin = fixture_digest(self.source, gitlinks={PATH: POINTER_A})
        self.fresh_tree(files={"a.ts": "export {};\n"})
        self.entry["tree_sha256"] = pin
        self.write_manifest()
        self.assert_exit(self.verify(), 3)


class BindTreeTests(Workbench):
    def test_the_opaque_path_is_absent_empty_or_populated_with_one_digest(self):
        tree = self.work / "tree"
        tree.mkdir()
        (tree / "a.ts").write_text("a")
        pointers = {PATH: POINTER_A}
        absent = inputs.bind_tree(tree, gitlinks=pointers).sha256
        (tree / PATH).mkdir()
        empty = inputs.bind_tree(tree, gitlinks=pointers)
        (tree / PATH / "deep").mkdir()
        (tree / PATH / "deep" / "x.ts").write_text("x")
        (tree / PATH / ".git").write_text("gitdir: elsewhere\n")
        populated = inputs.bind_tree(tree, gitlinks=pointers)
        self.assertEqual(absent, empty.sha256)
        self.assertEqual((empty.sha256, empty.state_sha256), (populated.sha256, populated.state_sha256))
        self.assertEqual(populated.sha256, fixture_digest(tree, gitlinks=pointers))
        # Control: without the pointer list the same directory is walked and hashed as before.
        self.assertNotEqual(inputs.bind_tree(tree).sha256, populated.sha256)
        self.assertEqual(inputs.bind_tree(tree).sha256, fixture_digest(tree))
        # The pointer is what the digest binds.
        self.assertNotEqual(inputs.bind_tree(tree, gitlinks={PATH: POINTER_B}).sha256, populated.sha256)

    def test_a_file_or_a_link_at_a_gitlink_path_refuses(self):
        tree = self.work / "tree"
        tree.mkdir()
        for kind in ("file", "link"):
            with self.subTest(kind=kind):
                path = tree / PATH
                if path.is_symlink() or path.exists():
                    path.unlink()
                if kind == "file":
                    path.write_text("not a directory")
                else:
                    path.symlink_to("elsewhere")
                with self.assertRaises((OSError, ValueError)):
                    inputs.bind_tree(tree, gitlinks={PATH: POINTER_A})

    def test_copy_snapshot_leaves_an_empty_directory_at_the_pointer(self):
        tree = self.work / "tree"
        (tree / PATH).mkdir(parents=True)
        (tree / PATH / "content").write_text("unbound")
        (tree / "a.ts").write_text("a")
        binding = inputs.bind_tree(tree, gitlinks={PATH: POINTER_A})
        snapshot = self.work / "snapshot"
        snapshot.mkdir()
        inputs.copy_snapshot(tree, snapshot, binding)
        self.assertEqual(sorted(os.listdir(snapshot)), ["a.ts", PATH])
        self.assertEqual(os.listdir(snapshot / PATH), [])
        self.assertEqual(inputs.bind_tree(snapshot, gitlinks=binding.gitlinks).sha256, binding.sha256)
        inputs.remove_tree(snapshot)


class ReceiptTests(GitlinkCorpus):
    def rewrite(self, out, change):
        record = json.loads((out / "receipt.json").read_bytes())
        change(record["corpus"])
        (out / "receipt.json").write_bytes(json.dumps(record).encode("utf-8"))

    def test_the_reader_admits_both_forms_and_refuses_a_malformed_member(self):
        self.point(POINTER_A)
        _, out = self.measured("with-pointer")
        receipt.admit(out)  # a receipt that names its opaque entries
        original = (out / "receipt.json").read_bytes()
        bad = {
            "empty object": {},
            "short id": {PATH: "abc"},
            "upper case id": {PATH: "A" * 40},
            "non-string id": {PATH: 5},
            "escaping path": {"../x": POINTER_A},
            "git component": {".git/x": POINTER_A},
            "absolute path": {"/x": POINTER_A},
            "empty component": {"a//b": POINTER_A},
            "nested": {"a": POINTER_A, "a/b": POINTER_B},
            "not an object": [PATH],
        }
        for name, value in bad.items():
            with self.subTest(name):
                self.rewrite(out, lambda corpus: corpus.__setitem__("gitlinks", value))
                with self.assertRaises(ValueError):
                    receipt.admit(out)
                (out / "receipt.json").write_bytes(original)
        receipt.admit(out)

    def test_an_earlier_receipt_without_the_member_still_admits_and_means_no_opaque_entries(self):
        # Control for the migration rule: nothing earlier recorded a gitlink, nothing is rewritten.
        corpus, out = self.measured("earlier")
        self.assertNotIn("gitlinks", corpus)
        receipt.admit(out)

    def test_a_pointer_list_only_belongs_to_a_git_pin(self):
        self.fresh_tree(files={"a.ts": "a"})
        self.assert_exit(self.run_kit(), 0)
        self.rewrite(self.out, lambda corpus: corpus.__setitem__("gitlinks", {PATH: POINTER_A}))
        with self.assertRaises(ValueError):
            receipt.admit(self.out)

    def test_consumers_rebind_a_recorded_snapshot_with_its_pointers(self):
        from measure import oracle_inputs

        self.point(POINTER_A)
        corpus, out = self.measured("consumer")
        run = SimpleNamespace(receipt=json.loads((out / "receipt.json").read_bytes()))
        run.receipt["corpus"]["root"] = str((out / "snapshot").resolve())
        entry, state = oracle_inputs.source(run)
        self.assertTrue(entry["matches"], state)
        # Control: the same snapshot judged without its pointer list no longer matches the receipt.
        del run.receipt["corpus"]["gitlinks"]
        entry, _ = oracle_inputs.source(run)
        self.assertFalse(entry["matches"])


class ReviewGitlinks(ReviewFixture):
    def build(self, *, parent_pointer, commit_pointer, path="vendor/dep", edit=True):
        """A commit pair from the plain base commit with a gitlink in the parent and/or the commit."""
        self.git("checkout", "-q", "-B", f"chain-{len(self.chains)}", self.base)
        self.chains.append(path)

        def set_pointer(pointer):
            directory = self.source / path
            if pointer is None:
                self.git("update-index", "--force-remove", path)
            else:
                directory.mkdir(parents=True, exist_ok=True)
                self.git("update-index", "--add", "--cacheinfo", f"160000,{pointer},{path}")
            self.git("-c", "user.name=Test", "-c", "user.email=test@example.invalid",
                     "-c", "commit.gpgsign=false", "commit", "-q", "--allow-empty", "-m", "pointer")
            return self.git("rev-parse", "HEAD")

        parent = set_pointer(parent_pointer) if parent_pointer else self.git("rev-parse", "HEAD")
        if commit_pointer != parent_pointer:
            if commit_pointer is not None:
                (self.source / path).mkdir(parents=True, exist_ok=True)
            self.git("update-index", *(["--force-remove", path] if commit_pointer is None
                                       else ["--add", "--cacheinfo", f"160000,{commit_pointer},{path}"]))
        if edit:
            (self.source / "src/a.ts").write_text(AFTER)
            self.git("add", "src/a.ts")
        self.git("-c", "user.name=Test", "-c", "user.email=test@example.invalid",
                 "-c", "commit.gpgsign=false", "commit", "-q", "--allow-empty", "-m", "change")
        commit = self.git("rev-parse", "HEAD")
        return dict(repo=self.source.name, commit=commit, parent=parent,
                    tree=self.git("rev-parse", "HEAD^{tree}"),
                    spec_sha256=hashlib.sha256(json.dumps(STANDARD_SPEC).encode("utf-8")).hexdigest(),
                    n_files=1, n_lines=2)

    def setUp(self):
        super().setUp()
        self.chains = []
        self.base = self.git("rev-parse", "HEAD")
        self.make_population(ordinals=(1,))  # ordinal 1: the plain control

    def population_of(self, *rows):
        diffs = [self.registration["diffs"][0]]
        diffs.extend(dict(row, ordinal=number) for number, row in enumerate(rows, 2))
        self.registration["diffs"] = diffs
        self.write_population()

    def rows(self):
        return {row["ordinal"]: row for row in self.read_rows()}

    def guarded_arms(self):
        # Both fake products refuse to run (exit 9) unless the opaque path is an empty directory.
        check = ("import os\n"
                 "for entry in (root / 'vendor/dep', root / 'vendor/dep.py'):\n"
                 "    if os.path.lexists(entry) and (os.path.islink(entry) or not entry.is_dir() or os.listdir(entry)):\n"
                 "        code = 9\n")
        for role in ("base", "head"):
            self.make_arm(role, after_read=check)

    def test_a_pinned_tree_with_a_gitlink_is_admitted_and_measured(self):
        self.guarded_arms()
        row = self.build(parent_pointer=POINTER_A, commit_pointer=POINTER_A)
        self.population_of(row)
        self.review(expected=0)
        rows = self.rows()
        self.assertEqual((rows[1]["status"], rows[2]["status"]), ("ok", "ok"), rows[2]["reason"])
        expected = fixture_digest(self.source, gitlinks={"vendor/dep": POINTER_A})
        for arm in rows[2]["arms"].values():
            self.assertEqual(arm["input_before_sha256"], expected)
            self.assertEqual(arm["input_after_sha256"], expected)
        self.assertEqual(len(self.attempts()), 4)
        # Control: the plain ordinal keeps the digest of its files alone.
        self.assertEqual(rows[1]["arms"]["base"]["input_before_sha256"], self.pinned_digest)

    def test_two_ordinals_that_differ_only_in_a_pointer_get_different_digests(self):
        self.guarded_arms()
        first = self.build(parent_pointer=POINTER_A, commit_pointer=POINTER_A)
        second = self.build(parent_pointer=POINTER_B, commit_pointer=POINTER_B)
        self.population_of(first, second)
        self.review(expected=0)
        rows = self.rows()
        digests = [rows[n]["arms"]["base"]["input_before_sha256"] for n in (2, 3)]
        self.assertNotEqual(*digests)
        self.assertEqual(digests, [fixture_digest(self.source, gitlinks={"vendor/dep": p})
                                   for p in (POINTER_A, POINTER_B)])

    def refused(self, row):
        self.guarded_arms()
        self.population_of(row)
        self.review(expected=1)
        rows = self.rows()
        self.assertEqual((rows[1]["status"], rows[2]["status"]), ("ok", "refused"), rows[2]["reason"])
        self.assertIn("diff changes a gitlink", rows[2]["reason"])
        self.assert_null_metrics(rows[2])
        self.assertEqual(len(self.attempts()), 2)  # both arms of the control only

    def test_a_diff_that_bumps_a_gitlink_pointer_refuses_before_any_arm(self):
        self.refused(self.build(parent_pointer=POINTER_A, commit_pointer=POINTER_B))

    def test_a_diff_that_adds_a_gitlink_refuses_before_any_arm(self):
        self.refused(self.build(parent_pointer=None, commit_pointer=POINTER_A))

    def test_a_diff_that_removes_a_gitlink_refuses_before_any_arm(self):
        self.refused(self.build(parent_pointer=POINTER_A, commit_pointer=None))

    def test_a_gitlink_bump_refuses_whatever_the_path_extension(self):
        # `vendor/dep.py` has a source extension: its pointer hunk would enter the spec.
        self.refused(self.build(parent_pointer=POINTER_A, commit_pointer=POINTER_B, path="vendor/dep.py"))

