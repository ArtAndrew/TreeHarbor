# How soon can two workers hand off their edits?

Two workers start from the same commit in TreeHarbor's own Git repository. Each reads `Cargo.toml` and appends a different line to `crates/service/src/main.rs`. The source snapshot contains 1,414 files and has 311 commits of history. [Pinned Git revision](https://github.com/ArtAndrew/TreeHarbor/commit/d170e13a3236e025dbddb0c6deed8d708a02e0e1)

## Timings on the same runner

| From task start, seconds | Signed 0.1.42 | 0.1.43 release build | Git 2.56.1 worktrees |
| --- | ---: | ---: | ---: |
| Both workers wrote the edited file | 0.209 | 0.209–0.218 | 0.080–0.082 |
| Both edits saved by the service or committed to Git branches | 10.84–11.11 | **0.590–0.599** | **0.212–0.216** |
| Both native versions ready for validation or publication | 10.84–11.11 | 10.79–11.01 | — |

With 0.1.42, both files were already captured on the controller's disk by 0.560 s. In the paired trials 0.1.43 reduced the wait for a **service-backed copy by 94.5–94.7%**. That first receipt included both exact Git result trees. Each change still waited for its native base before it could enter review. [Candidate run and logs](https://github.com/ArtAndrew/TreeHarbor/actions/runs/47104571875) · [Raw timings, binary hashes and both export identities](early-changesets-0.1.43-preflight-arm64.json)

In the separate fault trial, both ChangeSets were durable by **0.583 s**. At interruption, 256 history objects had been stored and zero base revisions registered. Following both service and database restart, reading back the pair by one ID returned the two exact edits. They reached native version 1 by **14.39 s**. Retrying left precisely two versions. Both final exports passed the independent Git checks by 47.20 s, measured from the original task start.

## What the clock measures

- **First durable service receipt.** In 0.1.43 the service can save the two edited files, their run and ChangeSet IDs and their expected Git result trees before it has imported the history. Each ChangeSet is then `awaiting_base`. An operator can recover both files using either ID after the controller and its workspaces disappear. In 0.1.42 the controller could save its captures locally before import. The first copy recoverable from the service arrived at native submission.
- **Native version ready.** Once the exact base arrives, the submission is checked against it and gets native version 1. This is the first point at which a native version exists for validation or publication.
- **Git control.** The timer starts before both `git worktree add --no-checkout -b <branch> <path> <commit>` registrations. We register the worktrees in sequence, then run `git reset --hard <commit>` concurrently in both. Both workers edit the file, then run `git add` and `git commit` with `core.fsync=all` and `core.fsyncMethod=fsync`. The timer stops when both commits return. Both branches must still contain the expected changes after cleanup.

## Method

One GitHub-hosted Linux ARM64 runner uses a local, warm Git mirror and an ext4 filesystem. Separate native trials start with a running service, a fresh PostgreSQL database and a fresh object store. The timer starts before workspace preparation. History bundling, conversion and import run concurrently with the two edits. The order is Git, 0.1.42, candidate, candidate, 0.1.42, Git. Each Git result tree is checked against the corresponding early receipt. Network fetch, provisioning, model execution, CI and review are outside these timings. Two samples per version show the spread on this runner.

The separate crash trial requires positive import progress and zero registered native bases. It replays the early submission, checks the stored file hashes in PostgreSQL and verifies that requesting a GitHub projection of the pending change fails. The test kills the importer, removes both workspaces and the entire controller pair directory, kills the service and PostgreSQL, and restarts the database and service on their original storage. The recovery command receives one previously allocated ChangeSet ID. It must return both exact edits before import resumes. The original history upload then finishes, submission is retried and exactly two native versions must remain. The controller files and source pack are removed before exporting to Git. Both exports must pass `git fsck --strict --full` and match the pinned parent, path, file mode, edited bytes and independently computed Git trees. The drill covers process crashes with intact database storage.

## Run the comparison

To reproduce this on your own GitHub runner allocation, fork the repository and enable Actions in the fork. Open **Actions → Save two ChangeSets before import and recover them after a crash → Run workflow** and enter the signed candidate tag. Both packages come from the official TreeHarbor release. The previous version is fixed at `v0.1.42-alpha.1`. The job summary separates durable receipts from native version times. Download `early-changeset-comparison` for each individual observation and the exported commit IDs. The disposable job needs no GitHub App or model credentials. [Workflow](../../.github/workflows/early-changeset.yml) · [Trial code](../../scripts/ci/early-tree-proof.py) · [0.1.42 import benchmark](import-changesets-v042.md)
