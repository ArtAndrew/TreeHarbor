# Edit one file while a Git commit is being imported

This experimental controller gives two tasks writable copies of one file from a pinned, locally available Git commit. They can edit while the controller imports the full history. Each edit becomes a separate retained ChangeSet after admission. For service-backed retention while history is still loading, use the [full-tree workflow](../early-tree/README.md).

On a GitHub-hosted AMD64 runner, two scripted jobs finished their edits in **0.088 s** while the database still had no accepted base. The signed 0.1.39 service accepted the base at **1.886 s** and retained both edits by **2.164 s**. A Git-only control projecting the same file took **0.036–0.037 s** for the two edits and **0.047–0.051 s** to save both Git refs. The input was already local. Each task needed one file from a 1,537-file repository. [Run and Git exports](https://github.com/ArtAndrew/TreeHarbor/actions/runs/46742007199) · [Raw observations](../../docs/benchmarks/early-one-file-20261201.json).

To reproduce it in a fork, open **Actions → Pinned early checkout and retained changes → Run workflow**. The runner installs the signed package, starts disposable PostgreSQL and checks both Git histories after deleting the working files.

Run the commands from a checkout of this repository with Python 3.8+, Git and the [signed Linux package](../../docs/try-treeharbor.md). The example works with 0.1.39-alpha.1. To build the CLI from this checkout, use `cargo build --locked --release -p treeharbor-service` and add `$PWD/target/release` to `PATH`.

Use a [configured Connected service](../../docs/connected-pr-preview.md) on a disposable repository. Set `SOURCE` to a trusted local Git repository, `COMMIT` to the full commit hex held by an operator-controlled ref, and `PRIVATE` to an absolute, new owner-only working directory (0700). Set `SOURCE_REF` to that full ref name and keep it pointing to the same commit until capture and import complete. The commit must contain a root-level `shared.txt`, initially `limit=10`. Supply the service's `TENANT`, `REPOSITORY` (UUID), `EPOCH`, `SOCKET` and `PROFILE` (digest of a registered full profile, or a sparse profile that includes `shared.txt`). The importer needs `repository.write` in `IMPORT_CREDENTIAL`; the external controller needs `read`, `workspace.write` and `change.write` in `AGENT_CREDENTIAL`.

```sh
set -eu
umask 077
example=examples/early-checkout/controller.py
state="$PRIVATE/early-task"
format=$(git -C "$SOURCE" rev-parse --show-object-format)
(
  test "$(git -C "$SOURCE" rev-parse --verify "${SOURCE_REF}^{commit}")" = "$COMMIT" &&
  git -C "$SOURCE" bundle create "$PRIVATE/early.bundle" "$SOURCE_REF" &&
  treeharbor git-import --bundle "$PRIVATE/early.bundle" --commit "git:$format:$COMMIT" \
    --output "$PRIVATE/early-pack" &&
  treeharbor client --socket "$SOCKET" --credential-file "$IMPORT_CREDENTIAL" \
    source-import --pack "$PRIVATE/early-pack" --state "$PRIVATE/early-upload.json" \
    --authority connected --epoch "$EPOCH"
) >"$PRIVATE/early-import.log" &
import_pid=$!
trap 'wait "$import_pid" || :' EXIT

python3 "$example" prepare --source "$SOURCE" --git-commit "$COMMIT" \
  --path shared.txt --state "$state" --tenant "$TENANT" --repository "$REPOSITORY" --epoch "$EPOCH"

# Run the two trusted fixture steps in different directories.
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
trap - EXIT

python3 "$example" submit --state "$state" --treeharbor "$(command -v treeharbor)" \
  --socket "$SOCKET" --credential-file "$AGENT_CREDENTIAL" --profile-digest "$PROFILE" \
  --pack "$PRIVATE/early-pack" --import-state "$PRIVATE/early-upload.json"
```

The final JSON contains two run IDs, two ChangeSet IDs, their common base and two result snapshots. The controller verifies the scoped import journal, checks the service's repository and epoch and compares admitted bytes and mode against the Git preimage. It closes each external context after saving its change.

If `prepare` loses its response, repeat it with the same arguments and pinned Git source. It returns the original workspace paths and preserves task IDs and edits. Concurrent preparations of that pair share the published state. After capture, continue with `submit`. An interrupted older controller can leave a state directory without `intent.json`. Keep that directory, start in a fresh state directory and copy any intended edits from the old views before capture.

An abruptly killed controller can leave a private `.treeharbor-prepare-*` staging directory beside the published state. Once all preparation processes using that parent have exited, these temporary directories can be removed. Agent views and journals live under the explicit `--state` path.

If admission fails, keep the captured files and resume the same `source-import` with its original pack and state. A failed conversion requires a fresh pack directory built from the same commit. After a lost submission or close response, repeat `submit` using the same controller state, pack, journal, profile and owner. Its request keys and both ChangeSet IDs survive restart.

The file views contain raw Git blob bytes, including in repositories with checkout filters or archive attributes. The editable path must be an existing regular or executable root-level file up to 1 MiB. The controller rejects symlinks, undeclared files and deletions. Stop and fence every writer before capture. The two shell commands above are trusted fixtures. For untrusted workers, pass only each task's own view into your execution sandbox and keep the Git repository, service socket, credentials and controller journal outside it.

## Edit a file using a pinned configuration

For example, a migration may edit `shared.txt` using limits in `policy.json`. Add `--input policy.json` to the `prepare` command above. Both tasks get the two files from the same commit. Each writes its own `shared.txt`. Use `capture` and `submit` as above. Choose the full workspace when the task needs other files, nested paths or Git checkout transformations.

The trusted controller must already have permission to disclose **both** paths to each worker before projecting them from local Git. A delivery profile selects the files to materialize. Repository credentials govern source access. For untrusted workers, mount the input read-only in the external sandbox. The local copies have mode 0400 (0500 for executable input). A process that owns a file can change its permissions. Capture checks its final bytes and permissions after all writers have stopped.

The additional input follows the same file type and 1 MiB limit as the editable path. Submission reads both baselines through the assigned profile and verifies their raw bytes and Git modes. The exported change contains only the edit to the target. A sparse delivery profile must include both paths. The [early checkout workflow](https://github.com/ArtAndrew/TreeHarbor/actions/workflows/early-checkout.yml) exercises the two-file example separately from the timed one-file benchmark and saves its Git export results in `early-input-result.json`.

The private controller journal for the one-file command retains its original unversioned fields. Using `--input` writes `version: 2` and an `input` object with `path`, Git `mode` (100644 or 100755 as a string) and hex `preimage_sha256`. A retry must use the same input selection and scoped task state. Continue a two-file pair with a controller that understands version 2.

If the delivery profile omits a task file, submission stops before creating either run. Select the correct registered profile and repeat the command. Once admission starts, the retained operation keys bind the original profile. [External context lifecycle](../../docs/external-api-runs.md).

TreeHarbor records `origin: external_api` and `execution_observed: false`. Import still incurs full native admission costs. Measure time to both first writes and to both retained changes, and use an equally sparse Git baseline. A whole-repository build needs a different workspace profile.
