#!/usr/bin/env python3
"""Measure a fresh local source import on a disposable Linux host with a known Git mirror."""

import argparse
import asyncio
import json
import os
from pathlib import Path
import re
import runpy
import shlex
import shutil
import sys
import time

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
from ci.recovery_host import git, run

fixture = runpy.run_path(str(SCRIPTS / "ci/early-tree-proof.py"))
REV = fixture["REV"]
KINDS = {1: "blob", 2: "directory", 3: "snapshot", 4: "change_operations", 5: "native_commit"}


def classify(line, body):
    method, path, _ = line.split()
    if method == b"POST" and path == b"/v1/commands":
        action = json.loads(body)["command"]["method"]
        assert action in {"source_finish", "source_begin", "source_reuse_base"}, "unexpected control method"
        return action, 0
    assert method == b"PUT" and path.startswith(b"/v1/source/") and b"/uploads/" in path
    if path.endswith((b"/blobs", b"/frames")):
        signature = b"THSB" if path.endswith(b"/blobs") else b"THSF"
        assert body.startswith(signature + b"\x01") and len(body) >= 7
        count = int.from_bytes(body[5:7], "big")
        assert 1 <= count <= 128 and len(body) <= 2 << 20
        return ("blob_batch" if signature == b"THSB" else "frame_batch"), count
    assert b"/objects/" in path and body.startswith(b"treeharbor\x00")
    return KINDS[body[13]], 1


async def measured_import(service, owner, path):
    # This private socket and all credentials belong to the disposable fixture owner.
    # Record class, count, status and time; never log headers, bodies or tokens.
    spans = []
    errors = []
    tasks = set()

    async def forward(reader, writer):
        upstream = None
        try:
            head = await reader.readuntil(b"\r\n\r\n")
            lines = head.split(b"\r\n")
            headers = dict(line.lower().split(b":", 1) for line in lines[1:] if line)
            size = int(headers.get(b"content-length", b"0"))
            assert 0 <= size <= 65 << 20 and headers[b"connection"].strip() == b"close"
            body = await reader.readexactly(size)
            kind, frames = classify(lines[0], body)
            begin = time.monotonic()
            response, upstream = await asyncio.open_unix_connection(service.socket)
            upstream.write(head)
            upstream.write(body)
            await upstream.drain()
            reply = await response.read()
            assert len(reply) <= 4 << 20 and reply.startswith(b"HTTP/1.")
            status = int(reply.split(b" ", 2)[1])
            spans.append((begin, time.monotonic(), kind, frames, status))
            writer.write(reply)
            await writer.drain()
        except Exception as error:
            errors.append(type(error).__name__)
        finally:
            if upstream:
                upstream.close()
            writer.close()

    def accept(reader, writer):
        task = asyncio.create_task(forward(reader, writer))
        tasks.add(task)
        task.add_done_callback(tasks.discard)

    server = await asyncio.start_unix_server(accept, path=path)
    os.chmod(path, 0o600)
    cmd = fixture["import_command"](service, owner)
    cmd[cmd.index("--socket") + 1] = path
    async with server:
        started = time.monotonic()
        result = await asyncio.to_thread(run, *cmd, timeout=420, env=service.env)
        wall = time.monotonic() - started
        if tasks:
            await asyncio.gather(*tasks)
    assert not errors, errors
    groups = {}
    covered, last_end = 0., started
    for begin, end, kind, frames, status in sorted(spans):
        row = groups.setdefault(f"{kind}_{status}", {"requests": 0, "frames": 0, "seconds": 0.})
        row["requests"] += 1
        row["frames"] += frames
        row["seconds"] += end - begin
        covered += max(0., end - max(begin, last_end))
        last_end = max(last_end, end)
    assert sum(r["frames"] for r in groups.values()) == 7946 and "source_finish_200" in groups
    return json.loads(result.stdout)["result"], {"client_wall_s": wall, "http_union_s": covered,
        "outside_http_s": wall - covered, "http_sum_s": sum(r["seconds"] for r in groups.values()),
        "http": groups}


def psql(container, sql):
    return run("docker", "exec", container, "psql", "-XAtq", "-v", "ON_ERROR_STOP=1",
               "-U", "treeharbor_test", "-d", "postgres", "-c", sql).stdout.decode().strip()


def sql_stats(container, database):
    # Only public table names and aggregate values leave the host.
    assert database in ("direct_import", "wire_import", "traced_import")
    query = f"""
      SELECT coalesce(json_agg(t), '[]'::json) FROM (
        SELECT substring(upper(ltrim(query)) from '^([A-Z]+)') AS verb,
               coalesce(substring(lower(query) from '(th_[a-z_]+)'), 'other') AS relation,
               sum(calls)::bigint calls, sum(total_exec_time)/1000 AS exec_s,
               sum(total_plan_time)/1000 AS plan_s
        FROM pg_stat_statements WHERE dbid = (SELECT oid FROM pg_database WHERE datname = '{database}')
        GROUP BY 1,2 ORDER BY sum(total_exec_time) DESC
      ) t"""
    return json.loads(psql(container, query))


def import_once(args, mirror, database):
    proxy = database in ("wire_import", "traced_import")
    trace_syncs = database == "traced_import"
    s, owner, _, _, tokens, _ = fixture["service_for"](args.binary, args.root/database, database)
    try:
        conversions = fixture["pack"](mirror, s.root, s.binary, time.monotonic())
        # -D leaves the tested service as the operator's directly supervised process.
        # The detached tracer emits only a syscall summary after that process exits.
        if trace_syncs:
            trace = s.root / "sync-summary"
            wrapper = s.root / "serve-profile"
            cmd = [shutil.which("strace"), "-D", "-f", "-w", "-c", "--seccomp-bpf",
                   "-e", "trace=fsync,fdatasync", "-o", str(trace), str(s.binary)]
            wrapper.write_text("#!/bin/sh\nif [ \"$1\" = serve ]; then exec " +
                               shlex.join(cmd) + ' "$@"; fi\nexec ' + shlex.quote(str(s.binary)) + ' "$@"\n')
            wrapper.chmod(0o700)
            s.binary = wrapper
        with s.serving(owner):
            psql(args.pg_container, "SELECT pg_stat_statements_reset()")
            if proxy:
                receipt, measurements = asyncio.run(measured_import(s, owner, s.root / "probe.sock"))
            else:
                start = time.monotonic()
                receipt = json.loads(run(*fixture["import_command"](s, owner), env=s.env, timeout=420).stdout)["result"]
                measurements = {"client_wall_s": time.monotonic() - start}
            measurements["postgres"] = sql_stats(args.pg_container, database)
        if trace_syncs:
            for _ in range(100):
                if trace.is_file() and "total" in trace.read_text():
                    break
                time.sleep(.05)
            records = {}
            for line in trace.read_text().splitlines():
                columns = line.split()
                if columns and columns[-1] in ("fsync", "fdatasync"):
                    records[columns[-1]] = {"calls": int(columns[3]), "thread_wall_s": float(columns[1])}
            assert records and sum(r["calls"] for r in records.values()) >= 7946
            measurements["service_sync_calls"] = records
        assert receipt["state"] == "completed"
        return {"native_revision": receipt["revision"], **conversions, **measurements}
    finally:
        for token in tokens:
            s.admin("token-revoke", *s.scope, "--token-id", token)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("binary", "source", "root", "output"):
        parser.add_argument("--"+key, required=True, type=Path)
    parser.add_argument("--pg-container", required=True)
    parser.add_argument("--release-tag", required=True)
    args = parser.parse_args()
    os.umask(0o077)
    mirror = args.root / "mirror.git"
    git(args.root, "init", "--bare", "--quiet", "--template=", "-b", "main", mirror)
    git(mirror, "fetch", "--quiet", "--no-tags", args.source, REV + ":refs/heads/main")
    version = run(args.binary, "--version").stdout.decode().strip()
    assert re.fullmatch(r"v0\.1\.[0-9]+-alpha\.[0-9]+", args.release_tag)
    assert version == "treeharbor " + args.release_tag[1:]
    result = {"package": version, "git_commit": REV}
    for key, database in (("direct", "direct_import"), ("wire", "wire_import"), ("instrumented", "traced_import")):
        result[key] = import_once(args, mirror, database)
        print(f"{key} client wall time: {result[key]['client_wall_s']:.3f} s", flush=True)
    assert result["direct"]["native_revision"] == result["wire"]["native_revision"] == result["instrumented"]["native_revision"]
    args.output.write_text(json.dumps(result, indent=2) + "\n")


if __name__ == "__main__":
    main()
