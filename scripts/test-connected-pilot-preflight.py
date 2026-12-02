#!/usr/bin/env python3
"""Exercise the installed operator preflight against PostgreSQL, Docker and local Git."""

import hashlib
import json
import os
from pathlib import Path
import sys
import tempfile

from ci.recovery_host import FENCE, TENANT, Service, git, run, uid


def check(root):
    binary = Path(os.environ["TH_TEST_SERVICE_BINARY"]).resolve(strict=True)
    example = binary.parents[1] / "examples/connected-pr"
    settings = json.loads((example / "pilot-settings.example.json").read_bytes())
    database = root / "database.url"
    database.write_text(os.environ["TH_RUNTIME_DATABASE_URL"])
    service = Service(binary, root, uid())
    schema = "pilot_" + uid().replace("-", "")

    def sql(query):
        return run("docker", "exec", os.environ["TH_RUNTIME_PG_CONTAINER"], "psql", "-XAtq",
                   "-U", "treeharbor_test", "-d", "treeharbor_test", "-v", "ON_ERROR_STOP=1",
                   "-c", query).stdout.strip()

    sql(f"CREATE SCHEMA {schema}")
    try:
        service.value("init", "--directory", root / "state", "--database-url-file", database, "--schema", schema)
        service.admin("migrate")
        service.admin("repository-create", *service.scope, "--authority", "connected")
        owner, _ = service.credential("owner", "human", ["read", "repository.write", "workspace.write"])
        for agent in settings["agents"]:
            label = agent["label"].lower()
            credential, _ = service.credential("agent-" + label, "agent", ["read"])
            agent.update(credential=str(credential), runtime_profile="sha256:" + "0" * 64)
            # Node, bridge and App are deliberately unprovisioned: preflight must
            # never issue an execution request, prepare a volume or contact GitHub.
            agent["node"] = dict(root=str(root / ("node-" + label)), storage=uid(), slot=uid(),
                                 credential=str(root / ("node-" + label + ".json")))
        settings["github"].update(binding=uid(), owner_credential=str(owner),
                                  publisher_credential=str(root / "unused-bridge.json"),
                                  app_config=str(root / "unused-app.json"))
        source = root / "git"
        source.mkdir()
        git(source, "init", "--quiet", "--template=", "-b", "main")
        (source / "message").write_text("first commit\n")
        git(source, "add", "message")
        git(source, "commit", "--quiet", "-m", "Pilot preflight")
        commit = git(source, "rev-parse", "HEAD").decode().strip()
        bundle = root / "source.bundle"
        git(source, "bundle", "create", bundle, "refs/heads/main")
        with service.serving(owner):
            profile = service.client(owner, "profile-put", "--key", uid(), *FENCE, "--full")["result"]
            settings.update(tenant=TENANT, repository=service.repository, binary=str(binary),
                            binary_sha256=hashlib.sha256(binary.read_bytes()).hexdigest(),
                            socket=str(service.socket), service_config=str(service.config),
                            engine_socket="/var/run/docker.sock", source_profile=profile["profile_digest"])
            config = root / "settings.json"
            config.write_text(json.dumps(settings))
            pair_dir = root / "pair"
            command = [sys.executable, "-I", example / "pilot.py", "preflight", "--settings", config,
                       "--pair-dir", pair_dir, "--bundle", bundle, "--commit"]
            result = json.loads(run(*command, commit).stdout)
            assert result == dict(status="checked", git_commit=commit, local_bundle_verified=True,
                                  runtime_execution_verified=False)
            missing = run(*command, "f" * 40, check=False)
            assert missing.returncode == 2 and "source compatibility" in json.loads(missing.stderr)["message"]
            assert not pair_dir.exists()
            for table in ("th_bases", "th_workspaces", "th_agent_runs"):
                assert sql(f"SELECT count(*) FROM {schema}.{table}") == b"0", table
    finally:
        sql(f"DROP SCHEMA {schema} CASCADE")


if __name__ == "__main__":
    os.umask(0o077)
    with tempfile.TemporaryDirectory(prefix="th-pilot-") as directory:
        check(Path(directory))
    print("PASS installed Connected preflight: exact Git bundle, repository scope, source profile and runsc")
