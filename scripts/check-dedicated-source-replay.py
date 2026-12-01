#!/usr/bin/env python3
"""Exercise an interrupted dedicated-volume import in a disposable Linux job."""

import argparse
from contextlib import contextmanager
import fcntl
import hashlib
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import tempfile
import time
import uuid

from ci.recovery_host import Service, TENANT, git, graph, run


@contextmanager
def serving(service, mount, owner, trace=None):
    command = [service.binary, "serve", "--config", service.config, "--dedicated-source-mount", mount]
    if trace is not None:
        command = ["/usr/bin/strace", "-f", "-o", trace, "-e", "trace=syncfs",
                   "-e", "inject=syncfs:error=EIO:when=2", *command]
    proc = subprocess.Popen(command, env=service.env, start_new_session=True,
                            stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL)
    try:
        for _ in range(150):
            if proc.poll() is not None:
                raise RuntimeError("dedicated source service exited during startup")
            if service.socket.is_socket() and run(service.binary, "client", "--socket", service.socket,
                                                  "--credential-file", owner, "repository-info",
                                                  check=False, env=service.env).returncode == 0:
                break
            time.sleep(.1)
        else:
            raise RuntimeError("dedicated source service did not become ready")
        yield
    finally:
        # Kill the actual server and its optional tracer as one process group.
        if proc.poll() is None:
            os.killpg(proc.pid, signal.SIGKILL)
        proc.wait(timeout=10)
        # A dead tracer can be reaped just before its tracee. Wait for the
        # old service's exclusive mount lock before touching the fixture.
        fd = os.open(mount, os.O_RDONLY | os.O_DIRECTORY)
        try:
            for _ in range(100):
                try:
                    fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
                    break
                except BlockingIOError:
                    time.sleep(.05)
            else:
                raise RuntimeError("stopped service still holds the source mount")
        finally:
            os.close(fd)


def verify(binary, mount, database_url_file, pg_container, root):
    service = Service(binary, root, str(uuid.uuid4()))
    service.value("init", "--directory", root / "state", "--database-url-file", database_url_file)
    config = json.loads(service.config.read_text())
    store = mount / "objects"
    store.mkdir(mode=0o700)
    config["storage"]["root"] = str(store)
    service.config.write_text(json.dumps(config))
    service.socket = Path(config["socket"])
    service.admin("migrate")
    service.admin("repository-create", *service.scope, "--authority", "standalone")
    owner, _ = service.credential("operator", "human", ["read", "repository.write"], ttl=240)

    def sql(query):
        return run("docker", "exec", pg_container, "psql", "-XAtq", "-v", "ON_ERROR_STOP=1",
                   "-U", "treeharbor_test", "-d", "treeharbor_test", "-c", query).stdout.decode().strip()

    repo = root / "fixture"
    repo.mkdir()
    git(repo, "init", "-b", "main")
    for i in range(136):
        (repo / f"part-{i:03}.txt").write_text(f"part {i}\n")
    git(repo, "add", ".")
    git(repo, "commit", "-m", "Keep each fixture blob distinct")
    (repo / "part-024.txt").write_text("revised\n")
    git(repo, "commit", "-am", "Revise one file")
    expected = graph(repo, path="part-024.txt")
    assert expected["commits"] == 2
    bundle, pack, journal = root / "input.bundle", root / "input", root / "journal.json"
    git(repo, "bundle", "create", bundle, "refs/heads/main")
    run(binary, "git-import", "--packed", "--bundle", bundle, "--commit", "git:sha1:" + expected["head"],
        "--output", pack)
    original_ids = set(json.loads((pack / "manifest.json").read_text())["objects"])
    assert len(original_ids) >= 136
    fence = ("--authority", "standalone", "--epoch", "1")
    args = [binary, "client", "--socket", service.socket, "--credential-file", owner, "source-import",
            *fence, "--pack", pack, "--state", journal]

    def refused():
        result = run(*args, check=False, env=service.env)
        assert result.returncode != 0 and json.loads(result.stdout)["error"]["code"] == "storage_error"
        assert sql("SELECT count(*) FROM th_bases") == "0"

    trace = root / "syncfs.trace"
    with serving(service, mount, owner, trace):
        refused()
        lines = trace.read_text().splitlines()
        assert any("syncfs(" in line and "= 0" in line for line in lines)
        assert any("syncfs(" in line and "EIO" in line and "INJECTED" in line for line in lines)
        upload = uuid.UUID(json.loads(journal.read_text())["upload"])
        where = f"upload='{upload}' AND kind=1"
        previously_complete = sql(f"SELECT count(*) FROM th_source_upload_items WHERE {where} AND complete")
        pending = int(sql(f"SELECT count(*) FROM th_source_upload_items WHERE {where} AND NOT complete"))
        assert pending >= 2
        generation, digest = sql(f"SELECT generation,encode(digest,'hex') FROM th_source_upload_items "
                                 f"WHERE {where} AND NOT complete ORDER BY digest LIMIT 1").split("|")
        refused()  # The failed shared writeback cursor cannot acknowledge a retry.

    target = store / "managed-v1" / str(int(generation)) / "objects" / TENANT / digest[:2] / digest[2:]
    good = target.read_bytes()
    assert hashlib.sha256(good).hexdigest() == digest
    damaged = b"corrupt synthetic object\n"
    target.write_bytes(damaged)
    with serving(service, mount, owner):
        refused()
        assert target.read_bytes() == damaged
        assert sql(f"SELECT count(*) FROM th_source_upload_items WHERE {where} AND complete") == previously_complete

    # Repair this known synthetic frame offline after proving no-clobber.
    with target.open("wb") as file:
        file.write(good)
        file.flush()
        os.fsync(file.fileno())
    with serving(service, mount, owner):
        accepted = json.loads(run(*args, env=service.env).stdout)["result"]
        assert accepted["state"] == "completed" and accepted["upload"] == str(upload)
    with serving(service, mount, owner):
        assert json.loads(run(*args, env=service.env).stdout)["result"] == accepted
        shutil.rmtree(repo)
        shutil.rmtree(pack)
        bundle.unlink()
        output = root / "from-service"
        service.client(owner, "source-export", *fence, "--revision", accepted["revision"], "--output", output)
        assert set(json.loads((output / "manifest.json").read_text())["objects"]) == original_ids
        assert service.git_graph(output, path="part-024.txt") == expected

    return {"native_frames_checked": len(original_ids), "git_commits": expected["commits"],
            "git_objects": expected["objects"], "git_head": expected["head"],
            "unacknowledged_blobs_after_failed_name_barrier": pending,
            "same_receipt_after_restart": True, "corrupt_object_preserved": True,
            "git_graph_restored_after_removing_inputs": True}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--mount", type=Path, required=True)
    parser.add_argument("--database-url-file", type=Path, required=True)
    parser.add_argument("--pg-container", required=True)
    args = parser.parse_args()
    assert args.mount.is_mount() and args.binary.is_file() and os.getuid() != 0
    os.umask(0o077)
    with tempfile.TemporaryDirectory(prefix="th-replay-", dir="/tmp") as tmp:
        print(json.dumps(verify(args.binary.resolve(), args.mount.resolve(),
                                args.database_url_file.resolve(), args.pg_container, Path(tmp)), indent=2))
