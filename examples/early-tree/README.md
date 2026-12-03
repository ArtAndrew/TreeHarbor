# Edit a full source tree while Git history imports

Two workers can read the same pinned source tree and each edit one declared file, including a nested path. A trusted controller prepares a shared lower directory from local Git and mounts a private writable OverlayFS view for each worker. In parallel, TreeHarbor imports the commit history. The controller can save both edits to the service as soon as the workers stop. Each ChangeSet has an ID, its pinned Git parent, and a verified result tree. After history is available, submit the same IDs to native review and publication.

Use this path for a migration where both tasks need source context beyond the file being changed. For a job that only needs one or two root-level files, use the [smaller projection](../early-checkout/README.md). For multi-file changes or agents that run Git commands, use a [regular Connected workspace](../connected-pr/README.md).

To try it in a fork, open **Actions → Save two ChangeSets before import and recover them after a crash → Run workflow**. It runs two edits on this project's Git history and compares the service receipts with signed 0.1.42 and two Git worktrees. A separate fault trial removes the controller state and checks both recovered Git exports. The workflow needs no model key or GitHub App. [Hosted comparison](../../.github/workflows/early-changeset.yml).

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
  --state "$pair" --tenant "$TENANT" --repository "$REPOSITORY" --epoch "$EPOCH" > "$PRIVATE/tasks.json"

# These two trusted commands stand in for your isolated worker processes.
(printf '\n// worker A\n' >> "$pair/workspaces/a/$target") & a=$!
(printf '\n// worker B\n' >> "$pair/workspaces/b/$target") & b=$!
wait "$a"
wait "$b"

# The runtime must stop both workers and fence any surviving writers.
python3 -B "$handoff" deposit --state "$pair" --source "$SOURCE" \
  --treeharbor "$(command -v treeharbor)" --socket "$SOCKET" \
  --credential-file "$AGENT_CREDENTIAL" > "$PRIVATE/deposit.json"
python3 -B "$tree" detach --state "$pair"
wait "$import_pid" || { echo "Keep the receipt and importer state. See recovery below."; exit 1; }
trap - EXIT

python3 -B "$handoff" submit --state "$pair" --treeharbor "$(command -v treeharbor)" \
  --socket "$SOCKET" --credential-file "$AGENT_CREDENTIAL" --profile-digest "$PROFILE" \
  --pack "$pack" --import-state "$journal"
```

Keep the ChangeSet IDs returned by `prepare` in your job scheduler. Either ID can recover the entire submitted pair. After `deposit` returns `awaiting_base`, PostgreSQL holds both edits. The service verified the raw Git commit and the chain of trees down to the edited file, then computed each resulting Git tree. The proof may contain up to 512 KiB of raw commit and tree data. Both records commit together. A retry with the same IDs and bytes returns their current state.

The pending ChangeSets are available to the original controller principal in this repository and authority epoch. Once the import finishes, `submit` creates native version 1 for each accepted change. An interrupted submission may leave one version accepted and the other awaiting its base. Repeat `submit` to complete the pair. [Publish an accepted change](../../docs/connected-pr-preview.md).

## Recover after a controller or importer failure

1. If the answer to `deposit` was lost, repeat it using the original pair or retrieve the pair using a ChangeSet ID stored by the scheduler. Keep the original pair until the service confirms both writes. The older `capture` command stores stopped edits on the controller's own disk.
2. To continue on a clean controller, use the same repository, epoch and principal with a fresh private destination. Set `CHANGESET` to either original ID. The command restores the pinned preimage, both edited files, their modes and the original task identities without remounting either workspace.

   ```bash
   pair="$PRIVATE/recovered-pair"
   python3 -B "$handoff" recover --state "$pair" --changeset "$CHANGESET" --epoch "$EPOCH" \
     --treeharbor "$(command -v treeharbor)" --socket "$SOCKET" --credential-file "$AGENT_CREDENTIAL"
   ```

3. Resume an interrupted import with the same pack and import journal. If the importer also lost its local files, build a fresh full pack and import journal from the exact same Git commit. The early records carry the Git path and edits. Native acceptance also requires that commit's history. Use the final `submit` from the walkthrough with the recovered pair and the completed import. Repeating the submission returns the original version IDs.

## Supported trees

The example materializes raw Git blobs, bypassing checkout filters and line-ending conversion. It accepts trees of regular files and directories: up to 16,384 entries, 128 MiB of contents, 8 MiB per file, with the editable file limited to 1 MiB. Executable bits are represented. Names use ASCII letters, digits, period, underscore, plus and hyphen. Symlinks and submodules require a different workspace. Each worker must leave a change to the declared file; capture rejects extra changed paths or a deletion. Write build output and temporary files outside the mounted source view.
