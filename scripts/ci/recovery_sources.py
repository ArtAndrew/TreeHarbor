"""Prepare public Git objects for the signed two-host recovery check."""

import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
import time
from urllib.parse import urlencode


REPOSITORY = "TreeHarbor/TreeHarbor-acceptance"
REPOSITORY_ID = 1431906532
PINNED_PULLS = {14: "a7ee91202111899a22fa7133005ec4a3aa0ff6b9",
                15: "ddcd82b1381abb6237b04f435f598926c2bf7b6d"}
# This is a small hosted fixture. Fail explicitly if it outgrows the job.
MAX_ITEMS = 256
MAX_ROOTS = 128


def oid(value):
    if not isinstance(value, str) or not re.fullmatch(r"[a-f0-9]{40}", value):
        raise ValueError("invalid Git object ID from the acceptance repository")
    return value


def api(path):
    result = subprocess.run(["gh", "api", "--method", "GET", f"repos/{REPOSITORY}{path}"],
                            check=True, stdout=subprocess.PIPE, timeout=30)
    return json.loads(result.stdout)


def rows(path, **filters):
    items = []
    for page in range(1, MAX_ITEMS // 100 + 2):
        query = urlencode({**filters, "per_page": 100, "page": page})
        batch = api(f"{path}?{query}")
        if not isinstance(batch, list) or len(batch) > 100 or len(items) + len(batch) > MAX_ITEMS:
            raise ValueError("public fixture exceeds the branch or pull request limit")
        items.extend(batch)
        if len(batch) < 100:
            return items
    raise ValueError("incomplete public inventory")


def inventory():
    repo = api("")
    if repo["id"] != REPOSITORY_ID or repo["full_name"] != REPOSITORY or repo["private"]:
        raise ValueError("expected the public acceptance repository")
    branches = {}
    for item in rows("/branches"):
        name = item["name"]
        if name in branches:
            raise ValueError("duplicate branch during traversal")
        branches[name] = oid(item["commit"]["sha"])
    pulls = {}
    for item in rows("/pulls", state="all", sort="created", direction="asc"):
        number = item["number"]
        if number in pulls or item["base"]["repo"]["id"] != REPOSITORY_ID:
            raise ValueError("duplicate pull request or wrong base repository")
        head_repo = item["head"]["repo"]
        # GitHub also returns a test-merge SHA on open PRs. Only a merged PR
        # contributes a historical merge commit to this inventory.
        pulls[number] = {"node_id": item["node_id"], "base": oid(item["base"]["sha"]),
                         "head": oid(item["head"]["sha"]), "head_repository": head_repo["id"] if head_repo else None,
                         "merge": oid(item["merge_commit_sha"]) if item["merged_at"] else None}
    if repo["default_branch"] not in branches or not PINNED_PULLS.keys() <= pulls.keys():
        raise ValueError("missing default branch or historical acceptance PR")
    return {"branches": branches, "pulls": pulls}


def revisions(capture):
    roots = set(PINNED_PULLS.values()) | set(capture["branches"].values())
    for pull in capture["pulls"].values():
        roots.update(value for value in (pull["head"], pull["base"], pull["merge"]) if value is not None)
    if len(roots) > MAX_ROOTS:
        raise ValueError("public fixture exceeds the recovery revision limit")
    return sorted(oid(value) for value in roots)


def prepare(scope, bundle, manifest):
    if bundle.exists() or manifest.exists():
        raise FileExistsError("use new bundle and manifest paths")
    start = int(time.time())
    captured = inventory() if scope == "repository" else {"branches": {}, "pulls": {}}
    roots = revisions(captured)
    # Fetch object IDs from the fixed public upstream. Never run its hooks,
    # check out its files or forward the Actions API token to Git.
    env = {"PATH": os.environ["PATH"], "GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": "/dev/null",
           "GIT_TERMINAL_PROMPT": "0", "LANG": "C"}
    with tempfile.TemporaryDirectory() as work:
        def git(*args):
            subprocess.run(["git", "-c", "core.hooksPath=/dev/null", "-C", work, *args],
                           env=env, check=True, timeout=90)

        git("init", "--quiet", "--bare", "--template=")
        git("fetch", "--quiet", "--no-tags", "--no-recurse-submodules", f"https://github.com/{REPOSITORY}.git",
            *[f"{root}:refs/heads/oid-{root}" for root in roots])
        git("fsck", "--full", "--strict", "--no-dangling")
        git("bundle", "create", str(bundle.resolve()), "--branches")
    if scope == "repository" and inventory() != captured:
        raise RuntimeError("public refs or pull revisions changed during fetch; start a fresh run")
    with manifest.open("x") as stream:
        json.dump({"repository": REPOSITORY, "repository_id": REPOSITORY_ID, "scope": scope,
                   "started_at": start, "finished_at": int(time.time()), **captured}, stream, sort_keys=True)
    print(f"Prepared {len(roots)} exact source revisions from the {scope} selection.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--scope", choices=("pinned", "repository"), required=True)
    parser.add_argument("--bundle", type=Path, required=True)
    parser.add_argument("--manifest", type=Path, required=True)
    args = parser.parse_args()
    prepare(args.scope, args.bundle, args.manifest)
