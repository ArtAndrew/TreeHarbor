# Try TreeHarbor

Start here if you build agent infrastructure or run repeated automated changes.
Choose a GitHub pull request workflow or a Standalone repository. The current
release is an **operator-assisted alpha** for disposable repositories on test
infrastructure.

[Watch the 36-second walkthrough](demo.md) · [Ask a setup question](https://github.com/ArtAndrew/TreeHarbor/discussions/categories/q-a)

## Choose your first experiment

| You want to… | Start with | What you need |
| --- | --- | --- |
| Understand the result before installing | [Recorded two-agent trial](demo.md) | A browser; no credentials or installation |
| Try the two-agent workflow on GitHub | [Run the hosted Standalone example](../README.md#try-it-on-github-actions) | A GitHub fork with Actions enabled |
| Inspect retained changes on your laptop | [Download a sample Git history](../examples/standalone/README.md#inspect-a-sample-without-running-treeharbor) | Git and curl |
| Run two tasks and get real draft PRs | [Provision a Linux host](#2-prepare-one-disposable-connected-repository), then [run a pair](../examples/connected-pr/README.md#run-a-pilot-from-one-github-commit) | Linux x86-64/ARM64, GitHub CLI, Git, Python 3.11+, PostgreSQL, GitHub App, Docker/cgroup v2 and gVisor |
| Measure when two workers can be discarded | [Compare early server receipts, native acceptance and Git commits](benchmarks/early-changesets-v043.md) | GitHub Actions on a fork; no model key or App |
| Edit a nested file while Git history imports | [Early full-tree workspaces](../examples/early-tree/README.md) | Configured Linux host, local Git source, OverlayFS and a full delivery profile |
| Keep your existing agent runtime | [Remote task assignment](remote-tasks-v1.md) | Prepared TreeHarbor service and pinned source; your controller supplies execution/isolation |
| Run two agents in Standalone | [Packaged overlap example](../examples/standalone/README.md) | Signed Linux package, Docker/gVisor, static BusyBox and a local PostgreSQL image |
| Connect an MCP host | [Experimental MCP stdio adapter](mcp.md) | Prepared local service, scoped agent credential and stdio-capable host; no managed launch or GitHub publishing tool |

This walk-through uses Git-compatible workspaces with private `.git` directories
and two separately registered volumes. Provision PostgreSQL, Docker, gVisor and
the GitHub App before running the tasks. The package installs the TreeHarbor
binaries and ships the example in the verified archive.

Build the bundled demo agent with Docker, or use your existing Rust and musl
toolchain. For your own tasks, supply an approved agent image.
[Build the demo image](../examples/connected-pr/README.md#build-the-reviewed-scripted-fixture-image).

## 1. Install a signed Linux package

Run these commands in a fresh Linux shell with an authenticated `gh`. They
select the most recently published alpha, record its tag and commit, and verify
the archive against that exact source and the release workflow. To use a specific
published alpha, set `TH_TAG` first. Keep the generated directory and use the
same shell for the following steps. [Published releases](https://github.com/ArtAndrew/TreeHarbor/releases)

```sh
set -eu
TH_REPO=ArtAndrew/TreeHarbor
test "$(uname -s)" = Linux
TH_ARCH=$(uname -m)
case "$TH_ARCH" in
  x86_64|aarch64) ;;
  *) printf '%s\n' "Unsupported Linux architecture: $TH_ARCH" >&2; exit 1 ;;
esac
TH_RELEASES=$(gh api --paginate "repos/$TH_REPO/releases?per_page=100" --jq '
  .[] | select(.draft == false and .prerelease and .published_at != null)
  | select(.tag_name | test("^v[0-9]+\\.[0-9]+\\.[0-9]+-alpha\\.[0-9]+$"))
  | [.published_at, .tag_name] | @tsv')
if [ -z "${TH_TAG:-}" ]; then
  TH_TAG=$(printf '%s\n' "$TH_RELEASES" | LC_ALL=C sort -r | awk 'NR == 1 {print $2}')
fi
if ! printf '%s\n' "$TH_RELEASES" | awk -v tag="$TH_TAG" '$2 == tag && NF == 2 {found=1} END {exit !found}'; then
  printf '%s\n' 'Choose a published TreeHarbor alpha tag from the Releases page.' >&2
  exit 1
fi
TH_VERSION=${TH_TAG#v}
TH_SOURCE=$(gh api "repos/$TH_REPO/git/ref/tags/$TH_TAG" --jq '.object | select(.type == "commit") | .sha')
printf '%s\n' "$TH_SOURCE" | grep -Eq '^[a-f0-9]{40}$'
printf 'Selected %s at %s\n' "$TH_TAG" "$TH_SOURCE"
TH_ASSET="treeharbor-$TH_VERSION-$TH_ARCH-unknown-linux-musl"
TH_TRIAL=$(mktemp -d "${TMPDIR:-/tmp}/treeharbor.XXXXXXXX")
cd "$TH_TRIAL"

gh release download "$TH_TAG" --repo "$TH_REPO" \
  --pattern "$TH_ASSET.tar.gz" \
  --pattern "$TH_ASSET.tar.gz.sha256" \
  --pattern "$TH_ASSET.provenance.sigstore.json"
gh attestation verify "$TH_ASSET.tar.gz" \
  --bundle "$TH_ASSET.provenance.sigstore.json" --repo "$TH_REPO" \
  --signer-workflow "$TH_REPO/.github/workflows/release-provenance.yml" \
  --signer-digest "$TH_SOURCE" --source-digest "$TH_SOURCE" \
  --source-ref "refs/tags/$TH_TAG" --deny-self-hosted-runners
sha256sum --check --strict "$TH_ASSET.tar.gz.sha256"
tar -xzf "$TH_ASSET.tar.gz"

TH_INSTALL_PREFIX="$TH_TRIAL/install"
"$TH_TRIAL/$TH_ASSET/install.sh" --prefix "$TH_INSTALL_PREFIX"
TH_BIN=$(realpath "$TH_INSTALL_PREFIX/bin/treeharbor")
TH_EXAMPLE="$TH_TRIAL/$TH_ASSET/examples/connected-pr"
test -f "$TH_EXAMPLE/agent-pair.py"
test "$("$TH_BIN" --version)" = "treeharbor $TH_VERSION"
"$TH_BIN" --version
printf 'Trial directory: %s\n' "$TH_TRIAL"
```

For a Standalone trial, use the [two-agent example](../examples/standalone/README.md)
when the archive includes it, or [create a native repository](native-integration.md#start-a-new-project-with-empty-history).
For a Connected trial, continue below. Use the `gh` login on the operator host
for artifact verification. Set up the GitHub App and agent credentials separately.

For an existing deployment, follow the [upgrade steps for your installed version](release-packaging.md)
before restarting the service.

## 2. Prepare one disposable Connected repository

Follow the [service setup](connected-pr-preview.md#3-prepare-the-service-storage-and-authority)
and [App setup](connected-pr-preview.md#4-use-pr-permissions-not-queue-permissions)
with `TH_BIN` from step 1. The guides cover database migration, diagnostics, the
Connected repository and separate owner, agent, node and bridge credentials.
Scope the App to your test repository with Contents-write, Pull requests-write and
Metadata-read. [Bind the App](github-connection.md#retain-a-connection-in-a-running-treeharbor-server)
and provision the two runtime slots and approved image. Run `doctor` as described
in the service setup.

## 3. Run the supplied two-task example

If your verified package contains `examples/connected-pr/pilot.py`, follow
[Run a pilot from one GitHub commit](../examples/connected-pr/README.md#run-a-pilot-from-one-github-commit).
Supply a full GitHub commit and two approved task commands. Preflight checks
the host and repository access. The next command imports the commit, prepares
workspaces, runs both tasks and returns the two observed draft PR numbers.
Afterward, continue with [export and cleanup](#4-verify-the-exit-path-and-clean-up).

### Manual path for earlier packages or prepared workspaces

For 0.1.33 and later, [create a private pair directory](../examples/connected-pr/README.md#configure-one-immutable-task-pair)
before the [exact GitHub import](github-import.md). Save the successful import
output as `receipts/import.json`. Keep its native revision and snapshot.

Follow [the prepared-agent example](../examples/connected-pr/README.md). Register
the two bounded placements and the approved runtime image. With CLI 0.1.34 or later,
request each workspace with `workspace-new --git-compatible`, a full source profile
and a separate private `--state` file per task. If the reply is lost, repeat the
command with that file to recover the same workspace ID. Earlier clients use
`workspace-create --git-compatible` with a saved UUID and key, starting in 0.1.13.
[Workspace request example](workspace-new.md#keep-private-git-history-for-a-task).

Prepare each returned ID on its registered node with
`prepare-once --workspace WORKSPACE_UUID --slot SLOT_UUID --git /path/to/git`.
Save the two successful node replies as
`receipts/A-prepared.json` and `receipts/B-prepared.json`. Set
`"workspace_format": "git-compatible"` in your private copy of the settings
template. Supply the verified CLI hash, scoped credential paths and both tasks
as shown in the example. If the bridge and node share the same
private import directory, you can add
[`--git-import-pack`](local-node.md#reuse-an-imported-git-pack) to preparation.

The supplied fixture uses two scripted edits to the same file. Once the nodes,
runtime and private configuration are ready, run the helper from the verified
archive:

```sh
cd "$TH_EXAMPLE"
python3 agent-pair.py --config "$TH_PAIR_PRIVATE/pair.json" configure \
  --settings "$TH_PAIR_PRIVATE/settings.json" --receipts "$TH_PAIR_PRIVATE/receipts"
python3 agent-pair.py --config "$TH_PAIR_PRIVATE/pair.json" check
python3 agent-pair.py --config "$TH_PAIR_PRIVATE/pair.json" run-to-pr
```

Run `configure` once for a new pair. Use the same private config path when you
resume. `check` verifies the installed
binary and looks up both prepared workspaces at the pinned revision. `run-to-pr`
runs the two tasks, saves their changes, then publishes two branches and two
draft PRs through the operator's GitHub App. Keep the journal. Repeating the
command with the same config returns the saved PR numbers after both were
observed, even after workspace cleanup.

On 0.1.30–0.1.32, fill the packaged `config.example.json` by hand and go directly
to `check` and `run-to-pr`. With an earlier package, use its
bundled `initialize`, `request`, `execute`, `capture`, `publish` and `status`
commands in that order.

**Checkpoint:** two immutable accepted ChangeSets and two distinct GitHub draft
PR identities. Inspect the diffs and let GitHub handle CI, conflicts, review and
merge. If a response is uncertain, retain the original config/IDs/journals and
follow the retry guidance; do not create a second publication intent.

## 4. Verify the exit path and clean up

[Export both retained proposals](github-projection.md#request-prepare-and-export)
before following [workspace drain and cleanup](workspace-cleanup.md). The helper
has already prepared their projections. Use `agents.A.github.projection` and
`agents.B.github.projection` from `pair.json` inside the private journal directory
for `github export`, then run `git-export` to obtain each `history.bundle`. For each
workspace, request drain as its owning agent with `--authority connected`, then
use its assigned node credential, original node root, registered storage UUID,
and Engine socket for cleanup. Keep the registered volumes mounted until both
workspace statuses show `deleted`.

Export both retained proposals again into new destinations after deletion.
Clone each bundle with Git and run `git fsck --strict` on each clone. Compare
the exported files with the matching PR diff. Retain the exports and private
journals until you have checked both results, then revoke trial credentials.

**Checkpoint:** workspaces are deleted, exported source is intact, temporary
access is revoked. Full publication/queue disaster recovery remains unsupported.

For the next two tasks on a new Git commit, reuse the registered nodes and
start a fresh pair. [Repeat on a new base](../examples/connected-pr/README.md#run-another-pair-after-the-base-branch-advances).

## Tell us where you stopped

A failed attempt is useful feedback. Use the
[pilot report](https://github.com/ArtAndrew/TreeHarbor/issues/new?template=pilot-feedback.md)
with the version, host, intended task, last completed checkpoint and what blocked
you. Separate infrastructure provisioning time from TreeHarbor setup and task time.
Would you run a second task? What do you use instead today?

Never include credentials, private source or private repository URLs. For security
reports, use [SECURITY](../SECURITY.md). No external code contribution is required
to participate. TreeHarbor is source-available under [ELv2](../LICENSE), with no
workspace-count license limit. [Preparation measurements](benchmark-preparation.md)
describe where reuse saves time and where Git worktree is faster.
