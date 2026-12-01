#!/usr/bin/env python3
"""A trusted external controller for two single-file edits during Git ingestion."""
import argparse
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import stat
import subprocess
import tempfile
import uuid


LIMIT = 1024 * 1024
LABELS = ("a", "b")
DIGEST = re.compile(r"sha256:[0-9a-f]{64}")


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def syncdir(path):
    fd = os.open(path, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        os.fsync(fd)
    finally:
        os.close(fd)


def save(path, data):
    """Durably create once, leaving an already published intent unchanged."""
    with tempfile.NamedTemporaryFile(dir=path.parent) as tmp:
        tmp.write(data)
        tmp.flush()
        os.fsync(tmp.fileno())
        os.link(tmp.name, path)
    syncdir(path.parent)


def save_json(path, value):
    save(path, (json.dumps(value, sort_keys=True) + "\n").encode())


def load(path):
    return json.loads(path.read_bytes())


def private_dir(path):
    st = path.lstat()
    require(stat.S_ISDIR(st.st_mode) and st.st_uid == os.getuid() and st.st_mode & 0o077 == 0,
            "controller directory must be owner-only")


def git(source, *args):
    env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
    env.update(GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull, GIT_NO_REPLACE_OBJECTS="1",
               GIT_NO_LAZY_FETCH="1", GIT_TERMINAL_PROMPT="0")
    return subprocess.check_output(["git", "-C", source, "--literal-pathspecs", *args], env=env)


def prepare(args):
    private_dir(args.state.parent)
    require(re.fullmatch(r"[a-zA-Z0-9_][a-zA-Z0-9._-]{0,127}", args.path),
            "choose one ordinary root-level file")
    require(args.epoch > 0 and str(uuid.UUID(args.repository)) == args.repository,
            "invalid repository scope or epoch")
    fmt = git(args.source, "rev-parse", "--show-object-format").strip().decode()
    width = {"sha1": 40, "sha256": 64}.get(fmt)
    require(width and re.fullmatch(r"[0-9a-f]+", args.git_commit) and len(args.git_commit) == width,
            "an exact full Git commit is required")
    resolved = git(args.source, "rev-parse", "--verify", args.git_commit + "^{commit}").strip().decode()
    require(resolved == args.git_commit, "the named object is not the selected commit")
    entry = git(args.source, "ls-tree", "-z", args.git_commit, "--", args.path)
    meta, sep, name = entry.partition(b"\t")
    require(sep and name == args.path.encode() + b"\0", "path is absent from the pinned tree")
    mode, kind, oid = meta.decode().split()
    require(kind == "blob" and mode in ("100644", "100755"), "only an existing regular file is supported")
    require(0 <= int(git(args.source, "cat-file", "-s", oid)) <= LIMIT, "selected file exceeds 1 MiB")
    original = git(args.source, "cat-file", "blob", oid)
    require(hashlib.new(fmt, b"blob " + str(len(original)).encode() + b"\0" + original).hexdigest() == oid,
            "Git blob does not match the pinned tree")
    state = args.state
    state.mkdir(mode=0o700)
    syncdir(state.parent)
    save(state / "original", original)
    (state / "workspaces").mkdir()
    tasks = {}
    for label in LABELS:
        directory = state / "workspaces" / label
        directory.mkdir()
        path = directory / args.path
        save(path, original)
        path.chmod(0o700 if mode == "100755" else 0o600)
        tasks[label] = {k: str(uuid.uuid4()) for k in ("workspace", "run", "upload", "changeset")}
    intent = {"tenant": args.tenant, "repository": args.repository, "epoch": args.epoch,
              "git_revision": f"git:{fmt}:{args.git_commit}", "path": args.path, "mode": mode,
              "preimage_sha256": hashlib.sha256(original).hexdigest(), "tasks": tasks}
    save_json(state / "intent.json", intent)
    return {"git_revision": intent["git_revision"], "workspaces": {
        label: str(state / "workspaces" / label) for label in LABELS}}


def capture(state, intent):
    target = state / "captured"
    if target.exists():
        return load(target / "files.json")
    metadata = {}
    with tempfile.TemporaryDirectory(dir=state) as temp:
        stage = Path(temp) / "pair"
        stage.mkdir()
        for label in LABELS:
            directory = state / "workspaces" / label
            private_dir(directory)
            require(sorted(os.listdir(directory)) == [intent["path"]], "unexpected added or removed file")
            fd = os.open(directory / intent["path"], os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
            with os.fdopen(fd, "rb") as file:
                status = os.fstat(fd)
                require(stat.S_ISREG(status.st_mode) and status.st_nlink == 1 and status.st_size <= LIMIT,
                        "capture requires a single bounded regular file")
                data = file.read(LIMIT + 1)
            require(len(data) == status.st_size, "file size changed during capture")
            mode = "100755" if status.st_mode & stat.S_IXUSR else "100644"
            digest = hashlib.sha256(data).hexdigest()
            require((digest, mode) != (intent["preimage_sha256"], intent["mode"]), "task made no change")
            metadata[label] = {"mode": mode, "sha256": digest}
            save(stage / label, data)
        require(metadata["a"] != metadata["b"], "fixture requires two distinct edits")
        save_json(stage / "files.json", metadata)
        stage.rename(target)
        syncdir(state)
    return metadata


def expect(actual, **fields):
    require(all(actual.get(key) == value for key, value in fields.items()), "service receipt identity mismatch")


def submit(args, intent):
    state = args.state
    raw_manifest = (args.pack / "manifest.json").read_bytes()
    manifest = json.loads(raw_manifest)
    require(manifest["version"] in (2, 4) and manifest["selection"] == "full"
            and manifest["source_revision"] == intent["git_revision"], "wrong Git origin in full pack")
    require(DIGEST.fullmatch(manifest["commit"]) and DIGEST.fullmatch(manifest["snapshot"]),
            "invalid native base or snapshot")
    base, snapshot = "native:" + manifest["commit"], manifest["snapshot"]
    prefix = f"treeharbor-source-pack\0v{manifest['version']}\0".encode()
    fingerprint = "sha256:" + hashlib.sha256(prefix + raw_manifest).hexdigest()
    journal = load(args.import_state)
    expect(journal, version=1, tenant=intent["tenant"], repository=intent["repository"],
           authority="connected", epoch=intent["epoch"], commit=manifest["commit"],
           pack_fingerprint=fingerprint)
    credential_stat = args.credential_file.lstat()
    require(stat.S_ISREG(credential_stat.st_mode) and credential_stat.st_uid == os.getuid()
            and credential_stat.st_mode & 0o077 == 0 and credential_stat.st_size <= 4096,
            "use an owner-private credential file")
    cred = load(args.credential_file)
    expect(cred, tenant=intent["tenant"], repository=intent["repository"])
    del cred
    original = (state / "original").read_bytes()
    require(hashlib.sha256(original).hexdigest() == intent["preimage_sha256"], "damaged local preimage")
    captured = load(state / "captured" / "files.json")
    admission = {"base": base, "snapshot": snapshot, "profile": args.profile_digest}
    bound = state / "admission.json"
    if not bound.exists():
        save_json(bound, admission)
    require(load(bound) == admission, "native admission or profile differs from the original attempt")
    fence = ["--authority", "connected", "--epoch", str(intent["epoch"])]

    def cli(*argv):
        body = subprocess.check_output([args.treeharbor, "client", "--socket", args.socket,
                                        "--credential-file", args.credential_file, *argv])
        envelope = json.loads(body)
        require(envelope.get("version") == 1, "unexpected service response version")
        return envelope["result"]

    changes = []
    for label in LABELS:
        ids = intent["tasks"][label]
        run, ws, change = ids["run"], ids["workspace"], ids["changeset"]
        create = cli("api-run-create", "--key", "create-" + run, *fence, "--workspace", ws,
                     "--run", run, "--base", base, "--profile-digest", args.profile_digest,
                     "--agent", "early-checkout-example", "--task", label)
        expect(create, run=run, workspace=ws, base=base, profile_digest=args.profile_digest, generation=1,
               epoch=intent["epoch"], origin="external_api", execution_observed=False)
        ops_path = state / (label + "-operations.json")
        if not ops_path.exists():
            with tempfile.TemporaryDirectory(dir=state) as tmp:
                baseline = Path(tmp) / "baseline"
                read = cli("source-file", *fence, "--workspace", ws, "--generation", "1",
                           "--path", intent["path"], "--output", baseline)
                expect(read, workspace=ws, generation=1, authority="connected", epoch=intent["epoch"],
                       base=base, snapshot=snapshot, profile_digest=args.profile_digest, mode=intent["mode"])
                require(baseline.read_bytes() == original and DIGEST.fullmatch(read["object"]),
                        "admitted preimage bytes differ from Git")
            file = state / "captured" / label
            require(hashlib.sha256(file.read_bytes()).hexdigest() == captured[label]["sha256"], "damaged capture")
            cli("change-begin", "--key", "upload-" + run, *fence, "--upload", ids["upload"],
                "--run", run, "--generation", "1")
            replacement = cli("change-put", "--upload", ids["upload"], "--file", file)["object"]
            require(DIGEST.fullmatch(replacement), "invalid accepted replacement object")
            save_json(ops_path, [{"path_hex": intent["path"].encode().hex(),
                      "expected": {"mode": int(intent["mode"], 8), "object": read["object"]},
                      "replacement": {"mode": int(captured[label]["mode"], 8), "object": replacement}}])
        accepted = cli("change-submit", "--key", "accept-" + run, *fence, "--upload", ids["upload"],
                       "--changeset", change, "--previous-version", "0", "--operations", ops_path)
        expect(accepted, run=run, changeset=change, version=1, state="accepted", base_revision=base,
               base_snapshot=snapshot, run_origin="external_api", execution_observed=False)
        require(DIGEST.fullmatch(accepted["result_snapshot"]), "invalid result snapshot")
        closed = cli("api-run-close", "--key", "close-" + run, *fence, "--run", run, "--generation", "1")
        expect(closed, workspace=ws, run=run, state="deleted", run_state="closed")
        changes.append(dict(accepted, workspace=ws))
    require(changes[0]["result_snapshot"] != changes[1]["result_snapshot"], "identical result snapshots")
    return {"git_revision": intent["git_revision"], "base": base, "snapshot": snapshot, "changes": changes}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    subs = parser.add_subparsers(dest="action", required=True)
    prep = subs.add_parser("prepare")
    for name in ("source", "git-commit", "path", "tenant", "repository"):
        prep.add_argument("--" + name, required=True)
    prep.add_argument("--epoch", type=int, required=True)
    cap = subs.add_parser("capture")
    sub = subs.add_parser("submit")
    for name in ("treeharbor", "socket", "profile-digest"):
        sub.add_argument("--" + name, required=True)
    for name in ("credential-file", "pack", "import-state"):
        sub.add_argument("--" + name, type=Path, required=True)
    for stage in (prep, cap, sub):
        stage.add_argument("--state", type=Path, required=True)
    args = parser.parse_args()
    os.umask(0o077)
    require(args.state.is_absolute(), "use an absolute state directory")
    if args.action == "prepare":
        result = prepare(args)
    else:
        private_dir(args.state)
        fd = os.open(args.state / "lock", os.O_RDWR | os.O_CREAT | os.O_NOFOLLOW, 0o600)
        with os.fdopen(fd, "rb+") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            intent = load(args.state / "intent.json")
            result = capture(args.state, intent) if args.action == "capture" else submit(args, intent)
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, KeyError, subprocess.SubprocessError) as error:
        raise SystemExit(str(error))
