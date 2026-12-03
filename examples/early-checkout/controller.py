#!/usr/bin/env python3
"""A trusted external controller for two single-file edits during Git ingestion."""
import argparse
import contextlib
import fcntl
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import stat
import struct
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


def save(path, data, mode=0o600):
    """The controller holds the state lock or exclusively owns this new directory."""
    if path.exists():
        raise FileExistsError(path)
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as tmp:
        try:
            tmp.write(data)
            tmp.flush()
            os.fchmod(tmp.fileno(), mode)
            os.fsync(tmp.fileno())
            os.rename(tmp.name, path)
        finally:
            Path(tmp.name).unlink(missing_ok=True)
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


def check_task_identities(tasks):
    require(set(tasks) == set(LABELS), "damaged task identities")
    identifiers = []
    for task in tasks.values():
        require(set(task) == {"workspace", "run", "upload", "changeset"}, "damaged task identities")
        for value in task.values():
            require(isinstance(value, str), "damaged task identity")
            parsed = uuid.UUID(value)
            require(str(parsed) == value and parsed.int != 0, "damaged task identity")
            identifiers.append(value)
    require(len(set(identifiers)) == len(identifiers), "duplicate task identities")


def existing_workspace_pair(state, selection):
    private_dir(state)
    if not (state / "intent.json").is_file():
        raise ValueError("incomplete controller state: preserve any edits here and prepare in a fresh state directory")
    intent = load(state / "intent.json")
    require({key: value for key, value in intent.items() if key != "tasks"} == selection,
            "this state already belongs to a different request; use another state directory")
    check_task_identities(intent["tasks"])
    require(not (state / "captured").exists(), "already captured; resume submit using the same state")
    preimage_file = "editable-original" if "input" in selection else "original"
    require(hashlib.sha256((state / preimage_file).read_bytes()).hexdigest() == selection["preimage_sha256"],
            "damaged local preimage")
    if "input" in selection:
        require(hashlib.sha256((state / "input").read_bytes()).hexdigest() == selection["input"]["preimage_sha256"],
                "damaged local input")
    private_dir(state / "workspaces")
    for label in LABELS:
        private_dir(state / "workspaces" / label)


def pinned_blob(source, commit, fmt, path):
    require(re.fullmatch(r"[a-zA-Z0-9_][a-zA-Z0-9._-]{0,127}", path),
            "choose an ordinary root-level file")
    entry = git(source, "ls-tree", "-z", commit, "--", path)
    meta, sep, name = entry.partition(b"\t")
    require(sep and name == path.encode() + b"\0", "path is absent from the pinned tree")
    mode, kind, oid = meta.decode().split()
    require(kind == "blob" and mode in ("100644", "100755"), "only an existing regular file is supported")
    require(0 <= int(git(source, "cat-file", "-s", oid)) <= LIMIT, "selected file exceeds 1 MiB")
    original = git(source, "cat-file", "blob", oid)
    require(hashlib.new(fmt, b"blob " + str(len(original)).encode() + b"\0" + original).hexdigest() == oid,
            "Git blob does not match the pinned tree")
    return {"path": path, "mode": mode, "preimage_sha256": hashlib.sha256(original).hexdigest()}, original


def prepare(args):
    private_dir(args.state.parent)
    require(len(args.inputs) <= 1, "choose at most one additional read-only input")
    require(args.epoch > 0 and str(uuid.UUID(args.repository)) == args.repository,
            "invalid repository scope or epoch")
    fmt = git(args.source, "rev-parse", "--show-object-format").strip().decode()
    width = {"sha1": 40, "sha256": 64}.get(fmt)
    require(width and re.fullmatch(r"[0-9a-f]+", args.git_commit) and len(args.git_commit) == width,
            "an exact full Git commit is required")
    resolved = git(args.source, "rev-parse", "--verify", args.git_commit + "^{commit}").strip().decode()
    require(resolved == args.git_commit, "the named object is not the selected commit")
    target, original = pinned_blob(args.source, args.git_commit, fmt, args.path)
    state = args.state
    selection = {"tenant": args.tenant, "repository": args.repository, "epoch": args.epoch,
                 "git_revision": f"git:{fmt}:{args.git_commit}", **target}
    if args.inputs:
        input_path = args.inputs[0]
        require(input_path.lower() != args.path.lower(), "choose distinct input and editable paths")
        context, input_bytes = pinned_blob(args.source, args.git_commit, fmt, input_path)
        selection.update(version=2, input=context)
    with contextlib.ExitStack() as resources:
        stage = None
        if not os.path.lexists(state):
            tmp = resources.enter_context(tempfile.TemporaryDirectory(prefix=".treeharbor-prepare-", dir=state.parent))
            stage = Path(tmp) / "pair"
            stage.mkdir(mode=0o700)
            if args.inputs:
                # A legacy submitter requires "original". Keep the extended
                # preimage separate so an older binary cannot skip the input.
                save(stage / "editable-original", original)
                save(stage / "input", input_bytes)
            else:
                save(stage / "original", original)
            views = stage / "workspaces"
            views.mkdir(mode=0o700)
            tasks = {}
            for label in LABELS:
                directory = views / label
                directory.mkdir(mode=0o700)
                save(directory / args.path, original, 0o700 if target["mode"] == "100755" else 0o600)
                if args.inputs:
                    save(directory / input_path, input_bytes, 0o500 if context["mode"] == "100755" else 0o400)
                tasks[label] = {k: str(uuid.uuid4()) for k in ("workspace", "run", "upload", "changeset")}
            syncdir(views)
            save_json(stage / "intent.json", dict(selection, tasks=tasks))
        # Cooperating controllers lock the private parent only for publication.
        # Work on independent task pairs can prepare their files concurrently.
        parent_fd = os.open(state.parent, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
        resources.callback(os.close, parent_fd)
        fcntl.flock(parent_fd, fcntl.LOCK_EX)
        if os.path.lexists(state):
            existing_workspace_pair(state, selection)
        else:
            require(stage is not None, "state was removed during prepare; inspect it before retrying")
            stage.rename(state)
            syncdir(stage.parent)
        # A retry may be the first process to survive publication long enough
        # to acknowledge the parent directory entry durably.
        os.fsync(parent_fd)
    return {"git_revision": selection["git_revision"], "workspaces": {
        label: str(state / "workspaces" / label) for label in LABELS}}


def stopped_file(path):
    fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    with os.fdopen(fd, "rb") as file:
        status = os.fstat(fd)
        require(stat.S_ISREG(status.st_mode) and status.st_nlink == 1 and status.st_size <= LIMIT,
                "capture requires a single bounded regular file")
        data = file.read(LIMIT + 1)
    require(len(data) == status.st_size, "file size changed during capture")
    return data, stat.S_IMODE(status.st_mode)


def full_tree_workspace():
    path = Path(__file__).resolve().parents[1] / "early-tree/workspace.py"
    spec = importlib.util.spec_from_file_location("treeharbor_early_tree", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def check_copyup_metadata(upper, lower):
    # OverlayFS may annotate copied-up entries. Ordinary user metadata and ACL
    # changes have no representation in a Git ChangeSet.
    internal = {"trusted.overlay.origin", "trusted.overlay.impure", "trusted.overlay.metacopy"}
    lower_attrs = set(os.listxattr(lower, follow_symlinks=False))
    attrs = set(os.listxattr(upper, follow_symlinks=False)) - internal
    require(attrs == lower_attrs, "unexpected extended metadata in the workspace")
    for attr in attrs:
        require(not attr.startswith(("trusted.overlay.", "user.overlay."))
                and os.getxattr(upper, attr, follow_symlinks=False) == os.getxattr(lower, attr, follow_symlinks=False),
                "unexpected extended metadata in the workspace")


def tree_edit(state, label, path):
    """The operator has stopped all writers. Only the declared file may be copied up."""
    upper = state / "upper" / label
    lower = state / "lower"
    view = state / "workspaces" / label
    for part in path.split("/"):
        require(stat.S_ISDIR(upper.lstat().st_mode) and set(os.listdir(upper)) == {part},
                "overlay contains changes outside the declared file")
        require(stat.S_ISDIR(view.lstat().st_mode) and set(os.listdir(view)) == set(os.listdir(lower))
                and stat.S_IMODE(view.stat().st_mode) == stat.S_IMODE(lower.stat().st_mode),
                "workspace directory differs from the pinned tree")
        check_copyup_metadata(upper, lower)
        upper, lower, view = upper / part, lower / part, view / part
    require(stat.S_ISREG(upper.lstat().st_mode), "expected a regular edited file in the overlay")
    check_copyup_metadata(upper, lower)
    return stopped_file(view)


def capture_seal(intent, files):
    body = json.dumps({"intent": intent, "files": files}, sort_keys=True, separators=(",", ":")).encode()
    return {"version": 1, "sha256": hashlib.sha256(body).hexdigest()}


def read_captured(state, intent):
    target = state / "captured"
    files = load(target / "files.json")
    if intent.get("version") == 3:
        require(set(files) == set(LABELS) and load(target / "sealed.json") == capture_seal(intent, files),
                "capture does not match this pair of tasks")
        for label in LABELS:
            data, _ = stopped_file(target / label)
            require(files[label].get("mode") in ("100644", "100755")
                    and hashlib.sha256(data).hexdigest() == files[label].get("sha256"), "damaged capture")
        # The first process could have stopped between rename and fsync.
        syncdir(state)
    return files


def capture(state, intent):
    target = state / "captured"
    if target.exists():
        return read_captured(state, intent)
    tree = intent.get("version") == 3
    if tree:
        check_task_identities(intent["tasks"])
        workspace = full_tree_workspace()
        workspace.repo_path(intent["path"].encode())
        workspace.check_lower_mount(state)
        original, mode = stopped_file(state / "lower" / intent["path"])
        require((state / "tree-original").read_bytes() == original
                and hashlib.sha256(original).hexdigest() == intent["preimage_sha256"]
                and intent["mode"] == ("100755" if mode & stat.S_IXUSR else "100644"),
                "declared preimage differs from the pinned file")
    metadata = {}
    context = intent.get("input")
    names = {intent["path"]}
    if context:
        names.add(context["path"])
    with tempfile.TemporaryDirectory(dir=state) as temp:
        stage = Path(temp) / "pair"
        stage.mkdir()
        for label in LABELS:
            directory = state / "workspaces" / label
            private_dir(directory)
            if tree:
                # Hash every visible path with the declared file restored to its
                # preimage. Kernel-owned xattrs may be invisible to this uid.
                workspace.verify_view(state, intent, label)
                data, file_mode = tree_edit(state, label, intent["path"])
            else:
                require(set(os.listdir(directory)) == names, "unexpected added or removed file")
                data, file_mode = stopped_file(directory / intent["path"])
            if context:
                input_bytes, input_mode = stopped_file(directory / context["path"])
                expected_mode = 0o500 if context["mode"] == "100755" else 0o400
                require(input_mode == expected_mode and hashlib.sha256(input_bytes).hexdigest() == context["preimage_sha256"],
                        "read-only input content or permissions changed")
            mode = "100755" if file_mode & stat.S_IXUSR else "100644"
            digest = hashlib.sha256(data).hexdigest()
            require((digest, mode) != (intent["preimage_sha256"], intent["mode"]), "task made no change")
            metadata[label] = {"mode": mode, "sha256": digest}
            save(stage / label, data)
        if tree:
            save_json(stage / "sealed.json", capture_seal(intent, metadata))
        else:
            require(metadata["a"] != metadata["b"], "fixture requires two distinct edits")
        save_json(stage / "files.json", metadata)
        stage.rename(target)
        syncdir(state)
    return metadata


def expect(actual, **fields):
    require(all(actual.get(key) == value for key, value in fields.items()), "service receipt identity mismatch")


def blob_id(data):
    # Canonical core::Object v1 blob frame. The captured digest hashes raw
    # bytes; the operations submitted to the service address framed objects.
    frame = b"treeharbor\0" + struct.pack(">HBQ", 1, 1, len(data)) + data
    return "sha256:" + hashlib.sha256(frame).hexdigest()


def edit_operation(intent, original, recorded, edited):
    return [{"path_hex": intent["path"].encode().hex(),
             "expected": {"mode": int(intent["mode"], 8), "object": blob_id(original)},
             "replacement": {"mode": int(recorded["mode"], 8), "object": blob_id(edited)}}]


def git_path_proof(source, intent):
    """Read only the commit and the trees on the path to the file."""
    workspace = full_tree_workspace()
    parts = workspace.repo_path(intent["path"].encode()).split("/")
    _, algo, commit = intent["git_revision"].split(":")
    width = {"sha1": 40, "sha256": 64}.get(algo)
    require(width and re.fullmatch(f"[0-9a-f]{{{width}}}", commit), "invalid Git revision")
    names = [commit, f"{commit}^{{tree}}"] + [f'{commit}:{"/".join(parts[:i])}' for i in range(1, len(parts))]
    objects = []
    remaining = 512 * 1024
    with tempfile.TemporaryFile() as queries:
        queries.write(("\n".join(names) + "\n").encode())
        queries.seek(0)
        cmd, env = workspace.git_command(source, "cat-file", "--batch")
        with subprocess.Popen(cmd, env=env, stdin=queries, stdout=subprocess.PIPE) as proc:
            try:
                for i in range(len(names)):
                    fields = proc.stdout.readline(128).split()
                    kind = b"commit" if i == 0 else b"tree"
                    require(len(fields) == 3 and fields[1] == kind, "missing Git path proof object")
                    oid, _, raw_size = fields
                    size = int(raw_size)
                    require(0 <= size <= remaining, "Git path proof exceeds 512 KiB")
                    data = proc.stdout.read(size)
                    require(len(data) == size and proc.stdout.read(1) == b"\n"
                            and workspace.git_hash(algo, kind, data) == oid.decode(), "invalid Git proof object")
                    if i < 2:
                        require(oid.decode() == (commit if i == 0 else intent["git_tree"]), "wrong pinned tree")
                    remaining -= size
                    objects.append(data.hex())
                require(not proc.stdout.read(1) and proc.wait() == 0, "Git path proof read failed")
            finally:
                if proc.poll() is None:
                    proc.kill()
    return {"commit_hex": objects[0], "trees_hex": objects[1:]}


def early_request(args, fields):
    # The payload can contain three private files. It is never a command-line argument.
    private_dir(args.state.parent)
    with tempfile.NamedTemporaryFile(dir=args.state.parent) as payload:
        payload.write(json.dumps(fields, separators=(",", ":")).encode())
        payload.flush()
        reply = subprocess.check_output([args.treeharbor, "client", "--socket", args.socket,
                                         "--credential-file", args.credential_file,
                                         "early-change", "--request", payload.name])
    data = json.loads(reply)
    require(data.get("version") == 1, "unsupported early change response")
    return data["result"]


def checked_pair(reply):
    tasks = reply["tasks"]
    require(set(tasks) == set(LABELS), "service returned an incomplete pair")
    ids = {lane: {k: tasks[lane][k] for k in ("workspace", "run", "upload", "changeset")} for lane in LABELS}
    check_task_identities(ids)
    parts = reply["git_revision"].split(":")
    require(len(parts) == 3 and parts[0] == "git" and parts[1] in ("sha1", "sha256"), "invalid Git identity")
    oid = re.compile("[0-9a-f]{%d}" % (40 if parts[1] == "sha1" else 64))
    full_tree_workspace().repo_path(reply["path"].encode())
    require(oid.fullmatch(parts[2]) and oid.fullmatch(reply["tree"])
            and reply["mode"] in ("100644", "100755")
            and re.fullmatch("[0-9a-f]{64}", reply["preimage_sha256"]), "invalid pair base")
    states = []
    for lane in LABELS:
        task = tasks[lane]
        require(task["mode"] in ("100644", "100755") and re.fullmatch("[0-9a-f]{64}", task["sha256"])
                and oid.fullmatch(task["result_tree"])
                and task["state"] in ("awaiting_base", "accepted"), "invalid early change receipt")
        states.append(task["state"])
    expect(reply, state=states[0] if states[0] == states[1] else "partially_accepted")
    intent = {k: reply[k] for k in ("tenant", "repository", "epoch", "git_revision", "path", "mode", "preimage_sha256")}
    return dict(intent, version=3, git_tree=reply["tree"], tasks=ids)


def deposit(args, intent):
    require(intent.get("version") == 3, "deposit requires the full-tree workspace pair")
    records = capture(args.state, intent)
    original, _ = stopped_file(args.state / "tree-original")
    require(hashlib.sha256(original).hexdigest() == intent["preimage_sha256"], "damaged original file")
    fields = {k: intent[k] for k in ("tenant", "repository", "epoch", "git_revision", "path", "mode")}
    tasks = {}
    for lane in LABELS:
        data, _ = stopped_file(args.state / "captured" / lane)
        require(hashlib.sha256(data).hexdigest() == records[lane]["sha256"], "damaged capture")
        tasks[lane] = dict(intent["tasks"][lane], mode=records[lane]["mode"], edited_hex=data.hex())
    reply = early_request(args, dict(fields, method="save", proof=git_path_proof(args.source, intent),
                                     original_hex=original.hex(), tasks=tasks))
    require(checked_pair(reply) == intent, "early change receipt differs from this task pair")
    for lane in LABELS:
        expect(reply["tasks"][lane], **records[lane])
    return reply


def recover(args):
    reply = early_request(args, {"method": "get", "changeset": args.changeset, "epoch": args.epoch})
    intent = checked_pair(reply)
    require(intent["epoch"] == args.epoch and any(t["changeset"] == args.changeset for t in intent["tasks"].values()),
            "returned a different change or epoch")

    def decode(encoded, digest):
        require(isinstance(encoded, str) and len(encoded) <= 2 * LIMIT, "oversized early change file")
        data = bytes.fromhex(encoded)
        require(data.hex() == encoded and hashlib.sha256(data).hexdigest() == digest, "damaged early change file")
        return data

    original = decode(reply.pop("original_hex"), intent["preimage_sha256"])
    records = {lane: {k: reply["tasks"][lane][k] for k in ("mode", "sha256")} for lane in LABELS}
    edits = {lane: decode(reply["tasks"][lane].pop("edited_hex"), records[lane]["sha256"]) for lane in LABELS}
    state = args.state
    with tempfile.TemporaryDirectory(dir=state.parent) as tmp:
        stage = Path(tmp) / "pair"
        stage.mkdir(mode=0o700)
        save_json(stage / "intent.json", intent)
        save(stage / "lock", b"")
        save(stage / "tree-original", original)
        captured = stage / "captured"
        captured.mkdir(mode=0o700)
        for lane in LABELS:
            save(captured / lane, edits[lane])
            if reply["tasks"][lane]["state"] == "accepted":
                # An already closed workspace no longer serves source reads. These
                # exact operations allow the normal submit retry to return its receipt.
                save_json(stage / (lane + "-operations.json"), edit_operation(intent, original, records[lane], edits[lane]))
        save_json(captured / "files.json", records)
        save_json(captured / "sealed.json", capture_seal(intent, records))
        syncdir(stage)
        with full_tree_workspace().locked(state.parent, os.O_RDONLY | os.O_DIRECTORY):
            if os.path.lexists(state):
                private_dir(state)
                if (state / "intent.json").exists():
                    with full_tree_workspace().locked(state / "lock", os.O_RDWR | os.O_CREAT):
                        require(load(state / "intent.json") == intent and read_captured(state, intent) == records
                                and stopped_file(state / "tree-original")[0] == original,
                                "destination contains another capture")
                        for src in stage.glob("*-operations.json"):
                            dest = state / src.name
                            if dest.exists():
                                require(load(dest) == load(src), "saved operations differ from the accepted change")
                            else:
                                save(dest, src.read_bytes())
                    syncdir(state.parent)
                    return reply
            stage.rename(state)
            syncdir(state.parent)
    return reply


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
    context = intent.get("input")
    tree = intent.get("version") == 3
    preimage_name = "tree-original" if tree else ("editable-original" if context else "original")
    original = (state / preimage_name).read_bytes()
    require(hashlib.sha256(original).hexdigest() == intent["preimage_sha256"], "damaged local preimage")
    if context:
        input_bytes = (state / "input").read_bytes()
        require(hashlib.sha256(input_bytes).hexdigest() == context["preimage_sha256"], "damaged local input")
    captured = read_captured(state, intent)
    expected_ops = {}
    if tree:
        for label in LABELS:
            file = state / "captured" / label
            ops = edit_operation(intent, original, captured[label], file.read_bytes())
            saved_ops = state / (label + "-operations.json")
            if saved_ops.exists():
                require(load(saved_ops) == ops, "saved operations do not match captured bytes")
            expected_ops[label] = ops
    admission = {"base": base, "snapshot": snapshot, "profile": args.profile_digest}
    bound = state / "admission.json"
    if bound.exists():
        require(load(bound) == admission, "native admission or profile differs from the original attempt")
    fence = ["--authority", "connected", "--epoch", str(intent["epoch"])]

    def cli(*argv):
        body = subprocess.check_output([args.treeharbor, "client", "--socket", args.socket,
                                        "--credential-file", args.credential_file, *argv])
        envelope = json.loads(body)
        require(envelope.get("version") == 1, "unexpected service response version")
        return envelope["result"]

    def admitted_object(ws, selected, original_bytes, output):
        observed = cli("source-file", *fence, "--workspace", ws, "--generation", "1",
                       "--path", selected["path"], "--output", output)
        expect(observed, workspace=ws, generation=1, authority="connected", epoch=intent["epoch"],
               base=base, snapshot=snapshot, profile_digest=args.profile_digest, mode=selected["mode"])
        require(DIGEST.fullmatch(observed["object"]) and output.read_bytes() == original_bytes,
                "admitted preimage bytes differ from Git")
        return observed["object"]

    expect(cli("repository-info"), tenant=intent["tenant"], repository=intent["repository"],
           authority="connected", epoch=intent["epoch"])
    registered = cli("profile-get", "--profile-digest", args.profile_digest)
    expect(registered, profile_digest=args.profile_digest)
    profile = registered["profile"]
    if tree:
        require(profile == {"kind": "full"}, "full-tree workspaces require a full delivery profile")
    if profile != {"kind": "full"}:
        # The controller only projects root files. Their sparse selectors must
        # therefore be exact. A repository reader can fetch paths outside them.
        required = {intent["path"].encode().hex()}
        if context:
            required.add(context["path"].encode().hex())
        require(profile.get("kind") == "sparse" and isinstance(profile.get("paths_hex"), list)
                and required.issubset(profile["paths_hex"]), "delivery profile omits a task file")
    changes = []
    for label in LABELS:
        ids = intent["tasks"][label]
        run, ws, change = ids["run"], ids["workspace"], ids["changeset"]
        create = cli("api-run-create", "--key", "create-" + run, *fence, "--workspace", ws,
                     "--run", run, "--base", base, "--profile-digest", args.profile_digest,
                     "--agent", "early-checkout-example", "--task", label)
        expect(create, run=run, workspace=ws, base=base, profile_digest=args.profile_digest, generation=1,
               epoch=intent["epoch"], origin="external_api", execution_observed=False)
        if not bound.exists():
            save_json(bound, admission)
        ops_path = state / (label + "-operations.json")
        if not ops_path.exists():
            with tempfile.TemporaryDirectory(dir=state) as tmp:
                preimage = admitted_object(ws, intent, original, Path(tmp) / "baseline")
                if context:
                    admitted_object(ws, context, input_bytes, Path(tmp) / "input")
            file = state / "captured" / label
            require(hashlib.sha256(file.read_bytes()).hexdigest() == captured[label]["sha256"], "damaged capture")
            cli("change-begin", "--key", "upload-" + run, *fence, "--upload", ids["upload"],
                "--run", run, "--generation", "1")
            replacement = cli("change-put", "--upload", ids["upload"], "--file", file)["object"]
            require(DIGEST.fullmatch(replacement), "invalid accepted replacement object")
            operations = [{"path_hex": intent["path"].encode().hex(),
                           "expected": {"mode": int(intent["mode"], 8), "object": preimage},
                           "replacement": {"mode": int(captured[label]["mode"], 8), "object": replacement}}]
            if tree:
                require(operations == expected_ops[label], "service object IDs differ from the sealed edit")
            save_json(ops_path, operations)
        accepted = cli("change-submit", "--key", "accept-" + run, *fence, "--upload", ids["upload"],
                       "--changeset", change, "--previous-version", "0", "--operations", ops_path)
        expect(accepted, run=run, changeset=change, version=1, state="accepted", base_revision=base,
               base_snapshot=snapshot, run_origin="external_api", execution_observed=False)
        require(DIGEST.fullmatch(accepted["result_snapshot"]), "invalid result snapshot")
        closed = cli("api-run-close", "--key", "close-" + run, *fence, "--run", run, "--generation", "1")
        expect(closed, workspace=ws, run=run, state="deleted", run_state="closed")
        changes.append(dict(accepted, workspace=ws))
    if not tree:
        require(changes[0]["result_snapshot"] != changes[1]["result_snapshot"], "identical result snapshots")
    return {"git_revision": intent["git_revision"], "base": base, "snapshot": snapshot, "changes": changes}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    subs = parser.add_subparsers(dest="action", required=True)
    prep = subs.add_parser("prepare")
    for name in ("source", "git-commit", "path", "tenant", "repository"):
        prep.add_argument("--" + name, required=True)
    prep.add_argument("--input", dest="inputs", action="append", default=[],
                      help="One additional pinned, read-only root-level file needed by both tasks")
    prep.add_argument("--epoch", type=int, required=True)
    cap = subs.add_parser("capture")
    sub = subs.add_parser("submit")
    for name in ("treeharbor", "socket", "profile-digest"):
        sub.add_argument("--" + name, required=True)
    for name in ("credential-file", "pack", "import-state"):
        sub.add_argument("--" + name, type=Path, required=True)
    dep = subs.add_parser("deposit", help="Save both full-tree edits to the service before import finishes")
    dep.add_argument("--source", required=True, type=Path)
    rec = subs.add_parser("recover", help="Rebuild a stopped pair from the service using either ChangeSet ID")
    rec.add_argument("--changeset", required=True)
    rec.add_argument("--epoch", type=int, required=True)
    for stage in (dep, rec):
        for name in ("treeharbor", "socket", "credential-file"):
            stage.add_argument("--" + name, required=True)
    for stage in (prep, cap, sub, dep, rec):
        stage.add_argument("--state", type=Path, required=True)
    args = parser.parse_args()
    os.umask(0o077)
    require(args.state.is_absolute(), "use an absolute state directory")
    if args.action == "prepare":
        result = prepare(args)
    elif args.action == "recover":
        result = recover(args)
    else:
        private_dir(args.state)
        fd = os.open(args.state / "lock", os.O_RDWR | os.O_CREAT | os.O_NOFOLLOW, 0o600)
        with os.fdopen(fd, "rb+") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            intent = load(args.state / "intent.json")
            require(("version" not in intent and "input" not in intent)
                    or (intent.get("version") == 2 and isinstance(intent.get("input"), dict) and intent["input"])
                    or (intent.get("version") == 3 and "input" not in intent and "git_tree" in intent),
                    "unsupported early workspace journal version")
            if args.action == "capture":
                result = capture(args.state, intent)
            elif args.action == "deposit":
                result = deposit(args, intent)
            else:
                result = submit(args, intent)
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, KeyError, subprocess.SubprocessError) as error:
        raise SystemExit(str(error))
