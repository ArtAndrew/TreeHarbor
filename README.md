# TreeHarbor

**Self-hosted workspaces for parallel coding agents.** Run agents from the same Git commit. Each submits a patch you can trace to its run, review in a GitHub pull request, or export to Git after deleting the workspace.

Built for platform engineers running migrations and maintenance jobs on disposable workers. Bring your own agents and keep your GitHub CI and review process.

[**See two real pull requests**](#two-tasks-one-file-two-pull-requests) · [**Try it in your GitHub fork**](#try-it-on-github-actions) · [Install on Linux](docs/try-treeharbor.md)

[Signed Linux alpha for AMD64 and ARM64](https://github.com/ArtAndrew/TreeHarbor/releases). Use a test repository for your first run.

## Two tasks, one file, two pull requests

One task changed the memory per worker. Another changed the worker count. Both edited `src/lib.rs` from the same commit. Each got its own draft PR. After cleanup, both patches still exported to Git.

[Memory change, PR #4](https://github.com/TreeHarbor/TreeHarbor-acceptance/pull/4/files) · [Worker-count change, PR #5](https://github.com/TreeHarbor/TreeHarbor-acceptance/pull/5/files) · [36-second walkthrough](docs/demo.md)

In a second trial, the publisher lost GitHub’s reply. Retrying returned the original PR number. [See the retry](docs/demo.md#retry-after-github-accepts-a-pr)

## Try it on GitHub Actions

Run two scripted agents on GitHub-hosted Linux. In Standalone, TreeHarbor’s merge queue lands the first edit, stops on the conflict, and requires a fresh check and review of the resolution. [Inspect a sample Git history without signing in](examples/standalone/README.md#inspect-a-sample-without-running-treeharbor)

1. [Fork TreeHarbor](https://github.com/ArtAndrew/TreeHarbor/fork). Open **Actions** in your fork and enable workflows if prompted.
2. Select **Try TreeHarbor** → **Run workflow** on `main`. The runner installs the signed package. No model key or GitHub App required.
3. Open the completed run to see the three versions of `same.txt`. Download and unzip `treeharbor-two-agent-result`, then try this inside the extracted directory.

```sh
git clone --branch main history.bundle review
git -C review diff 'main^1' main -- same.txt
```

The diff goes from `alpha` to `alpha + beta`. The two workspaces are already gone.

## Use it with your team

| If you want to… | Start here |
| --- | --- |
| Send your agents’ changes to GitHub draft PRs | **Connected.** [Set up a test repository](docs/try-treeharbor.md#2-prepare-one-disposable-connected-repository) and [run another pair after the base branch advances](examples/connected-pr/README.md#run-another-pair-after-the-base-branch-advances). |
| Start two one-file jobs while Git history is still importing | [Try the experimental external controller](examples/early-checkout/README.md). It gives each worker the selected file from a pinned local Git commit. TreeHarbor retains both edits once it has verified the full base. |
| Keep your own agent runtime | [Claim a task, download pinned source and submit a change over HTTPS](docs/remote-tasks-v1.md). |
| Own branches, checks and merging on your infrastructure | **Standalone, experimental.** [Run the same example locally](examples/standalone/README.md) or [restore a protected branch on another host](docs/standalone-host-recovery.md). |

[![Connected workflow: one pinned commit, two agent workspaces, two saved changes and two GitHub draft PRs.](docs/assets/connected-workflow.svg)](docs/connected-pr-preview.md#system-layout)

The Rust service tracks runs in PostgreSQL and keeps submitted source in an object store. In the reference deployment, a node prepares the files, gVisor isolates the tasks and a separate publisher holds the GitHub App credentials. [Deployment diagram](docs/connected-pr-preview.md#system-layout)

## Performance against cached Git worktrees

In a cold run TreeHarbor imports the Git history before the first workspace can read a file. The optimized importer reduced that wait by **39–41%** on our 8,195-file fixture. Git had the shortest cold start and the best total across 13 batches. TreeHarbor was faster on repeat batches.

| Four parallel workspaces | Previous TreeHarbor | Optimized TreeHarbor | Git mirror + worktree |
| --- | ---: | ---: | ---: |
| First batch, including setup | 11.08–11.71 s | 6.79–6.92 s | 0.49 s |
| First batch on the changed commit | 2.60–2.67 s | 2.51 s | 0.31–0.35 s |
| Repeat batch, median in each run | 0.22–0.23 s | 0.22–0.23 s | 0.32–0.34 s |
| Total, 13 batches | 16.04–16.80 s | 11.70–11.87 s | 4.33–4.57 s |

Two paired runs on one GitHub-hosted Linux ARM64 machine, December 1. TreeHarbor used file-only copy-on-write workspaces. Git worktrees included Git metadata. Source was local and cleanup was timed separately. [Method, timings and raw data](docs/benchmarks/cold-source-arm64-20261201.md)

## Origins and license

Anthropic’s Scion inspired the separation of workspaces from source history. OpenAI’s Pando showed how to keep Git in the developer workflow. TreeHarbor applies those ideas to self-hosted agent jobs and ordinary GitHub pull requests. [Scion](https://www.anthropic.com/research/redesigning-source-control) · [Pando](https://openai.com/index/scaling-git-at-openai/)

TreeHarbor is source-available under the [Elastic License 2.0](LICENSE).

[Report a pilot result](https://github.com/ArtAndrew/TreeHarbor/discussions/144) · [Roadmap](ROADMAP.md) · [Implementation status](docs/implementation-status.md) · [Contributing](CONTRIBUTING.md)
