# Cold source import on GitHub-hosted ARM64

Four concurrent workspaces read a file from an 8,195-file, 32 MiB repository. The candidate reduced first-batch time by 39–41% in two paired measurements. Git had the shortest cold start and the best total across 13 batches. TreeHarbor was faster on repeat batches.

| Four parallel workspaces | Previous TreeHarbor | Optimized TreeHarbor | Git mirror + worktree |
| --- | ---: | ---: | ---: |
| First batch, including setup | 11.08–11.71 s | 6.79–6.92 s | 0.49 s |
| First batch on the changed commit | 2.60–2.67 s | 2.51 s | 0.31–0.35 s |
| Repeat batch, median in each run | 0.22–0.23 s | 0.22–0.23 s | 0.32–0.34 s |
| Total, 13 batches | 16.04–16.80 s | 11.70–11.87 s | 4.33–4.57 s |

Each column gives the lower and upper result across two runs. The Git column uses the control in the optimized runs. The table below includes all four Git controls.

## What was measured

The baseline used the 0.1.39 implementation. The candidate combined a larger negotiated source batch, concurrent durable file syncs and reuse of the verified packed file during publication. These were optimized development builds. Each raw report records the SHA-256 of the executable it measured.

One 4-CPU Linux ARM64 runner built both optimized musl binaries before timing. Each repetition started with a fresh PostgreSQL schema, local object store, workspace volumes and Git mirror. The input Git repository was already local. We did not flush the OS page cache. TreeHarbor prepared writable, file-only copy-on-write workspaces. Git used a local mirror and detached worktrees with Git metadata and two checkout workers. Both systems used the same four workspace volumes.

The timer includes the mirror for both systems. TreeHarbor also converted the Git bundle, admitted its native graph and built its first filesystem image. Each batch ends after all four workspaces read a pinned file. Six batches used the parent revision, six used a child that changed eight files, and the last batch returned to the parent. Every path, mode and file was verified in each workspace. Git HEAD and history were checked in each worktree. The raw observations record cleanup separately. Dependency installation, network fetch, builds, model calls and PR delivery were outside this test.

[Workflow and source](https://github.com/ArtAndrew/TreeHarbor/actions/runs/46738701030) · [Raw reports, binary hashes and host](cold-source-arm64-20261201.json) · [Earlier two-CPU measurements](../benchmark-preparation.md#packed-git-import-with-four-parallel-workspaces)

To repeat the experiment, open **Actions → Cold import and four parallel workspaces → Run workflow** on your fork. Select the candidate branch and enter the baseline commit. Download `cold-import-comparison` from the completed run to inspect the four raw reports. The workflow uses a standard GitHub-hosted ARM64 runner.

## Four runs in execution order

Elapsed seconds until all four tasks read a file, with 8,195 files and two source revisions.

| Run | System | Parent Git conversion | Parent admission | First batch + setup | Child first + setup | Median repeat | Total, 13 batches + setup |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| baseline-1 | treeharbor | 1.204 | 8.880 | 11.710 | 2.672 | 0.227 | 16.798 |
| baseline-1 | git-worktree | — | — | 0.508 | 0.335 | 0.324 | 4.416 |
| candidate-1 | treeharbor | 1.109 | 4.147 | 6.916 | 2.506 | 0.227 | 11.869 |
| candidate-1 | git-worktree | — | — | 0.487 | 0.350 | 0.343 | 4.565 |
| candidate-2 | treeharbor | 1.099 | 4.066 | 6.785 | 2.507 | 0.223 | 11.698 |
| candidate-2 | git-worktree | — | — | 0.494 | 0.313 | 0.319 | 4.326 |
| baseline-2 | treeharbor | 1.201 | 8.232 | 11.077 | 2.601 | 0.219 | 16.039 |
| baseline-2 | git-worktree | — | — | 0.483 | 0.322 | 0.322 | 4.346 |

Git includes its worktree metadata. TreeHarbor uses file-only workspaces. Filesystem caches are uncontrolled. Raw reports record cleanup separately. These timings end before agent execution, CI and pull request publication.

## Git conversion alone

A separate six-run test started each converter on the same local Git bundle. Keeping the validated packed file open across publication reduced the median from 1.186 s to 1.097 s, with three samples per build. All six conversions produced identical manifest and frame-file digests. Each exported back to the original Git commit and passed `git fsck --full --strict`. This measures conversion only. [Conversion run](https://github.com/ArtAndrew/TreeHarbor/actions/runs/46738535606) · [All six samples](packed-conversion-arm64-20261201.json).
