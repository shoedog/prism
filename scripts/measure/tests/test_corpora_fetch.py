import json
from contextlib import redirect_stderr, redirect_stdout
from io import StringIO
import os
from pathlib import PurePosixPath
import unittest
from unittest.mock import patch
from urllib.parse import urlsplit

from measure.cli import main
from measure.corpora import DEFAULT_MANIFEST, load_manifest, verify
from measure.corpora_fetch import fetch_checkout, fetch_one, fetchable_keys, public_https, publish
from measure.inputs import PinError, git

from .helpers import Workbench, executable


class FetchTests(Workbench):
    def setUp(self):
        super().setUp()
        self.base = self.work / "copies"
        self.destination = self.base / "pinned"
        self.entry.update(url="https://example.invalid/project", local=["pinned"])
        self.bare = self.work / "source.git"
        self.write_manifest()
        for override in (patch.dict(os.environ, self.env, clear=True),
                         patch("measure.corpora_fetch.fetch_checkout", self.fetch_from_bare)):
            override.start()
            self.addCleanup(override.stop)

    def fetch_from_bare(self, checkout, address, commit):
        self.assertEqual(address, self.entry["url"])
        fetch_checkout(checkout, self.bare.as_uri(), commit, protocol="file")

    def bare_with_new_tip(self):
        self.commit_files({"a.ts": "tip bytes\n"})
        self.git("clone", "--bare", str(self.source), str(self.bare))

    def fetch(self):
        return fetch_one(self.key, self.entry, self.base)

    def test_fetches_only_older_pin_detached_and_verifies(self):
        self.commit_files({".gitmodules": '[submodule "nested"]\n\tpath = nested\n'
                           '\turl = https://example.invalid/nested\n'})
        self.git("update-index", "--add", "--cacheinfo", f"160000,{self.commit},nested")
        self.git("-c", "user.name=Test", "-c", "user.email=test@example.invalid",
                 "-c", "commit.gpgsign=false", "commit", "-qm", "gitlink")
        self.commit = self.entry["commit"] = self.git("rev-parse", "HEAD")
        self.write_manifest()
        self.bare_with_new_tip()
        output = StringIO()
        with redirect_stdout(output):
            code = main(["--manifest", str(self.manifest), "corpora", "fetch", "--all",
                         "--corpora-root", str(self.base)])
        self.assertEqual((code, output.getvalue()), (0, "Z\tok\tfetched git-clean\n"))
        self.assertEqual((self.destination / "a.ts").read_text(), "export {};\n")
        self.assertEqual((self.destination / ".git/HEAD").read_text().strip(), self.commit)
        self.assertEqual((self.destination / ".git/shallow").read_text().strip(), self.commit)
        self.assertFalse((self.destination / "nested/.git").exists())
        self.assertEqual(verify(self.key, self.entry, [self.base]).pin_check, "git-clean")
        self.assertEqual(self.fetch(), "existing git-clean")
        self.assertEqual(list(self.destination.parent.iterdir()), [self.destination])

    def test_fetch_skips_candidates_without_the_query_root(self):
        (self.source / "src").mkdir()
        self.entry.update(local=["pinned", self.source.name], root="src",
                          commit=self.commit_files({"src/a.ts": "pinned\n"}))
        self.base = self.work
        occupied = self.base / "pinned"
        occupied.mkdir()
        self.assertEqual(verify(self.key, self.entry, [self.base]).root, self.source / "src")
        self.assertEqual(self.fetch(), "existing git-clean")
        self.entry["local"].pop()
        with self.assertRaisesRegex(PinError, "occupied"):
            self.fetch()
        self.assertEqual(list(occupied.iterdir()), [])

    def test_fetch_uses_first_path_and_normal_permissions(self):
        self.bare_with_new_tip()
        previous = os.umask(0o027)
        try:
            self.assertEqual(self.fetch(), "fetched git-clean")
        finally:
            os.umask(previous)
        self.assertEqual(self.destination.stat().st_mode & 0o777, 0o750)

    def test_fetch_refuses_a_nested_first_path(self):
        self.bare_with_new_tip()
        self.entry["local"] = ["group/pinned"]
        with self.subTest(selection="explicit"):
            with self.assertRaisesRegex(PinError, "single checkout folder"):
                self.fetch()
            self.assertFalse(self.base.exists())
        with self.subTest(selection="all"):
            self.assertEqual(fetchable_keys({self.key: self.entry}), [])

    def test_fetch_refuses_a_checkout_as_corpora_root(self):
        self.bare_with_new_tip()
        checkout_commit = self.commit_files({".gitignore": "/copies/\n"})
        linked = self.work / "linked"
        self.git("worktree", "add", "--quiet", "--detach", str(linked), checkout_commit)
        alias = self.work / "alias"
        alias.symlink_to(linked)
        existing = dict(self.entry, commit=checkout_commit, local=["preferred", "."])

        for base in (self.source, alias):
            with self.subTest(base=base.name):
                before = sorted(base.iterdir())
                self.assertEqual(fetch_one("Existing", existing, base), "existing git-clean")
                output = StringIO()
                with redirect_stdout(output):
                    code = main(["--manifest", str(self.manifest), "corpora", "fetch",
                                 "--corpora-root", str(base), self.key])
                self.assertIn("Z\trefused\tcorpora root is a Git checkout", output.getvalue())
                self.assertEqual(code, 3)
                self.assertEqual(sorted(base.iterdir()), before)
                self.assertEqual(verify("Existing", existing, [base]).pin_check, "git-clean")

        self.assertEqual(fetch_one(self.key, self.entry, self.source / "copies"), "fetched git-clean")

    def test_fetch_requires_git_2_32_and_checks_once_per_invocation(self):
        self.base = self.work
        self.entry["local"] = [self.source.name]
        self.write_manifest({self.key: self.entry, "Other": self.entry})
        args = ["--manifest", str(self.manifest), "corpora", "fetch", "--all",
                "--corpora-root", str(self.base)]
        for version, expected in ((b"2.31.9", 3), (b"2.32.0 (Apple Git-1)", 0)):
            with self.subTest(version=version):
                calls = []

                def versioned_git(checkout, *args, env=None):
                    calls.append(args)
                    if args == ("--version",):
                        return b"git version " + version + b"\n"
                    return git(checkout, *args, env=env)

                output, errors = StringIO(), StringIO()
                with patch("measure.corpora_fetch.git", side_effect=versioned_git), \
                        redirect_stdout(output), redirect_stderr(errors):
                    self.assertEqual(main(args), expected)
                self.assertEqual(calls.count(("--version",)), 1)
                if expected == 3:
                    self.assertEqual(calls, [("--version",)])
                    self.assertIn("Git 2.32 or later", errors.getvalue())
                else:
                    self.assertEqual(output.getvalue().splitlines(), [
                        "Other\tok\texisting git-clean", "Z\tok\texisting git-clean",
                    ])

    def test_malformed_https_port_is_ineligible(self):
        for port in ("invalid", "65536"):
            with self.subTest(port=port):
                self.entry["url"] = f"https://example.invalid:{port}/project"
                self.assertFalse(public_https(self.entry["url"]))
                self.assertEqual(fetchable_keys({self.key: self.entry}), [])
                with self.assertRaisesRegex(PinError, "requires an HTTPS address"):
                    self.fetch()

    def test_fetch_refuses_staged_gitlink_without_entering_nested_repo(self):
        self.entry["local"] = [self.source.name]
        self.base = self.work
        self.git("clone", "--no-checkout", ".", "nested")
        self.git("update-index", "--add", "--cacheinfo", f"160000,{self.commit},nested")
        trace = self.work / "trace.jsonl"

        def traced_git(checkout, *args, env=None):
            return git(checkout, *args, env=dict(env, GIT_TRACE2_EVENT=str(trace)))

        with patch("measure.corpora.git", side_effect=traced_git):
            with self.assertRaises(PinError):
                self.fetch()
        events = [json.loads(line) for line in trace.read_text().splitlines()]
        self.assertFalse(any(event["event"] == "child_start" and "status" in event.get("argv", [])
                             for event in events))

    def test_all_skips_entries_without_an_eligible_fetch(self):
        self.bare_with_new_tip()
        self.write_manifest({
            self.key: self.entry,
            "T": dict(self.entry, kind="tree"),
            "NoURL": dict(self.entry, url=None),
            "LocalURL": dict(self.entry, url=self.bare.as_uri()),
        })
        output = StringIO()
        with redirect_stdout(output):
            code = main(["--manifest", str(self.manifest), "corpora", "fetch", "--all",
                         "--corpora-root", str(self.base)])
        self.assertEqual((code, output.getvalue()), (0, "Z\tok\tfetched git-clean\n"))

    def test_existing_dirty_or_wrong_commit_is_not_replaced(self):
        self.entry["local"] = ["pinned", self.source.name]
        self.base = self.work
        path = self.source / "a.ts"
        path.write_text("dirty\n")
        with self.assertRaisesRegex(PinError, "differs"):
            self.fetch()
        self.assertEqual(path.read_text(), "dirty\n")
        tip = self.commit_files({})
        with self.assertRaisesRegex(PinError, "commit pin mismatch"):
            self.fetch()
        self.assertEqual(self.git("rev-parse", "HEAD"), tip)
        self.assertFalse((self.base / "pinned").exists())

    def test_missing_pin_and_interruption_leave_no_published_or_staged_copy(self):
        self.bare_with_new_tip()
        self.entry["commit"] = "a" * 40
        with self.assertRaises(PinError):
            self.fetch()
        self.assertEqual(list(self.base.iterdir()), [])
        self.entry["commit"] = self.commit
        with patch.dict(self.entry, tree_sha256="0" * 64):
            with self.assertRaisesRegex(PinError, "tree pin disagrees"):
                self.fetch()
        self.assertEqual(list(self.base.iterdir()), [])
        with patch("measure.corpora_fetch.verify_local", side_effect=KeyboardInterrupt):
            with self.assertRaises(KeyboardInterrupt):
                self.fetch()
        self.assertEqual(list(self.base.iterdir()), [])

    def test_hooks_and_filters_are_disabled(self):
        self.entry["commit"] = self.commit_files({".gitattributes": "*.ts filter=demo text eol=crlf\n"})
        self.bare_with_new_tip()
        marker = self.work / "ran"
        hooks = self.work / "hooks"
        hooks.mkdir()
        hook = f"from pathlib import Path\nPath({str(marker)!r}).touch()\nraise SystemExit(1)\n"
        executable(hooks / "post-checkout", hook)
        executable(hooks / "filter", hook)
        (self.home / ".gitconfig").write_text(
            f"[core]\n hooksPath = {hooks}\n[filter \"demo\"]\n"
            f" smudge = {hooks / 'filter'}\n required = true\n")
        self.assertEqual(self.fetch(), "fetched git-clean")
        self.assertEqual((self.destination / "a.ts").read_bytes(), b"export {};\n")

        # Force status to consider a tracked file whose index stat data is stale.
        self.source = self.destination
        blob = self.git("rev-parse", "HEAD:a.ts")
        self.git("update-index", "--cacheinfo", f"100644,{blob},a.ts")
        self.git("config", "filter.demo.clean", str(hooks / "filter"))
        self.git("config", "filter.demo.required", "true")
        self.assertEqual(self.fetch(), "existing git-clean")
        self.assertFalse(marker.exists())

    def test_publish_preserves_an_empty_concurrent_destination(self):
        self.base.mkdir()
        self.destination.mkdir()
        with self.assertRaises(FileExistsError):
            publish(self.source, self.destination)
        self.assertTrue((self.source / ".git").exists())
        self.assertEqual(list(self.destination.iterdir()), [])

    def test_fetch_verifies_a_concurrently_published_copy(self):
        self.bare_with_new_tip()
        self.git("checkout", "--quiet", "--detach", self.commit)

        def publish_after_winner(checkout, destination):
            self.source.rename(destination)
            publish(checkout, destination)

        with patch("measure.corpora_fetch.publish", side_effect=publish_after_winner):
            self.assertEqual(self.fetch(), "existing git-clean")
            self.assertEqual(list(self.base.iterdir()), [self.destination])
            self.destination.rename(self.source)
            (self.source / "a.ts").write_text("dirty winner\n")
            with self.assertRaisesRegex(PinError, "differs"):
                self.fetch()
            self.assertEqual((self.destination / "a.ts").read_text(), "dirty winner\n")
            self.assertEqual(list(self.base.iterdir()), [self.destination])

    def test_cli_requires_explicit_selection_and_refuses_ineligible_entries(self):
        self.entry["url"] = self.bare.as_uri()
        self.write_manifest({"Z": self.entry, "T": dict(self.entry, kind="tree", url=None)})
        self.assert_exit(self.kit("corpora", "fetch", "--corpora-root", self.base), 2)
        result = self.kit("corpora", "fetch", "--corpora-root", self.base, "Z", "T", "SB.C.P")
        self.assert_exit(result, 3)
        self.assertEqual(result.stdout.splitlines(), [
            "Z\trefused\tfetch requires an HTTPS address without credentials",
            "T\trefused\ttree entries cannot be fetched",
            "SB.C.P\trefused\tsecurity benchmark entries cannot be fetched",
        ])
        self.assertFalse(self.base.exists())


class PublishedManifestsTests(unittest.TestCase):
    def test_no_local_path_names_two_commits_across_both_manifests(self):
        commits = {}
        for manifest in (DEFAULT_MANIFEST, DEFAULT_MANIFEST.with_name("corpora-studies.json")):
            for key, entry in load_manifest(manifest).items():
                with self.subTest(manifest=manifest.name, key=key):
                    for path in map(PurePosixPath, entry["local"]):
                        self.assertEqual(commits.setdefault(path, entry["commit"]), entry["commit"])

    def test_public_pins_are_unique_across_manifests_except_ripgrep_alias(self):
        seen = {}
        for manifest in (DEFAULT_MANIFEST, DEFAULT_MANIFEST.with_name("corpora-studies.json")):
            for key, entry in load_manifest(manifest).items():
                with self.subTest(manifest=manifest.name, key=key):
                    self.assertFalse(key.startswith("SB."))
                    if entry["kind"] != "git":
                        continue
                    url = urlsplit(entry["url"])
                    self.assertEqual(url.scheme, "https")
                    self.assertTrue(url.hostname)
                    self.assertIsNone(url.username)
                    self.assertFalse(url.path.endswith(".git"))
                    identity = (entry["url"].lower(), entry["commit"])
                    if identity in seen:
                        self.assertEqual({seen[identity], key}, {"R", "RS"})
                    seen[identity] = key
