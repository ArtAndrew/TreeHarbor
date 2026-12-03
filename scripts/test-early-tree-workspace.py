#!/usr/bin/env python3
"""Exercise raw Git checkout, exact workspace identities and crash-safe retries without mount privileges."""
import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest import mock


ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location("early_tree_workspace", ROOT / "examples/early-tree/workspace.py")
workspace = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(workspace)
EDIT = "src/nested/tool"


class WorkspaceTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name).resolve()
        self.source = self.root / "repo"
        self.source.mkdir()
        self.git("init", "-q")
        (self.source / "src/nested").mkdir(parents=True)
        self.original = b"one\n"
        (self.source / EDIT).write_bytes(self.original)
        (self.source / EDIT).chmod(0o700)
        # Git sorts directories as names with a trailing slash.
        (self.source / "src.txt").write_bytes(b"neighbor")
        (self.source / ".gitattributes").write_text("src/nested/tool text eol=crlf\n")
        self.git("add", ".")
        self.git("commit", "-qm", "pinned source")
        self.pin = self.git("rev-parse", "HEAD").decode().strip()
        self.args = argparse.Namespace(state=self.root / "state", source=self.source, git_commit=self.pin,
                                       tenant="tenant", repository="5b963192-5cf3-4532-9ced-d951bd6a4454",
                                       epoch=1, path=EDIT)

    def git(self, *argv):
        env = {"PATH": os.defpath, "GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": os.devnull,
               "LC_ALL": "C", "HOME": str(self.root)}
        return subprocess.check_output(["git", "-C", self.source, "-c", "user.name=Fixture",
                                        "-c", "user.email=fixture@example.invalid", *argv], env=env,
                                       stderr=subprocess.PIPE)

    def test_path_proof_reads_the_exact_pinned_ancestor_trees(self):
        spec = importlib.util.spec_from_file_location("handoff", ROOT / "examples/early-checkout/controller.py")
        handoff = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(handoff)
        algo, root = workspace.commit_tree(self.source, self.pin)
        intent = {"git_revision": f"git:{algo}:{self.pin}", "git_tree": root, "path": EDIT}
        (self.source / EDIT).write_text("new revision\n")
        self.git("commit", "-qam", "advance branch")
        proof = handoff.git_path_proof(self.source, intent)
        self.assertEqual(bytes.fromhex(proof["commit_hex"]), self.git("cat-file", "commit", self.pin))
        expected = [self.git("cat-file", "tree", name) for name in
                    (root, self.pin + ":src", self.pin + ":src/nested")]
        self.assertEqual([bytes.fromhex(t) for t in proof["trees_hex"]], expected)
        with self.assertRaisesRegex(ValueError, "wrong pinned tree"):
            handoff.git_path_proof(self.source, dict(intent, git_tree="0"*len(root)))

    def test_pinned_bytes_and_tree_through_history_change(self):
        (self.source / EDIT).write_text("new tip\n")
        self.git("commit", "-qam", "advance tip")
        algo, tree = workspace.commit_tree(self.source, self.pin)
        entries = workspace.manifest(self.source, tree, EDIT)
        lower = self.root / "lower"
        lower.mkdir()
        self.assertEqual(workspace.materialize(self.source, lower, entries, tree, algo, EDIT), self.original)
        self.assertEqual((lower / EDIT).read_bytes(), self.original)
        self.assertTrue((lower / EDIT).stat().st_mode & 0o100)
        self.assertFalse((lower / ".git").exists())
        intent = {"git_revision": f"git:{algo}:{self.pin}", "git_tree": tree}
        with mock.patch.object(workspace, "check_lower_mount"):
            workspace.verify_lower(self.root, intent)
            for change, restore in (
                (lambda: (lower / EDIT).chmod(0o600), lambda: (lower / EDIT).chmod(0o700)),
                (lambda: (lower / EDIT).write_bytes(b"bad"), lambda: (lower / EDIT).write_bytes(self.original)),
                (lambda: (lower / "extra").mkdir(), lambda: (lower / "extra").rmdir()),
            ):
                change()
                with self.assertRaisesRegex(ValueError, "pinned Git tree"):
                    workspace.verify_lower(self.root, intent)
                restore()

    def test_visible_tree_may_only_differ_at_the_declared_path(self):
        algo, tree = workspace.commit_tree(self.source, self.pin)
        intent = {"git_revision": f"git:{algo}:{self.pin}", "git_tree": tree, "path": EDIT,
                  "mode": "100755", "preimage_sha256": hashlib.sha256(self.original).hexdigest()}
        view = self.root / "workspaces/a"
        view.mkdir(parents=True)
        entries = workspace.manifest(self.source, tree, EDIT)
        workspace.materialize(self.source, view, entries, tree, algo, EDIT)
        (self.root / "tree-original").write_bytes(self.original)
        (view / EDIT).write_bytes(b"captured edit")
        (view / EDIT).chmod(0o600)
        with mock.patch.object(workspace, "verify_mount"):
            workspace.verify_view(self.root, intent, "a")
            (view / "src.txt").write_bytes(b"unexpected content")
            with self.assertRaisesRegex(ValueError, "pinned Git tree"):
                workspace.verify_view(self.root, intent, "a")

    def test_retries_keep_identities_and_saved_edits(self):
        # Linux mounts are exercised separately. The durable state, race and crash
        # paths here are the same on macOS and on an unprivileged Linux machine.
        with mock.patch.object(workspace, "mount_views") as mount:
            first = workspace.prepare(self.args)
            state = self.args.state
            intent = json.loads((state / "intent.json").read_bytes())
            mount.assert_called_with(state, verify_saved=None)
            self.assertEqual(intent["preimage_sha256"], hashlib.sha256(self.original).hexdigest())
            pending = state / "upper/a/local-edit"
            pending.write_bytes(b"not captured yet")
            self.assertEqual(workspace.prepare(self.args), first)
            mount.assert_called_with(state, verify_saved=intent)
            self.assertEqual(json.loads((state / "intent.json").read_bytes()), intent)
            self.assertEqual(pending.read_bytes(), b"not captured yet")
            self.args.epoch += 1
            with self.assertRaisesRegex(ValueError, "another request"):
                workspace.prepare(self.args)
            self.args.epoch -= 1
            (state / "captured").mkdir()
            with self.assertRaisesRegex(ValueError, "already captured"):
                workspace.prepare(self.args)

    def test_unsupported_tree_never_publishes_a_pair(self):
        (self.source / "symlink").symlink_to(EDIT)
        self.git("add", "symlink")
        self.git("commit", "-qm", "unsupported link")
        self.args.git_commit = self.git("rev-parse", "HEAD").decode().strip()
        with self.assertRaisesRegex(ValueError, "regular files only"):
            workspace.prepare(self.args)
        self.assertFalse(self.args.state.exists())
        self.assertFalse(list(self.root.glob(".th-early-tree-*")))


if __name__ == "__main__":
    unittest.main()
