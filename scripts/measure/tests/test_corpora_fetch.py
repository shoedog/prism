from contextlib import redirect_stdout
from io import StringIO
import os
import unittest
from unittest.mock import patch
from urllib.parse import urlsplit

from measure.cli import main
from measure.corpora import DEFAULT_MANIFEST, load_manifest, verify
from measure.corpora_fetch import fetch_checkout, fetch_one, publish
from measure.inputs import PinError

from .helpers import Workbench, executable


class FetchTests(Workbench):
    def setUp(self):
        super().setUp()
        self.base = self.work / "copies"
        self.destination = self.base / "pinned"
        self.entry.update(url="https://example.invalid/project", local=["bench-repos/pinned"])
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
        self.assertEqual(list(self.base.iterdir()), [self.destination])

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
