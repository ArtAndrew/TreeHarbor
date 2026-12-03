# How soon can two workers hand off their edits?

Two workers start from the same commit in TreeHarbor's own Git repository. Each reads `Cargo.toml` and appends a different line to `crates/service/src/main.rs`. The source snapshot contains 1,414 files and has 311 commits of history. [Pinned Git revision](https://github.com/ArtAndrew/TreeHarbor/commit/d170e13a3236e025dbddb0c6deed8d708a02e0e1)

## What the clock measures

- **First durable service receipt.** In 0.1.43 the service can save the two edited files, their run and ChangeSet IDs and their expected Git result trees before it has imported the history. Each ChangeSet is then `awaiting_base`. An operator can recover both files using either ID after the controller and its workspaces disappear. In 0.1.42 the controller could save its captures locally before import. The first copy recoverable from the service arrived at native submission.
- **Native version ready.** Once the exact base arrives, the submission is checked against it and gets native version 1. This is the first point at which a native version exists for validation or publication.
- **Git control.** The timer starts before both `git worktree add --no-checkout -b <branch> <path> <commit>` registrations. We register the worktrees in sequence, then run `git reset --hard <commit>` concurrently in both. Both workers edit the file, then run `git add` and `git commit` with `core.fsync=all` and `core.fsyncMethod=fsync`. The timer stops when both commits return. Both branches must still contain the expected changes after cleanup.

## Method

One GitHub-hosted Linux ARM64 runner uses a local, warm Git mirror and an ext4 filesystem. Separate native trials start with a running service, a fresh PostgreSQL database and a fresh object store. The timer starts before workspace preparation. History bundling, conversion and import run concurrently with the two edits. The order is Git, 0.1.42, candidate, candidate, 0.1.42, Git. Each Git result tree is checked against the corresponding early receipt. Network fetch, provisioning, model execution, CI and review are outside these timings. Two samples per version show the spread on this runner.

The separate crash trial requires positive import progress and zero registered native bases. It replays the early submission, checks the stored file hashes in PostgreSQL and verifies that requesting a GitHub projection of the pending change fails. The test kills the importer, removes both workspaces and the entire controller pair directory, kills the service and PostgreSQL, and restarts the database and service on their original storage. The recovery command receives one previously allocated ChangeSet ID. It must return both exact edits before import resumes. The original history upload then finishes, submission is retried and exactly two native versions must remain. The controller files and source pack are removed before exporting to Git. Both exports must pass `git fsck --strict --full` and match the pinned parent, path, file mode, edited bytes and independently computed Git trees. The drill covers process crashes with intact database storage.

## Run the comparison

Open **Actions → Save two ChangeSets before import and recover them after a crash → Run workflow** and select the signed candidate tag. The previous package is fixed at `v0.1.42-alpha.1`. The job summary separates durable receipts from native version times. Download `early-changeset-comparison` for each individual observation and the exported commit IDs. The disposable job needs no GitHub App or model credentials. [Workflow](../../.github/workflows/early-changeset.yml) · [Trial code](../../scripts/ci/early-tree-proof.py) · [0.1.42 import benchmark](import-changesets-v042.md)
