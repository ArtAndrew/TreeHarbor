#!/usr/bin/env python3
"""Import a pinned GitHub commit and take two operator-approved tasks to draft PRs."""
import argparse
import importlib.util
import json
import os
from pathlib import Path
import re
import shutil
import sys
import tempfile
import uuid

sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location("agent_pair", Path(__file__).with_name("agent-pair.py"))
pair = importlib.util.module_from_spec(spec)
spec.loader.exec_module(pair)


MAX_OBJECTS = 100_000
MAX_BYTES = 1 << 30


def check_settings(s, root, commit, settings_path=None):
    pair.fields(s, ("version", "tenant", "repository", "epoch", "binary", "binary_sha256", "socket", "service_config",
                    "engine_socket", "workspace_format", "source_profile", "selected_capture", "agents", "github"), ("wait",))
    pair.require(type(s["version"]) is int and s["version"] == 1 and re.fullmatch(r"[0-9a-f]{40}", commit) and pair.digest(s["source_profile"])
                 and isinstance(s["tenant"], str) and 0 < len(s["tenant"]) <= 128
                 and pair.identifier(s["repository"]) and pair.integer(s["epoch"], 1, 2**63 - 1)
                 and s["workspace_format"] in ("native", "git-compatible") and s["selected_capture"] is True,
                 "settings", "Pin the full GitHub commit, registered source profile, repository and active epoch.")
    if "wait" in s:
        pair.fields(s["wait"], ("attempts", "interval_seconds"))
        pair.require(pair.integer(s["wait"]["attempts"], 1, 60) and pair.integer(s["wait"]["interval_seconds"], 1, 5),
                     "settings", "Use 1–60 wait attempts and a polling interval of 1–5 seconds.")
    pair.require(isinstance(s["agents"], list) and len(s["agents"]) == 2 and {a["label"] for a in s["agents"]} == {"A", "B"},
                 "settings", "Supply two task descriptions with placement labels A and B.")
    g = s["github"]
    pair.validate_github(g)
    pair.require(all(p["draft"] for p in g["pulls"].values()),
                 "settings", "Choose one active GitHub binding and two titled draft PRs.")
    protected = [root, *(Path(s[k]) for k in ("binary", "socket", "service_config", "engine_socket")),
                 *(Path(g[k]) for k in ("git", "owner_credential", "publisher_credential", "app_config"))]
    if settings_path is not None:
        protected.append(settings_path.resolve())
    credentials = [g["owner_credential"], g["publisher_credential"]]
    for a in s["agents"]:
        pair.fields(a, ("label", "agent", "task", "credential", "runtime_profile", "argv", "node", "selection"))
        pair.validate_task(a)
        node = a["node"]
        pair.fields(node, ("root", "storage", "slot", "credential"))
        pair.require(pair.identifier(node["slot"]) and pair.identifier(node["storage"]) and pair.absolute(node["root"]),
                     "settings", "Each task needs its registered node root, storage and slot.")
        credentials.extend((a["credential"], node["credential"]))
        protected.extend((Path(a["credential"]), Path(node["credential"])))
    roots = [Path(a["node"]["root"]).resolve() for a in s["agents"]]
    pair.require(not roots[0].is_relative_to(roots[1]) and not roots[1].is_relative_to(roots[0])
                 and all(p.is_absolute() and not any(p.resolve().is_relative_to(n) for n in roots) for p in protected)
                 and not any(n.is_relative_to(root.resolve()) for n in roots)
                 and len({Path(p).resolve() for p in (*credentials, g["app_config"])}) == 7
                 and all(len({a["node"][k] for a in s["agents"]}) == 2 for k in ("storage", "slot")),
                 "settings", "Use distinct nodes, volumes and six scoped credentials outside the agent placements.")
    pair.verify_selected_binary(s, s["binary_sha256"])


def checked_call(argv, stage):
    try:
        return pair.SubprocessRunner()(argv, stage)
    except pair.DriverError as error:
        raise pair.DriverError(error.code, f"{stage}: {error}") from None


def host_preflight(s, call, root, commit, bundle=None):
    pair.require(sys.platform == "linux" and Path("/sys/fs/cgroup/cgroup.controllers").is_file(),
                 "runtime", "Use the provisioned Linux worker with cgroup v2 for this managed run.")
    for k in ("socket", "engine_socket"):
        pair.require(Path(s[k]).is_socket(), "runtime", "Check the configured service and Engine Unix sockets.")
    docker = shutil.which("docker")
    pair.require(docker, "runtime", "Install the Docker CLI on this operator host to inspect its local Engine.")
    info_format = ('{"os":{{json .OSType}},"arch":{{json .Architecture}},"cgroups":{{json .CgroupVersion}},'
                   '"runtimes":{{json .Runtimes}}}')
    engine = call([docker, "--host", "unix://" + s["engine_socket"], "info", "--format", info_format], "Docker runtime")
    pair.require(engine.get("os") == "linux" and os.uname().machine in ("aarch64", "x86_64")
                 and engine.get("arch") == os.uname().machine
                 and engine.get("cgroups") == "2" and isinstance(engine.get("runtimes"), dict)
                 and isinstance(engine["runtimes"].get("runsc"), dict),
                 "runtime", "This worker needs a native Linux Docker Engine, cgroup v2 and registered runsc.")
    call([s["binary"], "doctor", "--config", s["service_config"]], "doctor")
    credentials = [s["github"]["owner_credential"], *(a["credential"] for a in s["agents"])]
    for credential in credentials:
        info = call([s["binary"], "client", "--socket", s["socket"], "--credential-file", credential, "repository-info"], "scope")
        pair.require(info.get("tenant") == s["tenant"] and info.get("repository") == s["repository"]
                     and info.get("epoch") == s["epoch"] and info.get("authority") == "connected"
                     and info.get("state") == "active" and info.get("github_reconciliation_required") is False,
                     "scope", "The owner and both agents must address the selected Connected repository and epoch.")
    profile = call([s["binary"], "client", "--socket", s["socket"], "--credential-file", s["github"]["owner_credential"],
                    "profile-get", "--profile-digest", s["source_profile"]], "source profile")
    pair.require(profile.get("profile_digest") == s["source_profile"]
                 and profile.get("profile", {}).get("kind") in ("full", "sparse")
                 and (s["workspace_format"] == "native" or profile["profile"]["kind"] == "full"),
                 "source_profile", "Use a registered source profile. Git-compatible workspaces require the full profile.")
    if bundle:
        # Use the installed importer's exact history, gitlink and LFS rules.
        with tempfile.TemporaryDirectory(dir=root) as tmp:
            call([s["binary"], "git-import", "--packed", "--git", s["github"]["git"], "--bundle", str(bundle),
                  "--commit", "git:sha1:" + commit, "--output", str(Path(tmp) / "pack"),
                  "--max-bytes", str(MAX_BYTES), "--max-objects", str(MAX_OBJECTS)], "source compatibility")
    return {"status": "checked", "git_commit": commit, "local_bundle_verified": bundle is not None,
            "runtime_execution_verified": False}


def pilot(s, root, commit, run=None, check=host_preflight):
    call = run or checked_call
    g = s["github"]
    fence = ["--authority", "connected", "--epoch", str(s["epoch"])]
    def client(credential, *parts):
        return call([s["binary"], "client", "--socket", s["socket"], "--credential-file", credential, *parts], parts[0])
    with pair.Journal(root, True) as lock:
        intent = root / "pilot.json"
        selector = pair.sha({"settings": s, "git_commit": commit})
        if not intent.exists():
            pair.require(lock.can_initialize(), "lost_intent", "Restore pilot.json from the original directory before retrying.")
            pair.write_atomic(intent, {"version": 1, "selector": selector, "git_commit": commit, "import": str(uuid.uuid4())}, create_only=True)
            lock.record_initialized()
        saved = pair.read_private(intent)
        pair.require(saved["selector"] == selector and saved["git_commit"] == commit and pair.identifier(saved["import"]), "intent_changed",
                     "Use the original settings and commit for a retry. Select a new private directory for a new task pair.")
        config = root / "pair.json"
        committed_config = root / "configured.json"
        if not config.exists():
            pair.require(not committed_config.exists() and not (root / "journal").exists(), "lost_config",
                         "Restore the original pair configuration and its journal before resuming.")
            check(s, call, root, commit)
            receipts = root / "receipts"
            pair.private_directory(receipts, True)
            imported = receipts / "import.json"
            if imported.exists():
                source = pair.read_private(imported)
            else:
                request = root / "import-request.json"
                payload = {"action": "import_request", "epoch": s["epoch"], "binding": g["binding"],
                           "key": "pilot-import-" + saved["import"], "import": saved["import"],
                           "specification": {"git_revision": "git:sha1:" + commit, "ttl_seconds": g["ttl_seconds"],
                                             "max_bytes": MAX_BYTES, "max_objects": MAX_OBJECTS}}
                if request.exists():
                    pair.require(pair.read_private(request) == payload, "changed_intent", "Restore the original exact import request.")
                else:
                    pair.write_atomic(request, payload, create_only=True)
                client(g["owner_credential"], "github", "--request", str(request))
                bridge = root / "bridge-import"
                pair.private_directory(bridge, True)
                source = call([s["binary"], "github", "import", "--packed", "--config", g["app_config"], "--socket", s["socket"],
                               "--credential-file", g["publisher_credential"], "--epoch", str(s["epoch"]), "--state", str(bridge),
                               "--import", saved["import"], "--git", g["git"]], "github import")
            pair.require(source.get("import") == saved["import"] and source.get("outcome") == "completed"
                         and source.get("git_revision") == "git:sha1:" + commit and pair.digest(source.get("revision"), True)
                         and pair.digest(source.get("snapshot")) and source.get("version") == 1 and source.get("publication_ready") is False,
                         "import", "Use the completed bridge receipt for this exact import and GitHub revision.")
            if not imported.exists():
                pair.write_atomic(imported, source, create_only=True)
            settings = {k: v for k, v in s.items() if k not in ("source_profile", "agents")}
            settings.update(state=str(root / "journal"), git_revision="git:sha1:" + commit, agents=[])
            for a in s["agents"]:
                label, node = a["label"], a["node"]
                fmt = ["--git-compatible"] if s["workspace_format"] == "git-compatible" else []
                workspace_state = root / (label + ".workspace.json")
                receipt = receipts / (label + "-prepared.json")
                if receipt.exists():
                    ws = pair.saved_receipt(receipts, receipt.name).get("workspace")
                    pair.require(workspace_state.exists() and pair.identifier(ws) and pair.read_private(workspace_state).get("workspace") == ws,
                                 "lost_workspace", "Restore the workspace request state recorded for this preparation.")
                else:
                    requested = client(a["credential"], "workspace-new", "--state", str(workspace_state),
                                       *fmt, *fence, "--base", source["revision"], "--profile-digest", s["source_profile"])
                    ws = requested.get("workspace")
                    pair.require(pair.identifier(ws), "workspace", "The workspace request did not return its persisted ID.")
                    args = ["--config", s["service_config"], "--credential-file", node["credential"], "--root", node["root"],
                            "--storage", node["storage"], "--workspace", ws]
                    use_git = ["--git", g["git"], "--git-import-pack", str(root / "bridge-import" / "pack")] if fmt else []
                    ready = call([s["binary"], "node", "prepare-once", *args, "--slot", node["slot"], *use_git], label + " prepare")
                    if ready.get("state") == "idle":
                        ready = call([s["binary"], "node", "prepared", *args], label + " reopen")
                    pair.require(ready.get("workspace") == ws and ready.get("state") == "files_ready", "placement",
                                 "The selected workspace is not ready. Resume with the same directory after its node has recovered.")
                    pair.write_atomic(receipt, ready, create_only=True)
                settings["agents"].append(dict(a, workspace=ws))
            prepared = root / "prepared-settings.json"
            pair.write_atomic(prepared, settings)
            pair.configure(prepared, receipts, config)
        configured = pair.read_private(config, 65536)
        fingerprint = pair.sha(configured)
        if committed_config.exists():
            pair.require(pair.read_private(committed_config) == {"digest": fingerprint}, "changed_config", "Restore the saved pair config.")
        else:
            pair.write_atomic(committed_config, {"digest": fingerprint}, create_only=True)
        return pair.Pair(configured, runner=run).act("run-to-pr")


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("action", choices=("preflight", "run-to-pr"))
    p.add_argument("--settings", type=Path, required=True)
    p.add_argument("--pair-dir", type=Path, required=True, help="New private directory under an operator-owned 0700 parent; reuse it for retries.")
    p.add_argument("--commit", required=True, help="Full GitHub SHA-1 commit on the configured repository.")
    p.add_argument("--bundle", type=Path, help="Preflight only: check a complete local Git bundle using the actual importer.")
    args = p.parse_args()
    if args.bundle is not None and args.action != "preflight":
        p.error("--bundle is specific to preflight")
    os.umask(0o077)
    pair.private_directory(args.settings.parent)
    s = pair.read_private(args.settings, 65536)
    root = args.pair_dir
    pair.require(root.is_absolute(), "settings", "Use an absolute pair directory.")
    pair.private_directory(root.parent)
    check_settings(s, root, args.commit, args.settings)
    if args.action == "preflight":
        result = host_preflight(s, checked_call, root.parent, args.commit, args.bundle)
    else:
        result = pilot(s, root, args.commit)
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    try:
        main()
    except pair.DriverError as error:
        print(json.dumps({"error": error.code, "message": str(error)}), file=sys.stderr)
        sys.exit(2)
    except (OSError, KeyError, TypeError, ValueError, AttributeError):
        sys.exit("Check the operator configuration, paths and service. Preserve the pair directory for retries.")
