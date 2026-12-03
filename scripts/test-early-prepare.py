#!/usr/bin/env python3
"""Exercise early workspace publication with independent controller processes."""

import hashlib
import importlib.util
import json
import os
from pathlib import Path
import select
import stat
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest import mock
import uuid


CONTROLLER = Path(__file__).resolve().parents[1] / "examples/early-checkout/controller.py"
ENV = {"PATH": os.defpath, "LANG": "C", "GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": os.devnull}
PAUSE = """
import importlib.util, sys
from pathlib import Path
script, phase = sys.argv[1:3]
sys.argv = [script, *sys.argv[3:]]
spec = importlib.util.spec_from_file_location("controller", script)
controller = importlib.util.module_from_spec(spec)
spec.loader.exec_module(controller)
def pause():
    print("paused", flush=True)
    sys.stdin.buffer.read(1)
original_save = controller.save_json
def save(path, value):
    if phase == "before_intent" and path.name == "intent.json":
        pause()
    original_save(path, value)
controller.save_json = save
original_rename = Path.rename
def rename(path, destination):
    result = original_rename(path, destination)
    if phase == "after_publish" and destination == Path(sys.argv[-1]):
        pause()
    return result
Path.rename = rename
original_flock = controller.fcntl.flock
def flock(fd, flags):
    if phase == "before_publish_lock":
        pause()
    return original_flock(fd, flags)
controller.fcntl.flock = flock
controller.main()
"""


class EarlyPrepare(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.state = self.root / "state"
        self.repo = self.root / "source"
        self.repo.mkdir()
        self.git("init", "-q", "--template=")
        source = self.repo / "script"
        source.write_bytes(b"original\n")
        source.chmod(0o700)
        (self.repo / "config").write_bytes(b"threshold=10\n")
        self.git("add", "config")
        self.git("add", "--chmod=+x", "script")
        self.git("commit", "-qm", "Initial file")
        self.args = ["prepare", "--source", str(self.repo), "--git-commit", self.git("rev-parse", "HEAD"),
                     "--path", "script", "--tenant", "pilot", "--repository", "99d21fae-0dca-4555-975b-7ba53aa5e2d0",
                     "--epoch", "1", "--state", str(self.state)]

    def git(self, *args):
        return subprocess.check_output(["git", "-c", "user.name=Test", "-c", "user.email=test@example.invalid",
                                        "-C", self.repo, *args], text=True, env=ENV).strip()

    def cli(self, args, check=True):
        return subprocess.run([sys.executable, "-IB", CONTROLLER, *args], capture_output=True, text=True,
                              env=ENV, timeout=15, check=check)

    def paused(self, phase):
        argv = [sys.executable, "-IBc", PAUSE, CONTROLLER, phase, *self.args]
        proc = subprocess.Popen(argv, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=ENV)
        def cleanup():
            proc.kill()
            proc.wait(timeout=5)
            for stream in (proc.stdin, proc.stdout, proc.stderr):
                stream.close()
        self.addCleanup(cleanup)
        self.assertTrue(select.select([proc.stdout], [], [], 15)[0], "test did not reach checkpoint")
        self.assertEqual(proc.stdout.readline(), b"paused\n")
        return proc

    def interrupt(self, phase):
        proc = self.paused(phase)
        proc.kill()
        proc.wait(timeout=5)

    def test_interrupted_before_intent(self):
        self.interrupt("before_intent")
        self.assertFalse(self.state.exists())
        self.cli(self.args)
        self.assertTrue((self.state / "intent.json").is_file())

    def test_interrupted_after_publish(self):
        self.interrupt("after_publish")
        intent = (self.state / "intent.json").read_bytes()
        file = self.state / "workspaces/a/script"
        self.assertEqual(stat.S_IMODE(file.stat().st_mode), 0o700)
        file.write_bytes(b"keep my edit\n")
        view = json.loads(self.cli(self.args).stdout)
        self.assertEqual(Path(view["workspaces"]["a"]), file.parent)
        self.assertEqual(file.read_bytes(), b"keep my edit\n")
        self.assertEqual((self.state / "intent.json").read_bytes(), intent)
        different = self.args.copy()
        different[different.index("--epoch") + 1] = "2"
        self.assertNotEqual(self.cli(different, check=False).returncode, 0)
        self.assertEqual((self.state / "intent.json").read_bytes(), intent)
        (self.state / "workspaces/b/script").write_bytes(b"second edit\n")
        self.cli(["capture", "--state", str(self.state)])
        self.assertIn("already captured", self.cli(self.args, check=False).stderr)

    def test_concurrent_prepares(self):
        first = self.paused("before_publish_lock")
        second = self.cli(self.args)
        intent = (self.state / "intent.json").read_bytes()
        file = self.state / "workspaces/b/script"
        file.write_bytes(b"started by the winner")
        out, errors = first.communicate(b"go", timeout=15)
        self.assertEqual(first.returncode, 0, errors)
        self.assertEqual(json.loads(out), json.loads(second.stdout))
        self.assertEqual(file.read_bytes(), b"started by the winner")
        self.assertEqual((self.state / "intent.json").read_bytes(), intent)
        ids = [value for task in json.loads(intent)["tasks"].values() for value in task.values()]
        self.assertEqual(len(set(ids)), 8)
        self.cli(self.args)
        self.assertEqual((self.state / "intent.json").read_bytes(), intent)

    def test_legacy_partial_directory_is_preserved(self):
        self.state.mkdir(mode=0o700)
        file = self.state / "local-edit"
        file.write_bytes(b"operator work")
        result = self.cli(self.args, check=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("preserve any edits", result.stderr)
        self.assertEqual(file.read_bytes(), b"operator work")
        self.assertEqual(list(self.state.iterdir()), [file])

    def test_readonly_input_is_bound_to_the_pair(self):
        args = [*self.args, "--input", "config"]
        self.cli(args)
        intent = json.loads((self.state / "intent.json").read_bytes())
        self.assertEqual(intent["version"], 2)
        self.assertFalse((self.state / "original").exists())
        self.assertEqual((self.state / "editable-original").read_bytes(), b"original\n")
        self.assertEqual(intent["input"], {"path": "config", "mode": "100644",
                         "preimage_sha256": hashlib.sha256(b"threshold=10\n").hexdigest()})
        self.assertNotEqual(self.cli(self.args, check=False).returncode, 0)
        for label in ("a", "b"):
            directory = self.state / "workspaces" / label
            self.assertEqual((directory / "config").read_bytes(), b"threshold=10\n")
            self.assertEqual(stat.S_IMODE((directory / "config").stat().st_mode), 0o400)
            (directory / "script").write_text(label)
        self.cli(args)
        context = self.state / "workspaces/a/config"
        context.chmod(0o600)
        capture = ["capture", "--state", str(self.state)]
        self.assertIn("read-only input", self.cli(capture, check=False).stderr)
        context.write_bytes(b"modified")
        context.chmod(0o400)
        self.assertIn("read-only input", self.cli(capture, check=False).stderr)
        self.assertFalse((self.state / "captured").exists())
        context.unlink()
        context.symlink_to(self.repo / "config")
        self.assertNotEqual(self.cli(capture, check=False).returncode, 0)
        context.unlink()
        context.write_bytes(b"threshold=10\n")
        context.chmod(0o400)
        self.cli(capture)
        self.assertEqual(sorted(p.name for p in (self.state / "captured").iterdir()), ["a", "b", "files.json"])

    def test_wrong_input_is_rejected_before_workspace_creation(self):
        for options in (["--input", "SCRIPT"], ["--input", "../config"], ["--input", "missing"],
                        ["--input", "config", "--input", "another"]):
            with self.subTest(options=options):
                self.assertNotEqual(self.cli([*self.args, *options], check=False).returncode, 0)
                self.assertFalse(self.state.exists())


class FullTreeCapture(unittest.TestCase):
    """Crash points in the durable handoff. The hosted trial exercises kernel mounts."""

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.state = Path(tmp.name)
        spec = importlib.util.spec_from_file_location("controller", CONTROLLER)
        self.controller = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(self.controller)
        original = b"base\n"
        self.edit = Path("nested") / "file.rs"
        (self.state / "tree-original").write_bytes(original)
        tasks = {label: {key: str(uuid.uuid4()) for key in ("workspace", "run", "upload", "changeset")}
                 for label in ("a", "b")}
        self.intent = {"version": 3, "git_revision": "git:sha1:" + "1" * 40,
                       "git_tree": "2" * 40, "path": str(self.edit), "mode": "100644",
                       "tasks": tasks,
                       "preimage_sha256": hashlib.sha256(original).hexdigest()}
        for parent in ("lower", "upper/a", "upper/b", "workspaces/a", "workspaces/b"):
            root = self.state / parent
            root.mkdir(parents=True, mode=0o700)
            (root / self.edit.parent).mkdir(mode=0o700)
            (root / self.edit).write_bytes(original if parent == "lower" else b"same edit\n")
            if not parent.startswith("upper"):
                (root / "context.rs").write_bytes(b"read-only input")
        workspace = self.controller.full_tree_workspace()
        for target, key, override in ((workspace, "verify_view", mock.Mock()),
                                      (workspace, "check_lower_mount", mock.Mock()),
                                      (self.controller, "full_tree_workspace", lambda: workspace)):
            patcher = mock.patch.object(target, key, override)
            patcher.start()
            self.addCleanup(patcher.stop)
        if not hasattr(os, "listxattr"):
            patcher = mock.patch.object(os, "listxattr", lambda path, **kw: (), create=True)
            patcher.start()
            self.addCleanup(patcher.stop)

    def test_undeclared_edit_blocks_both_captures(self):
        outside = self.state / "upper/b/context.rs"
        outside.write_bytes(b"unexpected change")
        with self.assertRaisesRegex(ValueError, "outside the declared file"):
            self.controller.capture(self.state, self.intent)
        self.assertFalse((self.state / "captured").exists())
        outside.unlink()
        self.controller.capture(self.state, self.intent)

    def test_untracked_directory_metadata_blocks_capture(self):
        directory = self.state / "upper/b/nested"
        for attribute in ("user.agent", "trusted.overlay.redirect", "trusted.overlay.opaque"):
            with self.subTest(attribute=attribute):
                attrs = lambda path, **kw: [attribute] if path == directory else []
                with mock.patch.object(os, "listxattr", side_effect=attrs):
                    with self.assertRaisesRegex(ValueError, "unexpected extended metadata"):
                        self.controller.capture(self.state, self.intent)
                self.assertFalse((self.state / "captured").exists())

    def test_wrong_operation_rejected_before_service_request_on_resume(self):
        controller, state, intent = self.controller, self.state, self.intent
        intent.update(tenant="ci", repository=str(uuid.uuid4()), epoch=1)
        controller.capture(state, intent)
        pack = state / "pack"
        pack.mkdir()
        manifest = {"version": 4, "selection": "full", "source_revision": intent["git_revision"],
                    "commit": "sha256:" + "a" * 64, "snapshot": "sha256:" + "b" * 64}
        raw = json.dumps(manifest).encode()
        (pack / "manifest.json").write_bytes(raw)
        journal = state / "import.json"
        controller.save_json(journal, {"version": 1, "tenant": "ci", "repository": intent["repository"],
                             "authority": "connected", "epoch": 1, "commit": manifest["commit"],
                             "pack_fingerprint": "sha256:" + hashlib.sha256(b"treeharbor-source-pack\0v4\0" + raw).hexdigest()})
        controller.save_json(state / "a-operations.json", [{"path_hex": b"other-path".hex()}])
        with self.assertRaisesRegex(ValueError, "do not match captured bytes"):
            controller.submit(SimpleNamespace(state=state, pack=pack, import_state=journal), intent)

    def test_service_recovery_with_one_id_and_no_worker_state(self):
        c = self.controller
        edits = {"a": b"first", "b": b"second"}
        original = (self.state / "tree-original").read_bytes()
        ids = self.intent["tasks"]
        tasks = {lane: dict(ids[lane], mode="100644", edited_hex=data.hex(),
                            sha256=hashlib.sha256(data).hexdigest(), state="awaiting_base",
                            result_tree=str(i+3)*40) for i,(lane,data) in enumerate(edits.items())}
        reply = dict(state="awaiting_base", epoch=1, tenant="test", repository=str(uuid.uuid4()),
                     git_revision=self.intent["git_revision"], tree=self.intent["git_tree"],
                     path=self.intent["path"], mode="100644", original_hex=original.hex(),
                     preimage_sha256=self.intent["preimage_sha256"], tasks=tasks)
        recovered = self.state / "fresh"
        args = SimpleNamespace(state=recovered, epoch=1, changeset=ids["b"]["changeset"])
        with mock.patch.object(c, "early_request", side_effect=lambda *_: json.loads(json.dumps(reply))):
            receipt = c.recover(args)
            self.assertNotIn("original_hex", receipt)
            self.assertNotIn("edited_hex", receipt["tasks"]["b"])
            self.assertEqual(receipt, c.recover(args))
            self.assertFalse((recovered / "workspaces").exists())
            intent = c.load(recovered / "intent.json")
            self.assertEqual(intent["tasks"], ids)
            records = c.read_captured(recovered, intent)
            for lane in ("a","b"):
                self.assertEqual((recovered / "captured" / lane).read_bytes(), edits[lane])
                self.assertFalse((recovered / (lane+"-operations.json")).exists())
            # The first lane was promoted on another host after recovery. Its
            # workspace no longer serves reads; the original retry must replay.
            reply["state"] = "partially_accepted"
            reply["tasks"]["a"]["state"] = "accepted"
            c.recover(args)
            self.assertEqual(c.load(recovered/"a-operations.json"),
                             c.edit_operation(intent, original, records["a"], edits["a"]))
            args.state = self.state / "another"
            reply["tasks"]["b"]["edited_hex"] = b"corrupted".hex()
            with self.assertRaisesRegex(ValueError, "damaged early change file"):
                c.recover(args)
            self.assertFalse(args.state.exists())

    def test_retry_before_and_after_capture_publication(self):
        controller, state, intent = self.controller, self.state, self.intent
        with mock.patch.object(Path, "rename", side_effect=OSError("before rename")):
            with self.assertRaisesRegex(OSError, "before rename"):
                controller.capture(state, intent)
        self.assertFalse((state / "captured").exists())
        real_sync = controller.syncdir

        def lost_ack(directory):
            if directory == state:
                raise OSError("after rename")
            real_sync(directory)

        with mock.patch.object(controller, "syncdir", side_effect=lost_ack):
            with self.assertRaisesRegex(OSError, "after rename"):
                controller.capture(state, intent)
        (state / "workspaces").rename(state / "detached")
        files = controller.capture(state, intent)
        self.assertEqual(files["a"], files["b"])
        self.assertEqual(files["a"]["sha256"], hashlib.sha256(b"same edit\n").hexdigest())
        with self.assertRaisesRegex(ValueError, "does not match"):
            controller.capture(state, dict(intent, tasks={"a": {"run": "other"}, "b": intent["tasks"]["b"]}))
        (state / "captured/b").write_bytes(b"changed")
        with self.assertRaisesRegex(ValueError, "damaged capture"):
            controller.capture(state, intent)


if __name__ == "__main__":
    unittest.main()
