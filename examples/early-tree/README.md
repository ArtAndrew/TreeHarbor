# Edit a full source tree while Git history imports

Two workers can read the same pinned source tree and each edit one declared file, including a nested path. A trusted controller prepares a shared lower directory from local Git and mounts a private writable OverlayFS view for each worker. In parallel, TreeHarbor imports the commit history. The controller can capture both edits, release the mounts and wait for the import to recover. The service then records two ChangeSets against the verified native base.

Use this path for a migration where both tasks need source context beyond the file being changed. For a job that only needs one or two root-level files, use the [smaller projection](../early-checkout/README.md). For multi-file changes or agents that run Git commands, use a [regular Connected workspace](../connected-pr/README.md).

To try it in a fork, open **Actions → Full-tree early edit, import recovery and Git worktrees → Run workflow**. The supplied job runs two edits on TreeHarbor's Git history, interrupts a separate import and checks both saved changes with ordinary Git. No GitHub App or model key is needed. Open the job summary for timings and download `full-tree-recovery-and-worktrees` for the original commit and both exported heads.

## Run on a configured Linux host

You need Linux OverlayFS on a suitable local filesystem (the hosted trial uses ext4), Python 3.11+, Git, the signed package and a [Connected service](../../docs/connected-pr-preview.md). The trusted operator must be able to mount and unmount these private directories as root or through noninteractive `sudo -n`. The state, Git repository, service socket and credentials belong outside both workers' runtimes. Give a sandbox only its worker's mounted view. The mounts use `nodev,nosuid,noexec`. Agent process isolation and fencing belong to your runtime.

Set `SOURCE` to the trusted local Git repository, `SOURCE_REF` to a pinned full branch ref and `COMMIT` to its full commit ID. Both workers must already be authorized to read the **entire tree**. Set `PRIVATE` to a new persistent, owner-only directory on the operator's filesystem, using an absolute path without spaces or mount-option separators. Set `TENANT`, `REPOSITORY`, `EPOCH` and `SOCKET` to your service values. Supply a registered **full** delivery profile digest in `PROFILE`. The import credential needs `repository.write`; the trusted submission controller needs `read`, `workspace.write` and `change.write`.

Set `PREFIX` to your installation prefix. Use a fresh `PRIVATE` path whose parent already exists. This bash example uses a disposable source repository containing `crates/service/src/main.rs`; substitute the existing editable path for your task.

```bash
set -eu
umask 077
mkdir -m 700 -- "$PRIVATE"
export PATH="$PREFIX/bin:$PATH"
version=$(treeharbor --version)
cd "$PREFIX/lib/treeharbor/${version#treeharbor }"
tree=examples/early-tree/workspace.py
handoff=examples/early-checkout/controller.py
pair="$PRIVATE/pair"
pack="$PRIVATE/pack"
journal="$PRIVATE/import.json"
target=crates/service/src/main.rs
format=$(git -C "$SOURCE" rev-parse --show-object-format)
test "$(git -C "$SOURCE" rev-parse --verify "${SOURCE_REF}^{commit}")" = "$COMMIT"

resume_import() {
  treeharbor client --socket "$SOCKET" --credential-file "$IMPORT_CREDENTIAL" \
    source-import --authority connected --epoch "$EPOCH" --pack "$pack" --state "$journal"
}

(
  set -e
  git -C "$SOURCE" bundle create "$PRIVATE/base.bundle" "$SOURCE_REF"
  treeharbor git-import --packed --bundle "$PRIVATE/base.bundle" \
    --commit "git:$format:$COMMIT" --output "$pack"
  resume_import
) >"$PRIVATE/import.log" 2>&1 &
import_pid=$!
trap 'wait "$import_pid" || :' EXIT

python3 -B "$tree" prepare --source "$SOURCE" --git-commit "$COMMIT" --path "$target" \
  --state "$pair" --tenant "$TENANT" --repository "$REPOSITORY" --epoch "$EPOCH"

# These two trusted commands stand in for your isolated worker processes.
(printf '\n// worker A\n' >> "$pair/workspaces/a/$target") & a=$!
(printf '\n// worker B\n' >> "$pair/workspaces/b/$target") & b=$!
wait "$a"
wait "$b"

# Fence every writer before capture. A successful capture is durable on this host.
python3 -B "$handoff" capture --state "$pair"
python3 -B "$tree" detach --state "$pair"
wait "$import_pid" || { echo "Keep the pair, pack and journal. See recovery below."; exit 1; }
trap - EXIT

python3 -B "$handoff" submit --state "$pair" --treeharbor "$(command -v treeharbor)" \
  --socket "$SOCKET" --credential-file "$AGENT_CREDENTIAL" --profile-digest "$PROFILE" \
  --pack "$pack" --import-state "$journal"
```

The last command returns the pinned Git revision, its admitted native base and two records with run, workspace, ChangeSet and result snapshot IDs. A local capture survives an interrupted import on the same persistent disk. Native acceptance happens when the service returns the ChangeSet receipts. Keep the pair directory until you have those receipts. To publish a saved change, use the [Connected projection and GitHub flow](../../docs/connected-pr-preview.md).

## Recover an interrupted import

1. If preparation was interrupted, repeat `prepare` with the original arguments and pinned source. Once capture succeeds, continue with `submit`. Keep the pair directory, bundle, completed pack and original import journal. If conversion stopped before a valid pack was produced, rebuild in a fresh output directory from the same pinned bundle.
2. After a failed upload, run the same `resume_import` command with the original pack and journal. It continues the recorded upload. The workspaces can already be detached.
3. Repeat the same `submit` command, including the profile and credentials for the original owner. A lost response can be replayed with the saved task IDs. Inspect both returned ChangeSets. The [hosted trial](https://github.com/ArtAndrew/TreeHarbor/actions/workflows/early-tree.yml) exports each to Git, checks its parent and content, and runs `git fsck --full --strict`.

## Supported trees

The example materializes raw Git blobs, bypassing checkout filters and line-ending conversion. It accepts trees of regular files and directories: up to 16,384 entries, 128 MiB of contents, 8 MiB per file, with the editable file limited to 1 MiB. Executable bits are represented. Names use ASCII letters, digits, period, underscore, plus and hyphen. Symlinks and submodules require a different workspace. Each worker must leave a change to the declared file; capture rejects extra changed paths or a deletion. Write build output and temporary files outside the mounted source view.
