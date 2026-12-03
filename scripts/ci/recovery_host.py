"""Signed-package helpers for the disposable Connected recovery hosts."""
from contextlib import contextmanager
import hashlib
import json
from pathlib import Path
import subprocess
import time
import uuid

from ci.recovery_sources import PINNED_PULLS, revisions

TENANT = "recovery-ci"
SOURCE = "limit.txt"
FENCE = ("--authority", "connected", "--epoch", "1")
PUBLIC_FILE = "treeharbor-repeat-pair.txt"


def uid():
    return str(uuid.uuid4())


def run(*args, check=True, env=None, timeout=60):
    p = subprocess.run(args, capture_output=True, timeout=timeout, env=env)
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

    def value(self, *args, timeout=60):
        return json.loads(run(self.binary, *args, env=self.env, timeout=timeout).stdout)

    def admin(self, *args):
        return self.value("admin", "--config", self.config, *args)

    def client(self, actor, *args):
        return self.value("client", "--socket", self.socket, "--credential-file", actor, *args)

    def request(self, actor, action, **fields):
        query = {"action": action, "epoch": 1, **fields}
        if action != "pull_status":
            query["key"] = uid()
        return self.github(actor, query)

    def github(self, actor, query):
        path = self.root / (uid() + ".json")
        write(path, query)
        return self.client(actor, "github", "--request", path)["result"]

    def projection_command(self, actor, action, projection, *args):
        return self.value("github", action, "--socket", self.socket, "--credential-file", actor,
                          "--projection", projection, "--epoch", "1", *args)

    def credential(self, name, kind, permissions, ttl=300, *, existing=False):
        if not existing:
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
            yield proc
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
