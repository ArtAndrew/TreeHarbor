# Edit one file while a Git commit is being imported

This experimental controller gives two external tasks separate writable copies of one file from an exact, locally available Git commit. They can start editing while the caller imports the full commit into a Connected TreeHarbor repository. Each edit becomes an independent version-1 ChangeSet after native admission. This example uses Python 3, Git and the ordinary signed 0.1.39-alpha.1 client. The TreeHarbor engine and server stay unchanged.

Use an operator-owned, private directory, a trusted local Git repository and a disposable configured Connected service. Set `SOURCE`, `COMMIT` (full Git commit hex), `PRIVATE` (0700), `TENANT`, `REPOSITORY`, `EPOCH`, `SOCKET` and `PROFILE` (registered profile digest). The fixture repository must have an existing root-level `shared.txt`. Give the trusted importer its own repository-write credential in `IMPORT_CREDENTIAL`. The external controller's `AGENT_CREDENTIAL` needs only `read`, `workspace.write` and `change.write` in the same repository.

```sh
set -eu
umask 077
example=examples/early-checkout/controller.py
state="$PRIVATE/early-task"
format=$(git -C "$SOURCE" rev-parse --show-object-format)
(
  git -C "$SOURCE" bundle create "$PRIVATE/early.bundle" --all &&
  treeharbor git-import --bundle "$PRIVATE/early.bundle" --commit "git:$format:$COMMIT" \
    --output "$PRIVATE/early-pack" &&
  treeharbor client --socket "$SOCKET" --credential-file "$IMPORT_CREDENTIAL" \
    source-import --pack "$PRIVATE/early-pack" --state "$PRIVATE/early-upload.json" \
    --authority connected --epoch "$EPOCH"
) >"$PRIVATE/early-import.log" &
import_pid=$!

python3 "$example" prepare --source "$SOURCE" --git-commit "$COMMIT" \
  --path shared.txt --state "$state" --tenant "$TENANT" --repository "$REPOSITORY" --epoch "$EPOCH"

# Two trusted demonstration tasks. Each receives only its own working path.
(cd "$state/workspaces/a" && printf 'limit=20\n' >shared.txt) &
pid_a=$!
(cd "$state/workspaces/b" && printf 'limit=30\n' >shared.txt) &
pid_b=$!
wait "$pid_a"
wait "$pid_b"
python3 "$example" capture --state "$state"
# Both tasks have stopped; their captured results survive removal of these directories.
rm -r -- "$state/workspaces/a" "$state/workspaces/b"
wait "$import_pid"

python3 "$example" submit --state "$state" --treeharbor "$(command -v treeharbor)" \
  --socket "$SOCKET" --credential-file "$AGENT_CREDENTIAL" --profile-digest "$PROFILE" \
  --pack "$PRIVATE/early-pack" --import-state "$PRIVATE/early-upload.json"
```

The final JSON identifies both runs, changes, their common base revision and snapshot, and two result snapshots. The contexts close after acceptance; rerun `submit` with the same files after an uncertain response. When import fails, retain the private task directory and repair or retry the exact original admission. The controller checks the signed client's import journal against the complete pack manifest, repository scope and epoch. It reads the admitted file back and verifies the native base, snapshot, original bytes and mode before submitting either edit for its run.

The file views contain raw Git blob bytes, including in repositories with checkout filters or archive attributes. This example supports one existing regular or executable root-level file up to 1 MiB. Use it for jobs that actually require only that path. It rejects symlinks, extra files and deletions. The caller must stop and fence every writer before capture. The two shell commands above are trusted fixtures. For untrusted workers, pass only each task's own view into your execution sandbox and keep the Git repository, service socket, credentials and controller journal outside it.

TreeHarbor records `origin: external_api` and `execution_observed: false`. Import still incurs full native admission costs. Measure time to both first writes and to both retained changes, and use an equally sparse Git baseline. A whole-repository build needs a different workspace profile.
