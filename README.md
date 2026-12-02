# TreeHarbor

**Run parallel coding agents on your own workers. Keep every submitted patch after the workers are gone.**

Give two agents the same Git commit and let them change the same file. Each gets a writable workspace. TreeHarbor saves each submission with its base revision and agent run, and opens a separate GitHub draft pull request. Your team reviews and merges through its usual GitHub checks.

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
| Edit a known file while the repository imports | [Early checkout controller](examples/early-checkout/README.md). Choose an editable file and an optional read-only input such as a configuration file. Interrupted preparation can resume. Each submission is accepted after the service verifies the full base. |
| Keep your existing agent runtime | [Claim a task, download pinned source and submit changes over HTTPS](docs/remote-tasks-v1.md). |
| Manage branches and review on your own infrastructure | **Standalone, experimental.** [Run the overlap example locally](examples/standalone/README.md) or [restore a protected branch on another host](docs/standalone-host-recovery.md). |

**Linux alpha.** Signed packages are available for AMD64 and ARM64. Start with a test repository. Connected needs PostgreSQL, an object store, a node and a GitHub App. The reference deployment uses gVisor to isolate agent processes. Only the publisher holds the GitHub App credential. [Deployment diagram](docs/connected-pr-preview.md#system-layout) · [Release history](https://github.com/ArtAndrew/TreeHarbor/releases)

## When is it faster than Git?

Four workers read a file from an 8,195-file repository. Once TreeHarbor had prepared the commit, repeat batches took **0.20–0.21 s** versus **0.34 s** using worktrees from a cached Git mirror. When eight files changed, the experimental revision cache reduced the number of source objects read to build the next image from **8,262 to 76**. Git still had the shortest cold start and won the entire sequence.

| Time until all four workers read a file | TreeHarbor with revision cache | Git mirror + worktrees |
| --- | ---: | ---: |
| First batch, including setup | 6.61–6.85 s | **0.49–0.50 s** |
| First batch after eight files changed | 2.30–2.41 s | **0.32–0.33 s** |
| Repeat batch on a prepared commit, median | **0.20–0.21 s** | 0.34 s |
| All 13 batches across two revisions | 11.21–11.61 s | **4.53–4.56 s** |

Two paired runs of the candidate on one four-CPU GitHub ARM64 runner. Source was local. TreeHarbor used file-only workspaces and about 33 MiB of extra revision cache. Git worktrees included Git metadata. Cleanup was timed separately. [Method, raw data and reproduction](docs/benchmarks/revision-cache-arm64-20261202.md) · [Initial import optimization](docs/benchmarks/cold-source-arm64-20261201.md)

On **TreeHarbor’s own Git history**, the result changed. Four workers took **59.6–60.5 s** to read their first files, including **54.9–55.8 s** admitting history into the native store. Git took **0.13–0.14 s**. Even on a prepared revision, Git finished in **0.11 s** to TreeHarbor’s **0.18 s**. If your workers already have a local mirror and checkout speed is your main requirement, Git is the better choice on this repository. [Same benchmark on the project’s history](https://github.com/ArtAndrew/TreeHarbor/actions/runs/46896169155)

For one known file, two scripted tasks edited it **0.088 s** after the test started, while native import was still running. Both submissions were saved by **2.164 s**. Targeted Git reads and writes took **0.036–0.037 s**. This separate, single-run test used the signed 0.1.39 binary and a local repository. [Timings and exported commit identities](docs/benchmarks/early-one-file-20261201.json)

## Origins and license

Anthropic’s Scion inspired giving agents only the source they need. OpenAI’s Pando showed how to keep Git in the developer workflow. TreeHarbor applies those ideas to a workflow you can run on your own machines and inspect through ordinary pull requests. [Scion](https://www.anthropic.com/research/redesigning-source-control) · [Pando](https://openai.com/index/scaling-git-at-openai/)

TreeHarbor is source-available under the [Elastic License 2.0](LICENSE).

[Report a pilot result](https://github.com/ArtAndrew/TreeHarbor/discussions/144) · [Roadmap](ROADMAP.md) · [Implementation status](docs/implementation-status.md) · [Contributing](CONTRIBUTING.md)
