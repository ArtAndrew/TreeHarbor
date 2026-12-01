#!/usr/bin/env python3
"""Transfer a generated Connected backup between two disposable Linux runners."""
import argparse
from contextlib import contextmanager
import hashlib
import json
import os
from pathlib import Path
import platform
import struct
import subprocess
import tempfile
import time
import uuid

from ci.recovery_sources import PINNED_PULLS, revisions

TENANT = "recovery-ci"
SOURCE = "limit.txt"
BASE = b"limit=10\n"
EDITS = (b"limit=20\n", b"limit=30\n")
FENCE = ("--authority", "connected", "--epoch", "1")
PUBLIC_FILE = "treeharbor-repeat-pair.txt"


def uid():
    return str(uuid.uuid4())


def run(*args, check=True, env=None):
    p = subprocess.run(args, capture_output=True, timeout=60, env=env)
    if check and p.returncode:
        raise RuntimeError(f"{Path(args[0]).name} {args[1]} exited {p.returncode}: "
                           f"{(p.stderr or p.stdout)[:800].decode(errors='replace')}")
    return p


def write(path, data):
    with path.open("x") as stream:
        json.dump(data, stream)


def git(directory, *args):
    return run("git", "-c", "core.hooksPath=/dev/null", "-c", "user.name=CI fixture",
               "-c", "user.email=ci@example.invalid", "-C", directory, *args).stdout


def graph(directory, revision="refs/heads/main", path=SOURCE):
    head = git(directory, "rev-parse", revision).decode().strip()
    git(directory, "fsck", "--full", "--strict")
    history = sorted(git(directory, "rev-list", "--parents", head).splitlines(keepends=True))
    objects = sorted(git(directory, "rev-list", "--objects", "--no-object-names", head).splitlines(keepends=True))
    result = {"head": head, "tree": git(directory, "rev-parse", head + "^{tree}").decode().strip(),
              "parent": git(directory, "show", "-s", "--format=%P", head).decode().strip(),
              "history_sha256": hashlib.sha256(b"".join(history)).hexdigest(), "commits": len(history),
              "objects_sha256": hashlib.sha256(b"".join(objects)).hexdigest(), "objects": len(objects)}
    if path is not None:
        result["file_sha256"] = hashlib.sha256(git(directory, "show", head + ":" + path)).hexdigest()
    return result


class Service:
    def __init__(self, binary, root, repository):
        self.binary = binary
        self.root = root
        self.repository = repository
        self.config = root / "state/service.json"
        self.scope = ("--tenant", TENANT, "--repository", repository)
        self.env = {"PATH": "/no-programs", "LANG": "C"}

    def value(self, *args):
        return json.loads(run(self.binary, *args, env=self.env).stdout)

    def admin(self, *args):
        return self.value("admin", "--config", self.config, *args)

    def client(self, actor, *args):
        return self.value("client", "--socket", self.socket, "--credential-file", actor, *args)

    def request(self, actor, action, **fields):
        path = self.root / (uid() + ".json")
        query = {"action": action, "epoch": 1, **fields}
        if action != "pull_status":
            query["key"] = uid()
        write(path, query)
        return self.client(actor, "github", "--request", path)["result"]

    def projection_command(self, actor, action, projection, *args):
        return self.value("github", action, "--socket", self.socket, "--credential-file", actor,
                          "--projection", projection, "--epoch", "1", *args)

    def credential(self, name, kind, permissions, ttl=300):
        self.admin("principal-create", "--tenant", TENANT, "--principal", name, "--kind", kind)
        grants = [arg for permission in permissions for arg in ("--permission", permission)]
        self.admin("access-set", *self.scope, "--principal", name, *grants)
        path = self.root / (name + ".json")
        token = self.admin("token-issue", *self.scope, "--principal", name, *grants,
                           "--ttl-seconds", str(ttl), "--output", path)
        return path, token["token_id"]

    @contextmanager
    def serving(self, reader):
        self.socket = Path(json.loads(self.config.read_bytes())["socket"])
        proc = subprocess.Popen([self.binary, "serve", "--config", self.config], env=self.env,
                                stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL)
        try:
            for _ in range(100):
                if proc.poll() is not None:
                    raise RuntimeError("service exited before opening its socket")
                if self.socket.is_socket():
                    if run(self.binary, "client", "--socket", self.socket, "--credential-file", reader,
                           "repository-info", check=False, env=self.env).returncode == 0:
                        break
                time.sleep(0.1)
            else:
                raise RuntimeError("service did not become ready")
            yield
        finally:
            if proc.poll() is None:
                proc.terminate()
                proc.wait(timeout=10)

    def git_graph(self, pack, path=SOURCE):
        directory = self.root / uid()
        exported = self.root / uid()
        run(self.binary, "git-export", "--pack", pack, "--git", "/usr/bin/git", "--output", exported)
        git(self.root, "clone", "--quiet", "--bare", exported / "history.bundle", directory)
        return graph(directory, path=path)


def submit(s, agent, run_id, contents):
    upload, changeset = uid(), uid()
    s.client(agent, "change-begin", "--key", uid(), *FENCE, "--upload", upload, "--run", run_id, "--generation", "1")
    file = s.root / uid()
    file.write_bytes(contents)
    new = s.client(agent, "change-put", "--upload", upload, "--file", file)["result"]["object"]
    old = hashlib.sha256(b"treeharbor\0" + struct.pack(">HBQ", 1, 1, len(BASE)) + BASE).hexdigest()
    operations = s.root / uid()
    write(operations, [{"path_hex": SOURCE.encode().hex(), "expected": {"mode": 33188, "object": "sha256:" + old},
                        "replacement": {"mode": 33188, "object": new}}])
    accepted = s.client(agent, "change-submit", "--key", uid(), *FENCE, "--upload", upload,
                        "--changeset", changeset, "--operations", operations)["result"]
    closed = s.client(agent, "api-run-close", "--key", uid(), *FENCE, "--run", run_id, "--generation", "1")["result"]
    assert closed["state"] == "deleted" and accepted["run_origin"] == "external_api"
    return changeset, accepted["result_snapshot"]


def record_pull(s, owner, bridge, binding, changeset, snapshot, parent, contents, number):
    projection, publication, pull = uid(), uid(), uid()
    title = f"Change limit for task {number}"
    s.request(owner, "projection_request", binding=binding, projection=projection,
              specification={"changeset": changeset, "version": 1, "title": title, "ttl_seconds": 600})
    ready = s.projection_command(owner, "prepare", projection, "--key", uid())["result"]
    assert ready["snapshot"] == snapshot
    pack = s.root / uid()
    s.projection_command(bridge, "export", projection, "--output", pack)
    expected = s.git_graph(pack)
    assert expected["parent"] == parent and expected["commits"] == 3
    assert expected["file_sha256"] == hashlib.sha256(contents).hexdigest()
    head = "git:sha1:" + expected["head"]
    spec = {"projection": projection, "expected_head": None, "ttl_seconds": 600}
    published = s.request(owner, "publication_request", publication=publication, specification=spec)
    branch = published["branch_id"]
    mapping = {"branch_id": branch, "native_revision": ready["revision"], "git_revision": head}
    s.request(bridge, "publication_prepare", publication=publication, mapping=mapping)
    attempt = uid()
    s.request(bridge, "publication_begin", publication=publication, attempt=attempt)
    # These are explicit provider fixtures. All source and Git objects are real.
    report = {"attempt": attempt, "binding": binding, "branch_id": branch, "native_revision": ready["revision"],
              "prepared_git": head, "remote_revision": head, "outcome": "observed",
              "observed_at_unix_ms": time.time_ns() // 1_000_000, "token_revoked": True}
    assert s.request(bridge, "publication_report", publication=publication, report=report)["state"] == "observed"
    requested = s.request(owner, "pull_request", pull=pull, specification={"publication": publication, "base": "main",
                          "title": title, "body": "Generated recovery fixture", "draft": True, "previous": None,
                          "ttl_seconds": 600})
    target = requested["target"]
    attempt = uid()
    s.request(bridge, "pull_begin", pull=pull, attempt=attempt)
    observed = {"identity": {"number": number, "node_id": f"PR_fixture_{number}"}, "head_repository": 11,
                "base_repository": 11, "head_ref": "treeharbor/" + uuid.UUID(branch).hex, "base_ref": "main",
                "head_revision": head, "base_revision": "git:sha1:" + parent, "title": target["title"],
                "body": target["body"], "draft": target["draft"], "state": "open", "merged": False}
    report = {"attempt": attempt, "binding": binding, "git_revision": head, "pull": observed,
              "observed_at_unix_ms": time.time_ns() // 1_000_000, "token_revoked": True}
    assert s.request(bridge, "pull_report", pull=pull, report=report)["state"] == "observed"
    return {"pull": pull, "native": ready["revision"], "snapshot": snapshot, "git": expected}


def import_public_sources(s, owner, bundle, inventory):
    repository = s.root / "public.git"
    git(s.root, "clone", "--bare", bundle, repository)
    sources = {}
    for head in revisions(inventory):
        pinned = head in PINNED_PULLS.values()
        expected = graph(repository, "refs/heads/oid-" + head, PUBLIC_FILE if pinned else None)
        assert expected["head"] == head
        if pinned:
            assert expected["commits"] == 10
        pack = s.root / uid()
        run(s.binary, "git-import", "--bundle", bundle, "--commit", "git:sha1:" + head, "--output", pack)
        imported = s.client(owner, "source-import", *FENCE, "--pack", pack, "--state", s.root / uid())["result"]
        sources[head] = {"revision": imported["revision"], "git": expected}
    return sources


def create(s, connection, pg_dump, transfer, public_bundle, inventory):
    s.value("init", "--directory", s.root / "state", "--database-url-file", connection, "--backend", "recovery-ci")
    s.admin("migrate")
    s.admin("repository-create", *s.scope, "--authority", "connected")
    owner, owner_id = s.credential("owner", "human", ["read", "workspace.write", "repository.write"])
    bridge, bridge_id = s.credential("bridge", "bridge", ["host.read", "host.publish"])
    agents = [s.credential(f"agent-{i}", "agent", ["workspace.write", "change.write"]) for i in range(2)]
    repo = s.root / "git"
    repo.mkdir()
    git(repo, "init", "--quiet", "--template=", "-b", "main")
    (repo / "README").write_bytes(b"Connected recovery fixture\n")
    git(repo, "add", "README")
    git(repo, "commit", "--quiet", "-m", "Start fixture")
    (repo / SOURCE).write_bytes(BASE)
    git(repo, "add", SOURCE)
    git(repo, "commit", "--quiet", "-m", "Set an initial limit")
    parent = git(repo, "rev-parse", "HEAD").decode().strip()
    bundle, base_pack = s.root / "base.bundle", s.root / "base-pack"
    git(repo, "bundle", "create", bundle, "refs/heads/main")
    run(s.binary, "git-import", "--bundle", bundle, "--commit", "git:sha1:" + parent, "--output", base_pack)
    binding = uid()
    with s.serving(owner):
        base = s.client(owner, "source-import", *FENCE, "--pack", base_pack, "--state", s.root / "import.json")["result"]["revision"]
        profile = s.client(owner, "profile-put", "--key", uid(), *FENCE, "--full")["result"]["profile_digest"]
        s.request(owner, "bind", binding=binding, specification={"version": 1, "app_id": 7,
                  "client_id": "Iv1_public_test", "bridge": "bridge", "upstream": {"installation_id": 9,
                  "repository_id": 11, "owner_id": 13, "owner": "example-org", "name": "demo"}})
        runs = [uid(), uid()]
        for (agent, _), run_id in zip(agents, runs, strict=True):
            s.client(agent, "api-run-create", "--key", uid(), *FENCE, "--workspace", uid(),
                     "--run", run_id, "--agent", "recovery-fixture", "--task", "edit-limit",
                     "--base", base, "--profile-digest", profile)
        pulls = []
        for i, contents in enumerate(EDITS):
            change, snapshot = submit(s, agents[i][0], runs[i], contents)
            pulls.append(record_pull(s, owner, bridge, binding, change, snapshot, parent, contents, i + 1))
        public = import_public_sources(s, owner, public_bundle, inventory)
    for token_id in [owner_id, bridge_id, *(entry[1] for entry in agents)]:
        s.admin("token-revoke", *s.scope, "--token-id", token_id)
    backup = transfer / "backup"
    journal = s.root / "journal"
    journal.mkdir()
    write(journal / "pulls.json", {"pulls": [pull["pull"] for pull in pulls]})
    backup_receipt = s.value("backup", "create", "--config", s.config, "--output", backup, "--pg-dump", pg_dump,
                             "--state", journal, "--writers-stopped")
    digest = backup_receipt["manifest_sha256"]
    assert s.value("backup", "verify", "--backup", backup, "--manifest-sha256", digest) == backup_receipt
    write(transfer / "expected.json", {"repository": s.repository, "manifest": digest, "base": base,
          "base_git": parent, "pulls": pulls, "public_sources": public, "public_inventory": inventory,
          "architecture": platform.machine(),
          "package": run(s.binary, "--version").stdout.decode().strip(),
          "binary_sha256": hashlib.sha256(s.binary.read_bytes()).hexdigest(),
          "boot_id": Path("/proc/sys/kernel/random/boot_id").read_text().strip()})
    print("Created and verified a cold backup with two distinct edits to limit.txt.")


def restore(s, previous, connection, pg_restore, transfer, receipt_file):
    expected = json.loads((transfer / "expected.json").read_bytes())
    assert expected["architecture"] != platform.machine()
    assert expected["boot_id"] != Path("/proc/sys/kernel/random/boot_id").read_text().strip()
    backup, digest, stage = transfer / "backup", expected["manifest"], s.root / "stage"
    s.value("backup", "verify", "--backup", backup, "--manifest-sha256", digest)
    s.value("backup", "restore-stage", "--backup", backup, "--manifest-sha256", digest, "--directory", stage,
            "--database-url-file", connection, "--pg-restore", pg_restore, "--isolated-target")
    s.value("backup", "restore-quarantine", "--stage", stage, "--manifest-sha256", digest, "--writers-stopped")
    result = s.value("backup", "restore-configure", "--stage", stage, "--manifest-sha256", digest,
                     "--writers-stopped", "--old-infrastructure-fenced")
    assert not any(result[k] for k in ("credentials_issued", "service_started", "github_reconciled"))
    s.config = Path(result["config"])
    journal = stage / "backup/private-state/00/pulls.json"
    assert json.loads(journal.read_bytes())["pulls"] == [p["pull"] for p in expected["pulls"]]
    new_binary = s.binary
    began = time.monotonic()
    reader, token_id = s.credential("recovery-reader", "human", ["read"], ttl=180)
    try:
        for pull in expected["pulls"]:
            with s.serving(reader):
                assert s.client(reader, "repository-info")["result"]["github_reconciliation_required"]
                receipt = s.request(reader, "pull_status", pull=pull["pull"])
                assert receipt["state"] == "observed" and receipt["native_revision"] == pull["native"]
                assert receipt["target"]["git_revision"] == "git:sha1:" + pull["git"]["head"]
                pack = s.root / uid()
                args = ("source-export", *FENCE, "--retained-pull", pull["pull"], "--revision", pull["native"], "--output", pack)
                assert s.client(reader, *args)["snapshot"] == pull["snapshot"]
                manifest = (pack / "manifest.json").read_bytes()
                duplicate = run(s.binary, "client", "--socket", s.socket, "--credential-file", reader, *args,
                                env=s.env, check=False)
                assert duplicate.returncode and manifest == (pack / "manifest.json").read_bytes()
                assert s.git_graph(pack) == pull["git"]
        inventory = expected["public_inventory"]
        roots = revisions(inventory)
        assert roots == sorted(expected["public_sources"])
        public_graphs = {}
        with s.serving(reader):
            assert s.client(reader, "repository-info")["result"]["github_reconciliation_required"]
            for head in roots:
                public = expected["public_sources"][head]
                public_pack = s.root / uid()
                s.client(reader, "source-export", *FENCE, "--revision", public["revision"], "--output", public_pack)
                recovered = s.git_graph(public_pack, PUBLIC_FILE if head in PINNED_PULLS.values() else None)
                assert recovered == public["git"] and recovered["head"] == head, head
                public_graphs[head] = recovered
        # A previous-version service can reopen the upgraded database and export its original base.
        s.binary = previous
        with s.serving(reader):
            for pull in expected["pulls"]:
                assert s.request(reader, "pull_status", pull=pull["pull"])["native_revision"] == pull["native"]
            pack = s.root / "rollback-pack"
            s.client(reader, "source-export", *FENCE, "--revision", expected["base"], "--output", pack)
            assert s.git_graph(pack)["head"] == expected["base_git"]
    finally:
        s.admin("token-revoke", *s.scope, "--token-id", token_id)
        reader.unlink()
    elapsed = time.monotonic() - began
    assert elapsed < 180
    public_results = [{"number": number, **public_graphs[head]} for number, head in PINNED_PULLS.items()]
    write(receipt_file.with_name("public-source-coverage.json"), {"inventory": inventory, "graphs": public_graphs,
          "pinned_pulls": PINNED_PULLS, "backup_manifest": digest})
    write(receipt_file, {"source_arch": expected["architecture"], "target_arch": platform.machine(),
          "source_package": expected["package"], "source_binary_sha256": expected["binary_sha256"],
          "previous_package": run(previous, "--version").stdout.decode().strip(),
          "package": run(new_binary, "--version").stdout.decode().strip(),
          "binary_sha256": hashlib.sha256(new_binary.read_bytes()).hexdigest(),
          "backup_manifest": digest, "git_graphs": [p["git"] for p in expected["pulls"]], "public_heads": public_results,
          "public_source_revisions": len(public_graphs),
          "reader_seconds": round(elapsed, 3), "reader_revoked": True, "external_github": False,
          "service_restarted": True, "rollback_base_git": expected["base_git"]})
    print("Verified both complete Git histories after restart, refused overwrite, reopened with the previous release, and revoked the reader.")


def upgrade(s, previous, connection, receipt_file):
    """Exercise a populated Standalone database with the same pair of signed packages."""
    candidate, s.binary = s.binary, previous
    version = run(candidate, "--version").stdout.decode().strip()
    before = run(previous, "--version").stdout.decode().strip()
    s.value("init", "--directory", s.root / "state", "--database-url-file", connection, "--backend", "upgrade-ci")
    s.admin("migrate")
    s.admin("repository-create", *s.scope, "--authority", "standalone")
    s.admin("principal-create", "--tenant", TENANT, "--principal", "validator", "--kind", "validator")
    owner, token_id = s.credential("owner", "human", ["read", "repository.write", "policy.write"])
    standalone = ("--authority", "standalone", "--epoch", "1")

    def native(action, **fields):
        path = s.root / uid()
        write(path, {"action": action, **fields})
        return s.client(owner, "native", "--request", path)["result"]

    repo = s.root / "source"
    repo.mkdir()
    git(repo, "init", "--quiet", "--template=", "-b", "main")

    def input_pack(contents, packed=False):
        (repo / SOURCE).write_bytes(contents)
        git(repo, "add", SOURCE)
        git(repo, "commit", "--quiet", "-m", "Set a limit")
        git_head = git(repo, "rev-parse", "HEAD").decode().strip()
        bundle, pack = s.root / uid(), s.root / uid()
        git(repo, "bundle", "create", bundle, "refs/heads/main")
        flags = ["--packed"] if packed else []
        run(s.binary, "git-import", *flags, "--bundle", bundle, "--commit", "git:sha1:" + git_head, "--output", pack)
        return pack, graph(repo)

    try:
        with s.serving(owner):
            pack, base_graph = input_pack(BASE)
            s.binary = candidate
            base = s.client(owner, "source-import", *standalone, "--pack", pack, "--state", s.root / uid())["result"]["revision"]
            s.binary = previous
            ident = "sha256:" + hashlib.sha256(BASE).hexdigest()
            policy = native("policy_put", key=uid(), epoch=1, policy={"version": 1, "checks": [{"name": "fixture",
                            "definition": ident, "environment": ident, "toolchain": ident, "dependencies": ident,
                            "validators": ["validator"]}], "reviewers": ["owner"], "approvals": 1})
            native("ref_create", key=uid(), epoch=1, name="main", head=base, policy=policy["policy"])
            refs = native("ref_snapshot")
        s.binary = candidate
        s.value("doctor", "--config", s.config)
        with s.serving(owner):
            assert native("ref_snapshot") == refs
            out = s.root / uid()
            s.client(owner, "source-export", *standalone, "--revision", base, "--output", out)
            assert s.git_graph(out) == base_graph
            next_pack, changed = input_pack(EDITS[0], packed=True)
            assert json.loads((next_pack / "manifest.json").read_bytes())["version"] == 4
            new = s.client(owner, "source-import", *standalone, "--pack", next_pack, "--state", s.root / uid())["result"]["revision"]
            assert new != base
        s.binary = previous
        with s.serving(owner):
            assert native("ref_snapshot") == refs
            assert s.git_graph(next_pack) == changed
            out = s.root / uid()
            s.client(owner, "source-export", *standalone, "--revision", new, "--output", out)
            assert s.git_graph(out) == changed
    finally:
        s.admin("token-revoke", *s.scope, "--token-id", token_id)
        owner.unlink()
    write(receipt_file, {"from": before, "to": version, "binary_sha256": hashlib.sha256(candidate.read_bytes()).hexdigest(),
          "base_git": base_graph["head"], "new_git": changed["head"], "stable_refs": True, "old_server_new_client": True,
          "new_revision_after_rollback": True, "old_reader_v4": True, "credential_revoked": True})
    print("Verified mixed-version import, protected refs, and strict Git export of a new revision after rollback.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("phase", choices=("create", "restore", "upgrade"))
    parser.add_argument("transfer", type=Path, nargs="?")
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--previous", type=Path)
    parser.add_argument("--database-url-file", required=True, type=Path)
    parser.add_argument("--pg-tool", required=True, type=Path)
    parser.add_argument("--receipt", type=Path)
    parser.add_argument("--public-bundle", type=Path)
    parser.add_argument("--public-inventory", type=Path)
    args = parser.parse_args()
    if args.phase != "upgrade" and args.transfer is None:
        parser.error("create and restore require a handoff directory")
    if args.phase == "create" and (args.public_bundle is None or args.public_inventory is None):
        parser.error("create requires the public Git bundle and its source inventory")
    if args.phase != "create" and (args.previous is None or args.receipt is None):
        parser.error("restore and upgrade require --previous and --receipt")
    os.umask(0o077)
    with tempfile.TemporaryDirectory(prefix="thdr-", dir="/tmp") as work:
        repository = json.loads((args.transfer / "expected.json").read_bytes())["repository"] if args.phase == "restore" else uid()
        service = Service(args.binary.resolve(strict=True), Path(work), repository)
        if args.phase == "create":
            create(service, args.database_url_file, args.pg_tool, args.transfer, args.public_bundle,
                   json.loads(args.public_inventory.read_bytes()))
        elif args.phase == "restore":
            restore(service, args.previous.resolve(strict=True), args.database_url_file, args.pg_tool, args.transfer, args.receipt)
        else:
            upgrade(service, args.previous.resolve(strict=True), args.database_url_file, args.receipt)


if __name__ == "__main__":
    main()
