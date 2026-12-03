#!/usr/bin/env python3
"""Prepare and remount two file-only Linux workspaces from a pinned local Git tree."""
import argparse
import contextlib
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import stat
import subprocess
import sys
import tempfile
import uuid


LABELS = ("a", "b")
MAX_ENTRIES = 16384
MAX_BYTES = 128 << 20
MAX_FILE = 8 << 20
MAX_EDIT = 1 << 20
MAX_LIST = 8 << 20
ALLOWED_PART = re.compile(rb"[A-Za-z0-9_.+-]{1,255}")
FLAGS = {"nodev", "noexec", "nosuid"}


def require(ok, message):
    if not ok:
        raise ValueError(message)


def git_command(source, *args):
    env = dict(PATH=os.defpath, LC_ALL="C", GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull,
               GIT_NO_LAZY_FETCH="1", GIT_NO_REPLACE_OBJECTS="1", GIT_TERMINAL_PROMPT="0")
    return ["git", "--no-pager", "-c", "core.hooksPath=/dev/null", "-c", "protocol.allow=never",
            "-C", source, "--literal-pathspecs", *args], env


def git(source, *args, limit=MAX_LIST):
    argv, env = git_command(source, *args)
    with subprocess.Popen(argv, env=env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE) as proc:
        try:
            result = proc.stdout.read(limit + 1)
            require(len(result) <= limit, "Git metadata exceeds the workspace limit")
            require(proc.wait() == 0, "cannot read the selected commit from local Git")
            return result
        finally:
            if proc.poll() is None:
                proc.kill()


def git_hash(algo, kind, content):
    digest = hashlib.new(algo)
    digest.update(kind + b" " + str(len(content)).encode() + b"\0")
    digest.update(content)
    return digest.hexdigest()


def repo_path(raw):
    parts = raw.split(b"/")
    require(len(raw) <= 1024 and len(parts) <= 32 and all(
        ALLOWED_PART.fullmatch(part) and part.lower() not in (b".", b"..", b".git") for part in parts),
        "unsupported repository path for early-tree checkout")
    return raw.decode("ascii")


def commit_tree(source, commit):
    algo = git(source, "rev-parse", "--show-object-format", limit=16).strip().decode()
    width = {"sha1": 40, "sha256": 64}.get(algo)
    require(width and re.fullmatch("[0-9a-f]{%d}" % width, commit), "supply the full Git commit")
    data = git(source, "cat-file", "commit", commit, limit=2 << 20)
    require(git_hash(algo, b"commit", data) == commit, "Git commit bytes differ from the pin")
    match = re.match(rb"tree ([0-9a-f]+)\n", data)
    require(match and len(match[1]) == width, "invalid Git commit tree")
    return algo, match[1].decode()


def manifest(source, tree, editable):
    listing = git(source, "ls-tree", "-r", "-t", "-z", "-l", tree)
    require(listing.endswith(b"\0"), "expected a nonempty Git tree")
    entries = {}
    total = 0
    for record in listing[:-1].split(b"\0"):
        header, name = record.split(b"\t", 1)
        path = repo_path(name)
        mode, kind, raw_oid, size_field = header.split()
        require(path not in entries and len(entries) < MAX_ENTRIES, "duplicate path or too many entries")
        require(re.fullmatch(b"[0-9a-f]{%d}" % len(tree), raw_oid), "invalid Git object id")
        if (mode, kind, size_field) == (b"040000", b"tree", b"-"):
            size = 0
        else:
            require(kind == b"blob" and mode in (b"100644", b"100755"), "early trees support regular files only")
            size = int(size_field)
            total += size
            require(0 <= size <= MAX_FILE and total <= MAX_BYTES, "tree exceeds the supported size")
        entries[path] = (mode, raw_oid.decode(), size)
    require(editable in entries and entries[editable][0] != b"040000" and entries[editable][2] <= MAX_EDIT,
            "choose an existing regular editable file of at most 1 MiB")
    return entries


def tree_id(entries, algo):
    children = {"": []}
    for key, (mode, oid) in entries.items():
        parent, _, name = key.rpartition("/")
        children.setdefault(parent, []).append((name.encode(), mode, oid))
        if mode == b"040000":
            children.setdefault(key, [])
    trees = {}
    for parent in sorted(children, key=len, reverse=True):
        payload = bytearray()
        for name, mode, oid in sorted(children[parent], key=lambda e: e[0] + (b"/" if e[1] == b"040000" else b"")):
            if mode == b"040000":
                oid = trees[(parent + "/" if parent else "") + name.decode()]
                mode = b"40000"
            payload.extend(mode + b" " + name + b"\0" + bytes.fromhex(oid))
        trees[parent] = git_hash(algo, b"tree", payload)
    return trees[""]


def materialize(source, dest, entries, tree, algo, editable):
    require(tree_id({k: (m, oid) for k, (m, oid, _) in entries.items()}, algo) == tree,
            "Git file listing differs from the pinned tree")
    with tempfile.TemporaryFile(dir=dest.parent) as names:
        for key, (mode, oid, size) in entries.items():
            if mode == b"040000":
                (dest / key).mkdir(mode=0o700)
            else:
                names.write(oid.encode() + b"\n")
        names.seek(0)
        argv, env = git_command(source, "cat-file", "--batch")
        with subprocess.Popen(argv, env=env, stdin=names, stdout=subprocess.PIPE) as p:
            try:
                for key, (mode, oid, size) in entries.items():
                    if mode == b"040000":
                        continue
                    header = p.stdout.readline(128)
                    require(header == f"{oid} blob {size}\n".encode(), "Git blob metadata differs from pinned tree")
                    data = p.stdout.read(size)
                    require(len(data) == size and p.stdout.read(1) == b"\n" and git_hash(algo, b"blob", data) == oid,
                            "Git blob data differs from pinned tree")
                    path = dest / key
                    with os.fdopen(os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "wb") as out:
                        out.write(data)
                    if mode == b"100755":
                        path.chmod(0o700)
                    if key == editable:
                        original = data
                require(p.stdout.read(1) == b"" and p.wait() == 0, "Git batch read failed")
            finally:
                if p.poll() is None:
                    p.kill()
    return original


def verify_lower(state, intent):
    """Recompute the complete Git identity before stopped-file capture."""
    check_lower_mount(state)
    verify_tree(state / "lower", intent)


def verify_view(state, intent, label):
    """Replacing the declared edit with its preimage must restore this worker's pinned tree."""
    verify_mount(state, label)
    original = (state / "tree-original").read_bytes()
    require(len(original) <= MAX_EDIT and hashlib.sha256(original).hexdigest() == intent["preimage_sha256"],
            "damaged original file")
    verify_tree(state / "workspaces" / label, intent, original)


def verify_tree(root, intent, original=None):
    algo = intent["git_revision"].split(":")[1]
    found = {}
    total = 0

    def visit(directory):
        nonlocal total
        for entry in os.scandir(directory):
            path = Path(entry.path)
            key = repo_path(os.fsencode(path.relative_to(root)))
            require(len(found) < MAX_ENTRIES, "too many files in workspace tree")
            if entry.is_dir(follow_symlinks=False):
                found[key] = (b"040000", None)
                visit(path)
            else:
                st = entry.stat(follow_symlinks=False)
                require(stat.S_ISREG(st.st_mode) and st.st_nlink == 1 and st.st_size <= MAX_FILE,
                        "unexpected file in workspace tree")
                if original is not None and key == intent["path"]:
                    require(st.st_size <= MAX_EDIT, "edited file exceeds 1 MiB")
                    data = original
                    mode = intent["mode"].encode()
                else:
                    data = path.read_bytes()
                    require(len(data) == st.st_size, "workspace tree changed while reading")
                    mode = b"100755" if st.st_mode & stat.S_IXUSR else b"100644"
                total += len(data)
                require(total <= MAX_BYTES, "workspace tree exceeds the supported size")
                found[key] = (mode, git_hash(algo, b"blob", data))
    visit(root)
    require(tree_id(found, algo) == intent["git_tree"], "workspace contents differ from the pinned Git tree")


def mount_info(path):
    target = os.fsencode(path)
    with open("/proc/self/mountinfo", "rb") as records:
        for line in records:
            head, tail = line.split(b" - ", 1)
            fields = head.split()
            if fields[4] == target:
                fstype, _, options = tail.decode().split()
                return set(fields[5].decode().split(",")), fstype, set(options.split(","))
    return None


def admin(*argv):
    subprocess.run(([] if os.geteuid() == 0 else ["sudo", "-n"]) + list(argv), check=True, timeout=30,
                   env={"PATH": os.defpath + ":/usr/sbin:/sbin", "LC_ALL": "C"}, stdin=subprocess.DEVNULL)


def check_lower_mount(state):
    info = mount_info(state / "lower")
    require(info and FLAGS | {"ro"} <= info[0] and os.path.samefile(state / "lower", state / "base"),
            "expected the read-only mount of the original lower tree")


def overlay_options(state, label):
    return {f"lowerdir={state / 'lower'}", f"upperdir={state / 'upper' / label}", f"workdir={state / 'work' / label}"}


def verify_mount(state, label):
    require(label in LABELS, "unknown task")
    check_lower_mount(state)
    info = mount_info(state / "workspaces" / label)
    require(info and FLAGS | {"rw"} <= info[0] and info[1] == "overlay" and overlay_options(state, label) <= info[2],
            "unexpected overlay mount for this task")


def mount_views(state, *, verify_saved=None):
    backing, lower = state / "base", state / "lower"
    if not mount_info(lower):
        require(not any(lower.iterdir()), "nonempty lower mountpoint")
        admin("mount", "--bind", backing, lower)
    require(os.path.samefile(backing, lower), "another mount owns the lower path")
    if not FLAGS | {"ro"} <= mount_info(lower)[0]:
        admin("mount", "-o", "remount,bind,ro,nodev,nosuid,noexec", lower)
    check_lower_mount(state)
    if verify_saved is not None:
        verify_lower(state, verify_saved)
    for label in LABELS:
        view = state / "workspaces" / label
        if not mount_info(view):
            require(not any(view.iterdir()), "nonempty workspace mountpoint")
            options = ",".join(sorted(overlay_options(state, label) | FLAGS))
            admin("mount", "-t", "overlay", "-o", options, "overlay", view)
        verify_mount(state, label)


def detach(state):
    for label in reversed(LABELS):
        view = state / "workspaces" / label
        if mount_info(view):
            verify_mount(state, label)
            admin("umount", view)
        # The kernel may leave this empty, mode-000 directory after umount.
        residual = state / "work" / label / "work"
        if residual.exists():
            residual.rmdir()
    lower = state / "lower"
    if mount_info(lower):
        require(os.path.samefile(state / "base", lower), "another mount owns the lower path")
        admin("umount", lower)
    return {"detached": True}


def syncdir(path):
    fd = os.open(path, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        os.fsync(fd)
    finally:
        os.close(fd)


def save(path, content):
    with os.fdopen(os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "wb") as f:
        f.write(content)
        f.flush()
        os.fsync(f.fileno())


def check_state_path(state):
    # mountinfo and OverlayFS option syntax give spaces, commas, colons and backslashes special meanings.
    require(state.is_absolute() and str(state) == os.path.realpath(state) and
            re.fullmatch(r"/[A-Za-z0-9._/+-]+", str(state)), "use a canonical private path without mount escapes")
    st = state.parent.stat()
    require(st.st_uid == os.geteuid() and stat.S_ISDIR(st.st_mode) and not st.st_mode & 0o077,
            "state parent must be a private directory owned by the controller")


@contextlib.contextmanager
def locked(path, flags):
    fd = os.open(path, flags | os.O_NOFOLLOW)
    try:
        fcntl.flock(fd, fcntl.LOCK_EX)
        yield
    finally:
        os.close(fd)


def prepare(args):
    state, source = args.state, args.source
    require(args.epoch > 0 and args.tenant and str(uuid.UUID(args.repository)) == args.repository,
            "invalid repository scope or epoch")
    path = repo_path(args.path.encode())
    algo, tree = commit_tree(source, args.git_commit)
    selection = dict(version=3, tenant=args.tenant, repository=args.repository, epoch=args.epoch,
                     git_revision=f"git:{algo}:{args.git_commit}", git_tree=tree, path=path)
    fresh = False
    with contextlib.ExitStack() as stack:
        if not state.exists():
            tmp = Path(stack.enter_context(tempfile.TemporaryDirectory(prefix=".th-early-tree-", dir=state.parent)))
            stage = tmp / "pair"
            stage.mkdir(mode=0o700)
            for name in ("base", "lower", "workspaces", "upper", "work"):
                (stage / name).mkdir(mode=0o700)
            for label in LABELS:
                for name in ("workspaces", "upper", "work"):
                    (stage / name / label).mkdir(mode=0o700)
            entries = manifest(source, tree, path)
            original = materialize(source, stage / "base", entries, tree, algo, path)
            tasks = {label: {key: str(uuid.uuid4()) for key in ("workspace", "run", "upload", "changeset")} for label in LABELS}
            intent = dict(selection, mode=entries[path][0].decode(), preimage_sha256=hashlib.sha256(original).hexdigest(), tasks=tasks)
            save(stage / "tree-original", original)
            save(stage / "intent.json", json.dumps(intent, sort_keys=True).encode()+b"\n")
            save(stage / "lock", b"")
            syncdir(stage)
            with locked(state.parent, os.O_RDONLY | os.O_DIRECTORY):
                if not state.exists():
                    stage.rename(state)
                    fresh = True
                syncdir(state.parent)
    with locked(state / "lock", os.O_RDWR):
        intent = json.loads((state / "intent.json").read_bytes())
        require(all(intent.get(k) == v for k, v in selection.items()), "this pair belongs to another request")
        tasks = intent["tasks"]
        ids = []
        require(set(tasks) == set(LABELS), "damaged task identities")
        for task in tasks.values():
            require(set(task) == {"workspace", "run", "upload", "changeset"}, "damaged task identities")
            for value in task.values():
                require(isinstance(value, str) and str(uuid.UUID(value)) == value and uuid.UUID(value).int,
                        "damaged task identity")
                ids.append(value)
        require(len(set(ids)) == len(ids), "duplicate task identity")
        require(not (state / "captured").exists(), "already captured; resume submission")
        require(hashlib.sha256((state / "tree-original").read_bytes()).hexdigest() == intent["preimage_sha256"],
                "damaged original file")
        mount_views(state, verify_saved=None if fresh else intent)
    return {"git_revision": selection["git_revision"],
            "changesets": {k: tasks[k]["changeset"] for k in LABELS},
            "workspaces": {k: str(state / "workspaces" / k) for k in LABELS}}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    actions = parser.add_subparsers(dest="action", required=True)
    prep = actions.add_parser("prepare")
    for key in ("git-commit", "path", "tenant", "repository"):
        prep.add_argument("--" + key, required=True)
    prep.add_argument("--source", type=Path, required=True)
    prep.add_argument("--epoch", type=int, required=True)
    for cmd in (prep, actions.add_parser("detach")):
        cmd.add_argument("--state", type=Path, required=True)
    args = parser.parse_args()
    require(sys.platform == "linux", "early full-tree workspaces require Linux OverlayFS")
    os.umask(0o077)
    check_state_path(args.state)
    if args.action == "prepare":
        result = prepare(args)
    else:
        with locked(args.state / "lock", os.O_RDWR):
            require(json.loads((args.state / "intent.json").read_bytes())["version"] == 3, "not an early full-tree pair")
            result = detach(args.state)
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, KeyError, subprocess.SubprocessError) as error:
        raise SystemExit(str(error))
