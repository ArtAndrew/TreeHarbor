# Roadmap

The [0.1.39 Linux alpha](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.39-alpha.1) supports GitHub draft PRs in Connected and a native branch and review workflow in experimental Standalone. On GitHub-hosted machines the signed package has recovered [public PR histories](https://github.com/ArtAndrew/TreeHarbor/actions/runs/46708030103) and [a protected Standalone branch](https://github.com/ArtAndrew/TreeHarbor/actions/runs/46720226031) from cold backups.

## Next releases

| Milestone | What we will verify before shipping |
| --- | --- |
| Connected recovery trial on 0.1.39 | Restore on a second machine and reconcile the saved work with the test GitHub App. Open one real draft PR, interrupt the response and repeat after restart. GitHub must show the same branch and PR number. |
| Connected pilot patches (0.1.x) and repeat use (alpha.2) | A platform engineer installs the signed package, runs two agents to two draft PRs, and repeats on a new commit. Record the time to the first PR and fix the first step that requires help. |
| Faster source preparation | Compare a cold import and repeat runs with cached Git worktrees at 4 and 16 concurrent tasks, including a change of base revision. Measure p95 time to first useful read and cost per completed task, including cleanup. Ship improvements demonstrated on that workload. |
| Standalone pilot and mode transfer | An independent operator resolves two overlapping changes on protected Standalone `main`, restores on a clean host and transfers the repository back to Connected. After interruption only one side may publish. Every published branch and its reachable history must export to Git. |

The first item starts with a live trial of the signed package. If it passes as shipped, we publish the result. A reproducible installation blocker from a pilot takes priority for the next patch. [Recovery procedure](docs/connected-recovery.md#exercise-a-replacement-publisher) · [Two-agent pilot setup](examples/connected-pr/README.md#configure-one-immutable-task-pair) · [Benchmark method](docs/benchmark-preparation.md)

For regular operation, the remaining work includes verifying GitHub queue groups with multiple PRs and rehearsing signed upgrades, rollback and recovery with an operator in both modes. The existing queue trial covers one PR. [Single-PR trial](docs/demo.md#verify-a-merge-after-restarting-treeharbor)

## Earlier releases

[0.1.22-alpha.1](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.22-alpha.1)
preserves native commit IDs when a repository returns to Standalone after new
Git commits. The signed package includes a [two-agent conflict example](examples/standalone/README.md)
that runs without a GitHub account.

[0.1.21-alpha.1](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.21-alpha.1) adds an operator-assisted mode transfer preview.
The installed Linux packages pass the protected Standalone workflow.
The migration contracts pass with PostgreSQL, Git and fixture host observations.

[0.1.20-alpha.1](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.20-alpha.1) adds [one-command Standalone branch export](docs/git-export.md#export-all-branches-from-a-live-standalone-repository).
Both signed Linux packages verified the complete branch set and Git merge
history after restoring a backup.

[0.1.19-alpha.1](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.19-alpha.1) adds [source checkout](docs/source-reads.md#prepare-a-controller-directory)
and [leased tasks](docs/remote-tasks-v1.md) for external controllers. The
signed ARM64 trial verified a populated schema upgrade and handoff across
two Linux worker nodes.

[0.1.18-alpha.1](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.18-alpha.1)
adds [imported Git pack reuse](docs/local-node.md#reuse-an-imported-git-pack) and
[multiple pinned images](docs/experimental-cow.md#multiple-revisions-on-one-source-volume)
on one fresh dedicated source volume.

[0.1.17-alpha.1](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.17-alpha.1)
adds [HTTPS for external agent controllers](docs/agent-https.md) and
[starting from an empty Standalone repository](docs/native-integration.md#start-a-new-project-with-empty-history).

The [0.1.16-alpha.1 release](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.16-alpha.1)
adds a bounded [Copy-on-Write profile](docs/experimental-cow.md):
reuse one source image, run concurrent tasks on one Linux node, recover a lost
worker and retire one workspace while another remains active. Both signed Linux
packages include the Rust host helper and passed the installed recovery scenario.
See the [release evidence](docs/evidence/cow-workspace-release-20261109.json).
Automatic image rotation and reboot recovery are later increments. The
[measurements](docs/benchmark-preparation.md#shared-source-images--9-november-2026)
retain the earlier development build identity and both favorable and unfavorable cases.
[External tasks](docs/external-api-runs.md#save-creation-identities-automatically)
can save creation identities with `api-run-new` (0.1.7-alpha.1+) or use the
[MCP task tools](docs/mcp.md#start-a-task-using-your-own-execution-environment) (0.1.6-alpha.1+).
Controllers supply execution and isolation; TreeHarbor retains exact source and
immutable proposals. [Local diagnostics](docs/doctor.md),
[saved workspace requests](docs/workspace-new.md) and experimental
[native preparation retries](docs/native-advance.md) remain available.
Infrastructure setup and the complete two-agent helper are still operator-assisted.
Start with the [operator setup path](docs/connected-pr-preview.md).

[Local initialization](docs/init.md) is available in 0.1.9-alpha.1: generate
source-enabled configuration and private directories from a protected connection
file. Database migration, identity setup and process startup remain explicit.

[Cold backup creation and inventory verification](docs/backup-restore.md) are
available in 0.1.8-alpha.1. They cover a stopped local deployment and selected
private state; safe restore activation and Connected recovery remain later work.
[Restore staging](docs/restore-stage.md) is available in 0.1.10-alpha.1: a verified copy,
a new isolated database and audited old-token revocation. Starting the recovered
service, replacing workers and reconciling GitHub remain separate activation work.

[0.1.11-alpha.1](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.11-alpha.1)
adds [quarantine](docs/restore-quarantine.md) and
[local restore configuration](docs/restore-configure.md): preserve old work without
automatically executing it, then prepare an independent live store after explicit
operator fencing. Fresh credentials/startup and Connected reconciliation remain
separate responsibilities. Both installed Linux architectures passed the scoped
recovery path before the original tested packages were signed and published.

[0.1.12-alpha.1](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.12-alpha.1) adds an [operator-assisted Connected recovery path](docs/connected-recovery.md):
retain a full host inventory, recover exact source, review old operations and admit
one new connection after fresh observations and explicit external fencing.
An [ARM64 development trial](docs/evidence/connected-restore-live-20261102.json)
verified cold restore, real GitHub reads and retained/new source export. Its exact
source is recorded separately from release builds. Full uncertain-publication/
queue recovery, runtime replacement and automated fencing remain later gates.
Both Linux packages passed installed runtime/cold-restore tests and independent
signature/source checks before publication; see the [release receipt](docs/evidence/connected-recovery-release-20261102.json).

[0.1.13-alpha.1](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.13-alpha.1)
adds optional [Git-compatible Connected workspaces](docs/local-node.md). A
separate signed ARM64 installation verified Git commands, exact-base capture
and replay after cleanup. The [release receipt](docs/evidence/connected-git-workspace-release-20261108.json)
records the scope. Live GitHub PR publication from this format remains an
acceptance milestone.

## First preview acceptance

Verify a clean installation and the complete packaged two-agent-to-PR demo,
including overlapping edits. Retain durable proposal receipts, bounded retries
without duplicate publication, credential/runtime separation, safe stopped-file
capture and cleanup, source export, and exact-tested-artifact signed provenance.
Document backup instructions and the unsupported disaster-recovery cases.
This preview is for controlled pilot repositories, not unattended production.

## Let pilot use determine expansion

First record installation-to-first-PR time, operator interventions, successful
tasks and whether teams return for another task. Assisted trials are useful, but
must be distinguished from unassisted onboarding. Issue counts, stars and our
scripted demos do not establish product demand.

Share an [onboarding report](.github/ISSUE_TEMPLATE/pilot-feedback.md) or a concrete
[workload proposal](.github/ISSUE_TEMPLATE/workload.md). Keep private source,
credentials and security reports out of public issues; use [SECURITY](SECURITY.md)
for vulnerability reporting.

## Deferred expansion and production readiness

Standalone remains part of the full product goal. S3, remote worker fleets, broader
host policies, HA, VFS, structural merge and distributed SQL do not block the first
pilot. The experimental MCP adapter exists; actual host/onboarding acceptance is
still open. Avoid expanding these components before a concrete workload needs them.

Production readiness requires operational fault campaigns, backup/restore,
upgrades, capacity evidence and pilot acceptance for each supported deployment.
See the [full release gates](docs/implementation-status.md#release-gate-ledger).

Performance targets remain hypotheses: at least 2x better p95 preparation **or**
30% lower full infrastructure cost than the best applicable tuned-Git baseline,
with time to useful work no worse. Start with a pilot's real workload; publish raw
cold/warm data and full costs before claiming an advantage. The broader benchmark
matrix follows evidence of a useful workflow. Scion's internal deployment is not
available as a controlled comparison.
