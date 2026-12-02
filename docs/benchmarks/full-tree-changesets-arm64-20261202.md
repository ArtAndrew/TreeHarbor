# Two full workspaces from TreeHarbor's Git history

Two independent workers read `Cargo.toml` and edit `crates/service/src/main.rs` at [the same commit](https://github.com/ArtAndrew/TreeHarbor/commit/d170e13a3236e025dbddb0c6deed8d708a02e0e1). The comparison stops the startup clock when **both writes** have completed. Each task appends its own marker. The persistence clock stops when **both** native ChangeSets or Git branch commits have been acknowledged. The controller also records a local capture receipt that can be replayed after import failure.

| From task start | TreeHarbor, clean import | Cached Git worktrees |
| --- | ---: | ---: |
| Both workers have edited the file | 0.238 s | 0.080–0.083 s |
| Both edits captured on the controller's disk | 0.590 s | — |
| Both native ChangeSets or Git branch commits recorded | 76.602 s | 0.219–0.250 s |

The signed 0.1.40 binary admitted a fresh full base after **76.226 s** on the same machine. That is a lower bound on the previous full-tree time to first edit; that leg measured the admission receipt. Its root-file example could already start early on a narrower task. The new path moves full-tree edits ahead of admission and leaves history conversion and storage on the path to a native ChangeSet.

## Where the minute goes

The 0.1.40 full path converted the Git bundle into a native pack by **4.36 s** and received its admission receipt at **76.23 s**. The clean early path completed the pack at **4.53 s**, received the same native base at **76.11 s**, and received both ChangeSets by **76.60 s**. The importer still took about 72 seconds after pack conversion. Early materialization moves that wait past the first edits.

## What survived the crash

On a second fresh store, both edits finished at 0.235 s and were captured at 0.568 s. The test killed the importer with `SIGKILL` after 26 upload items were complete, with zero published bases. The controller unmounted and deleted both views and their layers. After a service restart the upload resumed from the original journal. The service recorded two ChangeSets by 74.508 s. Replaying submission left one base, two runs, two ChangeSets and two versions in the database.

After deleting local capture and import data, the test separately exported each ChangeSet, checked its parent, exact edited path, mode and contents, and ran `git fsck --full --strict` on each history. Both exports were verified by 125.349 s. The clean and recovered paths produced identical result snapshots.

## Reproduce the comparison

Open **Actions → Full-tree early edit, import recovery and Git worktrees → Run workflow**. Choose the signed 0.1.41-alpha.1 package. Each run publishes `full-tree-recovery-and-worktrees`, containing individual write times, persisted IDs, Git commit IDs, import timing, cleanup and export observations. [Workflow](../../.github/workflows/early-tree.yml) · [Measured run](https://github.com/ArtAndrew/TreeHarbor/actions/runs/46932364731) · [Permanent raw JSON](full-tree-changesets-arm64-20261202.json).

One GitHub-hosted ARM64 Linux runner used an ext4 filesystem, a local Git mirror and warm OS page cache. The configured service and empty PostgreSQL database and object store were ready before timing. The Git control created two full linked worktrees concurrently, wrote the same edits, committed to separate branches with object and ref fsync, removed the worktrees and verified both commits. It ran before and after the TreeHarbor measurements. Source views in TreeHarbor contained all tracked files and no private Git metadata. Each task could edit one declared file. Builds, network fetch and initial provisioning were outside these intervals. Each TreeHarbor condition ran once; the Git range is the two observations.

The branch rehearsal used the candidate's controllers and verified 0.1.40 binaries; this release changes the controller and keeps the native source and ChangeSet protocol. The release notes link the independent rerun from the signed 0.1.41 package.
