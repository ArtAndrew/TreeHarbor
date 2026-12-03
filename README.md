# TreeHarbor

**Run parallel coding agents on your own workers. Keep every submitted patch after the workers are gone.**

Run two agents from one Git commit, even when both need to edit the same file. Each gets a writable workspace and its own ChangeSet. Once TreeHarbor acknowledges a submission, the worker can go away. Your team gets ordinary GitHub draft PRs with a trace back to the task that made each change.

Built for platform teams running migrations and maintenance across disposable workers. A cached Git worktree is a good starting point. TreeHarbor is useful when your team also needs to recover a worker’s submitted change, retry publication after a lost reply, or trace a PR to the task that produced it.

[**Try two agents on GitHub Actions**](#try-it-on-github-actions) · [**Install the signed Linux alpha**](docs/try-treeharbor.md) · [See the two real PRs](#two-tasks-one-file-two-pull-requests)

## Two tasks, one file, two pull requests

One task changed the memory per worker. A second changed the number of workers. Both edited `src/lib.rs` from the same commit. Both changes survived workspace cleanup and exported back to Git. You can inspect the actual diffs. [Memory change, PR #4](https://github.com/TreeHarbor/TreeHarbor-acceptance/pull/4/files) · [Worker-count change, PR #5](https://github.com/TreeHarbor/TreeHarbor-acceptance/pull/5/files)

[![A pinned commit feeds two workspaces. Each submission survives cleanup and opens its own GitHub draft PR.](docs/assets/connected-workflow.svg)](docs/demo.md)

In a second trial GitHub created a PR and the publisher lost the reply. The operator resumed the job and got back **the same PR number**. After cleanup, the exported commit still matched the PR head. [Retry and export evidence](docs/demo.md#retry-after-github-accepts-a-pr) · [36-second walkthrough](docs/demo.md)

## Try it on GitHub Actions

In your fork, two scripted agents edit one file. TreeHarbor lands the first change, surfaces the conflict, then requires a fresh check and review of the resolution. This demo runs in experimental **Standalone** and gives you a Git bundle to inspect. It needs no model key or GitHub App.

1. [Fork TreeHarbor](https://github.com/ArtAndrew/TreeHarbor/fork), open **Actions**, and enable workflows if prompted.
2. Choose **Try TreeHarbor** → **Run workflow** on `main`.
3. Open the finished run and download `treeharbor-two-agent-result`. Unzip it and inspect the retained history.

```sh
git clone --branch main history.bundle review
git -C review diff 'main^1' main -- same.txt
```

The diff goes from `alpha` to `alpha + beta`. [Inspect a sample without running the workflow](examples/standalone/README.md#inspect-a-sample-without-running-treeharbor)

## Run it with your agents

| Your task | Start here |
| --- | --- |
| Open GitHub PRs from two workers | **Connected.** [Install on Linux and configure a test repository](docs/try-treeharbor.md). [Run and resume a pair from one exact commit](examples/connected-pr/README.md#run-a-pilot-from-one-github-commit). |
| Start before history finishes importing | [Edit a nested file with the whole source tree available](examples/early-tree/README.md). With two edits to one existing file, the controller can [save both ChangeSets to the service](docs/early-changes.md) before the history arrives. One ChangeSet ID recovers both files. For root-level tasks, [project just the files they need](examples/early-checkout/README.md). |
| Keep your existing agent runtime | [Claim a task, download pinned source and submit changes over HTTPS](docs/remote-tasks-v1.md). |
| Manage branches and review on your own infrastructure | **Standalone, experimental.** [Run the overlap example locally](examples/standalone/README.md) or [restore a protected branch on another host](docs/standalone-host-recovery.md). |

If you run a pilot, time your first draft PR and repeat the task on a second commit. Include your repository size, worker count, Git baseline and the first step that needed help. [Share a pilot result](https://github.com/ArtAndrew/TreeHarbor/discussions/144)

**Linux alpha.** Signed packages are available for AMD64 and ARM64. Start with a test repository. Connected needs PostgreSQL, an object store, a node and a GitHub App. The reference deployment uses gVisor to isolate agent processes. Only the publisher holds the GitHub App credential. [Deployment diagram](docs/connected-pr-preview.md#system-layout) · [Release history](https://github.com/ArtAndrew/TreeHarbor/releases)

## When can the workers go away?

On a fresh repository, two workers can now hand their edited file back to TreeHarbor while the original Git history is still importing. The service returns a ChangeSet ID and the expected Git tree for each edit. Even if the workers and controller disappear together, a replacement controller can recover both edits from the service using either ID. Validation and publication open after TreeHarbor verifies the imported native base. [Replay the crash on GitHub Actions](docs/benchmarks/early-changesets-v043.md)

## Earlier import timings

Two workers read `Cargo.toml` and independently edit `crates/service/src/main.rs` in TreeHarbor’s own Git history. With a fresh native store, **0.1.42 cut the wait for both saved ChangeSets by 83–87%** compared with 0.1.41. The importer now sends directories together with their dependencies.

| From task start | TreeHarbor 0.1.41 | TreeHarbor 0.1.42 | Cached Git worktrees |
| --- | ---: | ---: | ---: |
| Both workers have edited the file | 0.23 s | 0.20–0.21 s | 0.08 s |
| Both edits captured on the controller’s disk | 0.57–0.60 s | 0.55–0.57 s | — |
| Both ChangeSets or branch commits saved | **64.0–87.4 s** | **10.7–11.0 s** | **0.21–0.22 s** |

Git worktrees were faster on this cold import. Both versions ran twice on one Linux ARM64 runner against the same local mirror (311 commits, 1,414 files). In a separate run, the importer was killed and both workspaces were deleted. After restart, both ChangeSets exported with the original Git parent and the exact edits. [Method, timings and raw data](docs/benchmarks/import-changesets-v042.md) · [Signed-package results](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.42-alpha.1).

A different workload favors reuse: on an already prepared 8,195-file revision, four file-only TreeHarbor workspaces reached their first reads in **0.20–0.21 s** versus **0.34 s** for Git worktrees. Git won the full 13-batch sequence including setup and a revision change. [Earlier benchmark](docs/benchmarks/revision-cache-arm64-20261202.md)

## Origins and license

Anthropic’s Scion inspired giving agents only the source they need. OpenAI’s Pando showed how to keep Git in the developer workflow. TreeHarbor applies those ideas to a workflow you can run on your own machines and inspect through ordinary pull requests. [Scion](https://www.anthropic.com/research/redesigning-source-control) · [Pando](https://openai.com/index/scaling-git-at-openai/)

TreeHarbor is source-available under the [Elastic License 2.0](LICENSE).

[Roadmap](ROADMAP.md) · [Implementation status](docs/implementation-status.md) · [Contributing](CONTRIBUTING.md)
