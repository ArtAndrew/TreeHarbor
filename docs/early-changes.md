# Save two Git-based ChangeSets before importing history

An operator can stop two workers and release their disks as soon as the service acknowledges the pair. TreeHarbor stores both changed files in PostgreSQL with their ChangeSet and run IDs, pinned Git parent, path, modes and result tree IDs. A new controller can retrieve both using either ChangeSet ID while the history import is still running. [Run the example](../examples/early-tree/README.md) · [Timing and crash test](benchmarks/early-changesets-v043.md).

## What the receipt means

| Milestone | What the operator can do |
| --- | --- |
| Local capture | Release the working views if the controller's private state is retained. |
| Server receipt, `awaiting_base` | Discard both workers and the controller directory. Keep either original ChangeSet ID and access to the pinned Git history. A retry with the original IDs and inputs recovers the pair. |
| Native version 1 | Use the existing native validation and draft PR path. The two ChangeSet IDs stay the same. Each version has its own run, operations and snapshot. |

The early result is an ordinary Git **tree ID**, computed from the pinned commit and the edit. The endpoint hashes the original commit, each directory down to the declared file and the file’s original bytes. It then replaces that entry and calculates the changed trees back to the root. Unchanged entries keep their original Git IDs. The receipt covers this file replacement. It makes no assertion about a GitHub branch or CI result. The original history must still be available for native import and full Git export.

## Local API, version 1

The trusted controller uses `POST /v1/changes/early` over the service's Unix socket. A credential needs both `workspace.write` and `change.write` in the same repository. Save and recovery use the same principal, repository and Connected epoch. Keep this bearer credential outside the workers. The CLI fills in `version`, `tenant` and `repository` from the credential and rejects conflicting values.

The `save` request carries a Git commit ID (`git:sha1:…` or `git:sha256:…`), path, original mode, `original_hex`, `proof` and two tasks labelled `a` and `b`. The proof contains the raw commit body in `commit_hex` and raw tree bodies in `trees_hex`, starting with the root. Each task supplies distinct workspace, run, upload and ChangeSet UUIDs, the new mode and `edited_hex`. All byte strings use lowercase hex. Modes are `100644` or `100755`. Save requires a change. The response contains the base Git tree, each lane’s result tree and SHA-256 digest of its edited bytes. Recovery also returns the original and edited bytes.

Here is a complete [example request](../examples/early-tree/early-change-v1.json) for the file `f`. The base Git tree is `c8aeb034b6b1d3f1d84cc0545c83f3a1b0ea9115`. The result trees for `left\n` and `right\n` are `cbe0ee8c3a7453f61a3b82cf8a6b9a2a5a8f14e6` and `f9195dfeffe02ae1327ffc7d0255b47f0a350f46`. This fixture uses fixed UUIDs for reproducibility. Generate fresh UUIDs once per real task and persist them in your scheduler before launch.

On a configured test repository at epoch 1, set `PRIVATE` to a private directory, and `SOCKET` and `CREDENTIAL` to your configured socket and credential file. Run from the source or installed package directory.

```sh
umask 077
install -m 600 examples/early-tree/early-change-v1.json "$PRIVATE/save.json"
treeharbor client --socket "$SOCKET" --credential-file "$CREDENTIAL" early-change --request "$PRIVATE/save.json"
printf '%s\n' '{"method":"get","epoch":1,"changeset":"00000000-0000-0000-0000-000000000004"}' > "$PRIVATE/get.json"
treeharbor client --socket "$SOCKET" --credential-file "$CREDENTIAL" early-change --request "$PRIVATE/get.json"
```

A repeated save after a lost reply returns the existing pair if its immutable inputs match. An ID collision with different inputs is rejected. Keep each original or edited file at or below 1 MiB, the decoded proof at or below 512 KiB, and the JSON request at or below 8 MiB. The wire operation is limited to two edits of one existing regular file. The example workspace accepts up to 16,384 entries and 128 MiB of file contents. A controller using the wire API directly should enforce comparable input limits. Later native verification has its own cap of 16,386 unique snapshot objects, 65,536 edges and 160 MiB of encoded objects. A larger snapshot can leave an acknowledged edit pending and retrievable by ID. Full native workspaces support broader tasks.

PostgreSQL retains the original and edited bytes after native acceptance, so budget for them in database storage and backups. The service limits outstanding pending changes to 256 per principal, repository and authority epoch. Recovery requires the same principal in the active epoch. During promotion the service checks the imported Git tip and reconstructs the source and result Git trees from native objects. If a controller binds its reserved run to an inconsistent imported snapshot, promotion stops. The controller can still retrieve the saved files before repairing the import or opening a replacement run.
