# TreeHarbor

**Self-hosted workspaces for parallel coding agents.** Run agents from the same Git commit. Each submits a patch you can trace to its run, review in a GitHub pull request, or export to Git after deleting the workspace.

Built for platform engineers running migrations and maintenance jobs on disposable workers. Bring your own agents and keep your GitHub CI and review process.

[**See two real pull requests**](#two-tasks-one-file-two-pull-requests) · [**Try it in your GitHub fork**](#try-it-on-github-actions) · [Install on Linux](docs/try-treeharbor.md)

[Signed Linux alpha for AMD64 and ARM64](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.39-alpha.1). Use a test repository for your first run.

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
| Keep your own agent runtime | [Claim a task, download pinned source and submit a change over HTTPS](docs/remote-tasks-v1.md). |
| Own branches, checks and merging on your infrastructure | **Standalone, experimental.** [Run the same example locally](examples/standalone/README.md) or [restore a protected branch on another host](docs/standalone-host-recovery.md). |

[![Connected workflow: one pinned commit, two agent workspaces, two saved changes and two GitHub draft PRs.](docs/assets/connected-workflow.svg)](docs/connected-pr-preview.md#system-layout)

The Rust service tracks runs in PostgreSQL and keeps submitted source in an object store. In the reference deployment, a node prepares the files, gVisor isolates the tasks and a separate publisher holds the GitHub App credentials. [Deployment diagram](docs/connected-pr-preview.md#system-layout)

## Performance against cached Git worktrees

On an 8,195-file test repository, Git was faster overall. TreeHarbor’s file-only copy-on-write workspaces were faster once the source was prepared. Each batch ended when all four parallel tasks had read their first file.

| Four tasks on a two-CPU Linux ARM64 VM | TreeHarbor | Git mirror + worktree |
| --- | ---: | ---: |
| First batch, including local source setup | 9.94–10.12 s | 0.69–0.76 s |
| Repeat batch, median in each run | 0.16–0.20 s | 0.45–0.55 s |
| **Total across 13 batches and two revisions** | **13.57–14.47 s** | **6.46–7.50 s** |

Two paired runs, November 18, on a pre-0.1.31 development build. Git worktrees included Git metadata. Cleanup was timed separately. Network, agent execution and CI were outside these timers. [Method and raw samples](docs/benchmark-preparation.md#packed-git-import-with-four-parallel-workspaces)

## Origins and license

Anthropic’s Scion inspired the separation of workspaces from source history. OpenAI’s Pando showed how to keep Git in the developer workflow. TreeHarbor applies those ideas to self-hosted agent jobs and ordinary GitHub pull requests. [Scion](https://www.anthropic.com/research/redesigning-source-control) · [Pando](https://openai.com/index/scaling-git-at-openai/)

TreeHarbor is source-available under the [Elastic License 2.0](LICENSE).

[Report a pilot result](https://github.com/ArtAndrew/TreeHarbor/discussions/144) · [Roadmap](ROADMAP.md) · [Implementation status](docs/implementation-status.md) · [Contributing](CONTRIBUTING.md)
