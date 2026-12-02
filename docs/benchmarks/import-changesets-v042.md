# Saving two ChangeSets from TreeHarbor’s own Git history

Two workers read `Cargo.toml` and independently edit `crates/service/src/main.rs`. Both start at the same local Git revision, with 311 commits and 1,414 tracked files. Each TreeHarbor worker sees the full source tree and captures its edit to the declared path. The file-only views omit Git metadata. The service needs the complete native base to accept those edits as ChangeSets. [Git fixture](https://github.com/ArtAndrew/TreeHarbor/commit/d170e13a3236e025dbddb0c6deed8d708a02e0e1) · [Early workspace guide](../../examples/early-tree/README.md)

## Time from task start to a saved change

| Elapsed from task start, seconds | Signed 0.1.41 | 0.1.42 release build | Git 2.56.1 worktrees |
| --- | ---: | ---: | ---: |
| Both workers edited the file | 0.226–0.228 | 0.198–0.214 | 0.081–0.082 |
| Both edits captured on the controller | 0.572–0.601 | 0.555–0.568 | — |
| Both native ChangeSets or both Git branch commits saved | 63.95–87.42 | **10.72–11.03** | **0.213–0.221** |

The paired runs cut time to two saved ChangeSets by **83–87%**. Once the service had registered the imported revision, submitting both changes took **0.43–0.44 s** in either version. Almost all the improvement came from admitting the base faster. Git started with the history in its own object store and reached durable branch commits first. TreeHarbor converted that history into an empty native store in each trial. The local mirror and warm OS cache were common to both systems. The ranges show the two observations per system on one ARM64 runner. [Candidate build and benchmark](https://github.com/ArtAndrew/TreeHarbor/actions/runs/46951082649) · [Raw samples, build hashes and exported heads](import-changesets-0.1.42-preflight-arm64.json)

In a separate trial on the same runner, the importing client was killed with **256 objects stored and zero native bases registered**. After removal of both views and a service restart, both ChangeSets were saved by **11.33 s**. Retrying submission returned the same two identities. Both Git exports passed integrity checks and their edits matched the expected contents by **45.16 s**, measured from the original start. [Fault and Git export evidence](import-changesets-0.1.42-preflight-arm64.json)

## Where 0.1.41 spent the time

On 2 December 2026 a GitHub-hosted ARM64 runner using signed 0.1.41 built a bundle from the local Git mirror and converted it to a native pack in **4.12 s**. Importing that completed pack into a fresh store took another **66.30 s**. Its 7,946 objects came from the entire reachable history. A second fresh import timed individual HTTP requests on the local socket. It took **67.06 s**, including **65.02 s** in requests. Nearly two thirds of the request time went to uploading one directory at a time. The final request that registered the revision took **7 ms**. [Profile run](https://github.com/ArtAndrew/TreeHarbor/actions/runs/46952158944) · [Raw observations](import-profile-0.1.41-arm64.json)

| Data request in 0.1.41 | Requests | Objects | Cumulative HTTP time |
| --- | ---: | ---: | ---: |
| Directory | 2,910 | 2,910 | 42.66 s |
| Snapshot, change operations or native commit | 933 | 933 | 13.09 s |
| Blob batch | 430 | 4,005 | 8.01 s |
| Single blob | 98 | 98 | 1.23 s |

Those 4,371 data requests repeatedly entered the service's authorization and storage transactions. During the direct import PostgreSQL counted **326,020 SQL statements**, including **17,490 commits**. It spent 7.51 s executing statements and 6.86 s planning them. A third fresh import traced storage syncs. The service made **24,364 `fsync` calls**, consuming 17.00 cumulative thread-seconds. Tracing increased that run's wall time to 118.19 s. The table uses the lighter HTTP-only run. SQL and storage times overlap the request times. An earlier independent profile also found directories dominant, with 66% of request time under full tracing. [Earlier traced run](https://github.com/ArtAndrew/TreeHarbor/actions/runs/46948578107)

Version 0.1.42 can carry blobs, directories and their dependent history records in one bounded request. The server verifies object identity, dependency order and upload scope. It reserves a batch, writes its contents durably, and then records the complete batch in PostgreSQL. This cuts the number of authorization, reservation and publication cycles on the path from the completed pack to the first saved changes.

## Reproduce the measurements

Run **Actions → Compare cold ChangeSet admission with 0.1.41 and Git → Run workflow** to compare two signed packages. The job starts four fresh stores and runs 0.1.41, the candidate, the candidate again and 0.1.41. It brackets them with two Git controls using local, full-file linked worktrees and `core.fsync=all` for both workers’ commits. All six samples share the local mirror and the runner’s warm filesystem cache. Each timer starts before workspace creation. TreeHarbor’s timer includes building the bundle, converting history, capturing the edits and saving both changes. Git’s ends when both commits exist on their branches. Workspace cleanup has its own timer. Network fetch, installation, service provisioning, CI and review are outside these measurements. [Comparison workflow](../../.github/workflows/import-comparison.yml) · [Trial code](../../scripts/ci/early-tree-proof.py)

A separate candidate trial interrupts the importing client with `SIGKILL` after PostgreSQL records complete objects but before it registers the base revision. It removes both working views, restarts the service, resumes the same upload and submits the two captured edits twice. The test checks the run and ChangeSet counts, discards the original capture and pack, then exports each change. Each Git export must pass `git fsck --strict --full`, have the original commit as its parent and contain the expected file contents.

For the admission profile, open **Actions → Profile signed source admission → Run workflow** and select the signed release tag. The runner uses a local mirror, an ext4 object store and a fresh PostgreSQL database for each treatment. Network transfer, deployment and worker setup are outside these import timings. The downloadable artifact contains request counts by type and HTTP status, server sync calls and SQL timing by statement class. [Profiler](../../scripts/ci/import-profile.py) · [Workflow](../../.github/workflows/import-profile.yml)
