# Changing the base commit for four parallel workers

On an 8,195-file fixture, changing eight files caused the ordinary TreeHarbor image builder to read 8,262 objects. With the opt-in revision cache the builder read 76 objects and copied 33,521,757 bytes from verified local file data. Both produced a new independent workspace image with all the expected paths, bytes and modes. The cache occupied 34,594,816 additional bytes at the end of each run.

| Elapsed time until all four workers read their file | Previous TreeHarbor | Candidate with revision cache | Git mirror + worktrees, candidate-paired |
| --- | ---: | ---: | ---: |
| Cold, including initial import or mirror | 6.52–6.82 s | 6.61–6.85 s | 0.49–0.50 s |
| First batch on the next commit | 2.49–2.51 s | 2.30–2.41 s | 0.32–0.33 s |
| Median repeat on an existing image | 0.21–0.22 s | 0.20–0.21 s | 0.34 s |
| Total on two commits, 13 batches | 11.36–11.71 s | 11.21–11.61 s | 4.53–4.56 s |

TreeHarbor spent less time preparing the revision change and won the repeat batches. Git finished the whole sequence first. The candidate combined grouped reads during native import and a local cache for the COW builder. Initial cache construction cost time and space. This comparison does not isolate a speedup from grouped reads alone.

## What happens on TreeHarbor's own history?

Four workers each opened `crates/service/src/main.rs`. The parent contained 1,414 files and 311 commits. Its child changed 36 paths and contained 1,426 files. The same two binaries ran in the same A/B/B/A order. The ranges cover the two runs for each variant.

| Until all four workers read the file | Previous TreeHarbor | Candidate with revision cache | Git mirror + worktrees, candidate-paired |
| --- | ---: | ---: | ---: |
| Cold, including initial import or mirror | 60.28–60.83 s | 59.64–60.53 s | 0.134–0.137 s |
| First batch on the next commit | 5.66–5.87 s | 5.68–5.70 s | 0.114–0.120 s |
| Median repeat on an existing image | 0.173 s | 0.177 s | 0.108–0.110 s |
| Total on two commits, 13 batches | 68.02–68.60 s | 67.28–68.18 s | 1.499–1.505 s |

Git finished first at every stage on this repository. TreeHarbor spent 54.91–55.81 s admitting the initial history to its native store, plus 4.10 s converting it from Git. On the next commit, the image builder fetched 266 objects from the store, down from 1,373, reused 16,133,727 bytes of local data and occupied 17,477,632 additional bytes on disk. These savings had little effect on the elapsed time for a worker. For teams using this repository shape primarily to open local workspaces, Git worktrees were quicker even with both TreeHarbor images ready.

[Completed run on TreeHarbor history](https://github.com/ArtAndrew/TreeHarbor/actions/runs/46896169155) · [Raw reports and binary digests](revision-cache-treeharbor-history-arm64-20261202.json) · [Measured revision change](https://github.com/ArtAndrew/TreeHarbor/compare/d170e13a3236e025dbddb0c6deed8d708a02e0e1...20fa5ec3442c44c94100816867fb5dc394a91868)

## Reproduce the comparison

Open **Actions → Cold import and four parallel workspaces → Run workflow** on your fork. Pick the synthetic fixture, enable the candidate revision cache, and use baseline commit `20fa5ec3442c44c94100816867fb5dc394a91868`. The two builds run in A/B/B/A order on a single four-vCPU ARM64 runner. Every run creates a new database schema, storage, Git mirror and ext4 volumes. Both systems start with the source repository already local. Page cache is uncontrolled. TreeHarbor workspaces contain files. Detached Git worktrees include Git metadata and use two checkout workers. Setup and first reads are timed, cleanup is recorded separately. No builds, model calls, CI wait or GitHub publication are in these numbers.

Select the `treeharbor-history` fixture to run the second comparison. Six batches use the parent, six the child, and one returns to the parent. The harness verifies all four workspaces each time. The previous and candidate binaries each ran twice, for 416 workspace observations per fixture across both systems. These measurements do not establish p95 or total cost for a customer's workload. Mount and disk requirements are in the [node guide](../experimental-cow.md#reusing-file-contents-between-revisions-experimental).

[Completed GitHub run](https://github.com/ArtAndrew/TreeHarbor/actions/runs/46888574602) · [Raw reports and binary digests](revision-cache-arm64-20261202.json) · [Previous importer comparison](cold-source-arm64-20261201.md)
