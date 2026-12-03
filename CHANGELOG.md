# Changelog

## 0.1.43-alpha.1 — save edits before the Git history import finishes

A Connected controller can save two workers' edits to one file in a single database transaction. The service returns their permanent ChangeSet IDs and Git result trees. Another controller can recover both files by either ID, even while their native base is still importing. Native version 1 becomes available after the full import and the usual admission checks. [Run the example](examples/early-tree/README.md) · [Upgrade from 0.1.42](docs/release-packaging.md#upgrade-from-0142-alpha1).

## 0.1.42-alpha.1 — save two agent edits sooner on a cold import

The local full-pack importer now sends related source objects together. A directory can travel in the same request as the files it references. Each object keeps its checksum and durable storage. The server verifies dependencies before it acknowledges the group. Existing upload journals can resume after a restart. [Comparison with 0.1.41 and Git worktrees](docs/benchmarks/import-changesets-v042.md) · [Upgrade from 0.1.41](docs/release-packaging.md#upgrade-from-0141-alpha1).

## 0.1.41-alpha.1 — start two full-tree edits before history import finishes

The [early full-tree controller](examples/early-tree/README.md) gives two Linux workers private writable views from a pinned Git commit. Each can edit one declared file anywhere in the supported tree. A stopped pair can be captured on persistent disk while history imports. After import resumes, the service saves each edit as a separate ChangeSet with its original run and base.

## 0.1.40-alpha.1 — start and resume parallel agent tasks from a Git commit

- On a configured Connected host, the [pilot command](examples/connected-pr/README.md#run-a-pilot-from-one-github-commit) takes a Git commit and two named tasks, prepares their workspaces and resumes publication from the saved pair directory. Preflight checks runtime and repository readiness before starting jobs.
- The [early checkout controller](examples/early-checkout/README.md) lets two jobs edit a known file while history imports. Jobs can share an additional pinned, read-only input. Retrying interrupted preparation preserves the original identities and edits.
- File-only COW nodes can [opt in to verified blob reuse when the base changes](docs/experimental-cow.md). This cache consumes additional disk and is disabled by default.
- In Standalone, a candidate or rebase whose starting and current snapshots match now shares their file listing.
- The local importer and GitHub bridge can send up to 128 small blobs in one
  request when the service advertises support. The local object store overlaps
  durable file writes within each batch. The importer reads bounded groups of frames per blocking worker. Existing clients, journals and stored
  objects work with the same API. [Source upload protocol](docs/source-blob-batches.md).
- Packed Git conversion keeps the verified data file open when publishing the
  pack. Both import guides use the packed layout for new installations.
  [Import a Git history](docs/git-import.md).

## 0.1.39-alpha.1 — recover Connected after a mode transfer

- After a repository returns from Standalone, `github restore-review` can inspect
  both the former publisher and the publisher from the current Connected epoch.
  Recovery requires evidence for both before a new publisher can be activated.
  [Review a restored repository](docs/restore-review.md#after-returning-from-standalone).

## 0.1.38-alpha.1 — recover a recorded GitHub PR with a read-only credential

- `client source-export --retained-pull` retrieves the exact native revision
  behind an observed PR. It works with a revoked GitHub binding and includes
  the history needed to recreate the recorded Git head.
  [Export a retained pull](docs/live-source-export.md#recover-the-recorded-head-of-a-connected-pull-request).

## 0.1.37-alpha.1 — restore backups using the default PostgreSQL schema

- `backup restore-stage` now handles archives that contain `CREATE SCHEMA public`.
  Operators can retry an existing backup in a fresh staging directory with its
  original manifest digest. [Restore procedure](docs/restore-stage.md#retry-a-public-schema-restore).

## 0.1.36-alpha.1 — keep and restore a Standalone run

- The two-agent example accepts `--export-dir` to keep a Git bundle and
  `--backup-dir` to keep the native database, source and queue journal.
  Inspect the resolved change after the demo exits or recover the repository
  on another Linux host. [Example](examples/standalone/README.md#keep-a-native-backup) · [Recovery](docs/standalone-host-recovery.md) · [Upgrade](docs/release-packaging.md#upgrade-from-0135-alpha1).

## 0.1.35-alpha.1 — observe an interrupted GitHub queue request

- Use `github queue --recover-only` with the original queue ID and journal to
  check a prior attempt. If delivery never started, the request stays pending.
  [Operator guide](docs/github-queues.md#run-the-assigned-bridge) · [Upgrade from 0.1.34](docs/release-packaging.md#upgrade-from-0134-alpha1).

## 0.1.34-alpha.1 — reuse a Git workspace request after an interruption

- `client workspace-new --git-compatible` records the workspace ID and
  operation key before sending a creation request. Use the same file to
  recover its original receipt, including after the service restarts.
- Reuse your existing nodes for a [new pair on a different Git commit](examples/connected-pr/README.md#run-another-pair-after-the-base-branch-advances).
  Each task gets a fresh state file and keeps the earlier pair available for
  recovery and export. [Upgrade from 0.1.33](docs/release-packaging.md#upgrade-from-0133-alpha1).

## 0.1.33-alpha.1 — configure two Connected tasks from their prepared workspaces

- Generate the pair configuration from the completed Git import and the two
  node replies. The file records new task identities and retry keys once.
  [Configure a pair](examples/connected-pr/README.md#configure-one-immutable-task-pair).
- Read the exact revision, workspace format and assigned node slot in
  `node prepared` and successful preparation replies.
- [Upgrade from 0.1.32](docs/release-packaging.md#upgrade-from-0132-alpha1).

## 0.1.30-alpha.1 — two prepared tasks to draft pull requests

- Run `check` to verify both workspaces, then `run-to-pr` to start the pair and
  publish one draft per saved change. The operator can resume from the original
  journal and read both recorded PR numbers after cleanup. [Walkthrough](examples/connected-pr/README.md#execute-and-publish)
- The fixture build instructions grant its unprivileged user execute permission
  on both binaries even when the operator builds with a restrictive `umask`.
- `github policy-draft` accepts filenames in the operator's current private
  directory, including the commands in the admission policy guide.
- [Upgrade from 0.1.29](docs/release-packaging.md#upgrade-from-0129-alpha1).

## 0.1.29-alpha.1 — faster first source import

- Reserve new file blobs in batches before writing them to the object store.
  On the 8,195-file Linux ARM64 fixture, importing a prepared pack took
  8.13 s at the median, down from 13.70 s with the 0.1.28 code.
  [Method and raw timings](docs/benchmark-preparation.md#reserving-new-source-blobs-in-batches).
- The bundled HTTPS proxy rejects GitHub webhook URLs with a query string
  before contacting the receiver.
- [Upgrade from 0.1.28](docs/release-packaging.md#upgrade-from-0128-alpha1).
  Both versions use schema 035.

## 0.1.28-alpha.1 — batch source catalogue updates

- Publish each bounded blob batch with grouped catalogue queries, preserving
  generation checks, live upload reservations, durable object receipts and
  atomic batch completion. Source pack and API formats are unchanged.
  Admission from a local pack fell from 15.42 s to 12.46 s at the median on
  the 8,195-path Linux ARM64 fixture. [Method and samples](docs/benchmark-preparation.md#first-source-admission-with-grouped-catalogue-queries--17-november-2026).
- Document [recovery before re-enqueue](docs/github-dequeue.md#re-enqueue-after-an-interrupted-attempt),
  including an already-absent PR and recovery from the original private journal.
- [Upgrade from 0.1.27](docs/release-packaging.md#upgrade-from-0127-alpha1).
  Both releases use schema 035.

## 0.1.27-alpha.1 — faster local Git bundle conversion

- Sync imported objects once in a private stage and flush their directories
  before publishing the complete pack. In four paired runs on the 8,195-path
  Linux ARM64 fixture, the median local conversion time fell from 5.96 s to
  3.66 s. [Scope and data](docs/benchmark-preparation.md#local-git-bundle-conversion-with-durable-staging--17-november-2026).
- Compare the GitHub queue wait and check timeout against the applicable REST
  rule to reconcile minutes and seconds. Ambiguous policy still blocks adoption.
- [Upgrade from 0.1.26](docs/release-packaging.md#upgrade-from-0126-alpha1).
  Both releases use schema 035.

## 0.1.26-alpha.1 — reduce source writes and inspect GitHub rulesets

- Reduce redundant PostgreSQL writes during source admission while preserving
  object verification and durable receipts. On the Linux ARM64 fixture of
  8,264 frames, the median admission time was 14.83 s with the candidate
  and 18.22 s with 0.1.25. This phase starts after local Git conversion.
  [Measurement and scope](https://github.com/ArtAndrew/TreeHarbor/pull/207).
- Read hidden GitHub ruleset bypass lists through an
  [explicit operator option](docs/github-host-policy.md#inspect-configuration-before-the-first-pr).
  The CLI uses a separate repository-scoped token for ruleset detail reads.
  Rulesets that GitHub still redacts remain unverified.
  Full live queue acceptance is pending.
- [Upgrade from 0.1.25](docs/release-packaging.md#upgrade-from-0125-alpha1).
  Both releases use schema 035.

## 0.1.25-alpha.1 — verify a completed GitHub merge

- [`queue_merge_evidence`](docs/github-admission-evidence.md#verify-an-observed-merge)
  links the published commit, tree and parents to the exact required checks,
  dispatch decisions and signed events for one merge group. The reader covers
  a single member under an owner-pinned `MERGE`/`ALLGREEN` policy. PostgreSQL
  tests cover the join and rejection of later or conflicting captures. A live
  trial of this full policy profile is pending.
- [Upgrade from 0.1.24](docs/release-packaging.md#upgrade-from-0124-alpha1).
  Both releases use schema 035. Keep a cold backup for rollback after writing
  the new timed publication reports.

## 0.1.24-alpha.1 — batch new source objects

- The local importer and the Connected source bridge
  [send independent file blobs in a batch](docs/source-blob-batches.md).
  The server checks each frame and confirms membership after every object
  is durable. An interrupted import can continue with its existing journal.
- On the 8,195-file Linux ARM64 fixture, admission after local Git conversion
  took 14.43–14.49 s with batches and 41.98–49.89 s on 0.1.23.
  [Method and data](docs/benchmark-preparation.md#first-source-admission-with-blob-batches--16-november-2026).
- The new client can import into a 0.1.23 server using single-object requests.
  Both versions use schema 035. See the
  [upgrade notes](docs/release-packaging.md#upgrade-from-0123-alpha1).
- The signed 0.1.23 Linux ARM64 installation completed a real
  [Connected and Standalone round trip](docs/implementation-status.md).
  The native writer was fenced after return and the new connection passed
  its read probe.

## 0.1.23-alpha.1 — reuse imported history and deploy with Docker

- [Source imports](docs/source-uploads.md) and the [GitHub bridge](docs/github-import.md)
  can reuse a verified parent already retained by the same repository and
  transfer only new source objects for the next revision. See the
  [Linux ARM64 measurements](docs/benchmark-preparation.md#import-with-a-retained-parent-on-linux-arm64--16-november-2026).
- Package the control plane as a [Docker image](examples/control-plane/README.md)
  for Linux AMD64 and ARM64. Run it with local objects and PostgreSQL over a
  Unix socket. Use the Linux package on the host for runtime helpers.
- Sign the exact archives and images retained by successful main CI. Both
  native jobs load and run the saved image and compare its binary with the
  installed package.
- [Upgrade from 0.1.22](docs/release-packaging.md#upgrade-from-0122-alpha1)
  using the existing schema 035.

## 0.1.22-alpha.1 — repeat mode transfers and packaged Standalone demo

- [Return to Standalone after GitHub advances](docs/github-connection.md#activate-standalone-from-an-archived-repository).
  Previously published native commits keep their identities, and new Git
  commits keep their exact Git IDs and merge parents. Activation reports a
  conflict if a previously exported branch was removed or rewritten.
- [Run two isolated agents in Standalone](examples/standalone/README.md) from
  the extracted Linux package. See the queue handle overlapping edits, then
  verify the landed result by restoring an ordinary Git bundle.
- [Upgrade from schema 034 to 035](docs/release-packaging.md#upgrade-from-0121-alpha1).
  Existing branch history stays in the database and each continuing branch
  records its old and new heads when authority returns to Standalone.
- The transport test uses PostgreSQL and real Git bundles through three mode
  transfers, with GitHub observations supplied by the fixture. The live
  migration trial remains a separate step.

## 0.1.21-alpha.1 — archived GitHub and Standalone handoff preview

- [Import an archived GitHub repository](docs/github-connection.md#activate-standalone-from-an-archived-repository)
  into Standalone with its complete branch history and ready pull proposals.
  Preserve the original pull identity and require fresh native review and checks.
- [Freeze Standalone and return it to GitHub](docs/git-export.md#return-write-authority-to-github)
  through an exact Git branch export and a fresh observation of the archived
  destination. Advance the write-authority epoch in one transaction.
- [Upgrade from schema 033 to 034](docs/release-packaging.md#upgrade-from-0120-alpha1)
  with a verified cold backup and stopped writers. Schema 034 records archived
  pull provenance alongside existing agent-run lineage.
- The migration preview was exercised with PostgreSQL, ordinary Git and fixture
  host observations. Use a disposable target for a live migration trial.

## 0.1.20-alpha.1 — export all Standalone branches

- Capture the complete active Standalone branch set and its authority epoch in
  one read. Use a repository credential with read access.
- [Export all captured branches](docs/git-export.md#export-all-branches-from-a-live-standalone-repository)
  to a self-contained Git bundle in one command. It verifies a complete pack
  for each distinct tip and records the native-to-Git mapping. The offline
  exporter can also combine selected, already downloaded packs.
- Exercise the export in the installed Linux cold-restore drill. Ordinary Git
  verifies every restored branch and the merge graph. A missing or damaged
  second parent must prevent bundle publication.

## 0.1.19-alpha.1 — remote task assignment

- Prepare the exact registered source selection on an external worker with
  [`source-checkout`](docs/source-reads.md#prepare-a-controller-directory).
  The client verifies the pinned tree and publishes a new directory without
  overwriting an existing one.
- [Assign tasks to named workers](docs/remote-tasks-v1.md) over HTTPS. An expired
  lease fences the old attempt. The first accepted ChangeSet completes the task
  and survives workspace closure and a lost response. Controllers supply
  execution, isolation and their local process journal.
- [Upgrade to schema 033](docs/release-packaging.md#upgrade-from-0118-alpha1)
  with a cold backup and a stopped service. Existing source and proposal records
  retain their identities.

## 0.1.18-alpha.1 — faster Git-compatible preparation and multiple revisions

- Reuse the verified pack from a fresh Connected import with
  [`--git-import-pack`](docs/local-node.md#reuse-an-imported-git-pack) when
  the bridge and node use the same private local import directory. The node
  checks the exact source, keeps an independent Git index and rebuilds
  metadata from native objects if the retained pack fails verification.
- Register a fresh dedicated source volume with
  [`--max-images`](docs/experimental-cow.md#multiple-revisions-on-one-source-volume)
  set to a value from 2 to 16.
  Workspaces from different pinned revisions can run on one node and keep
  their original lower images through recovery and cleanup.
- Reduce cold projection work when the original Git pack is unavailable.
  [Paired Linux ARM64 measurements](docs/benchmark-preparation.md#reusing-the-pack-from-import--10-november-2026)
  report first and repeat preparation separately from local import.
- Document [side-by-side installation and rollback](docs/release-packaging.md#upgrade-from-0117-alpha1).

## 0.1.17-alpha.1 — agent HTTPS and Standalone empty start

- Opt in to an [agent HTTPS endpoint](docs/agent-https.md) for exact source
  reads, task registration and durable proposal submission across hosts.
  The client verifies an explicit CA and server name. The endpoint keeps the
  existing repository authorization and limits commands to the agent API.
- Start a [Standalone project](docs/native-integration.md#start-a-new-project-with-empty-history)
  with one parentless empty revision. `source-pack --empty` uses the existing
  native pack and resumable import. The owner creates a protected `main` and
  submits the first file through the ordinary check and review workflow.
- Extend the installed native drill to begin with that empty revision and
  retain it through overlapping tasks, fresh admission evidence, cold recovery
  and optional Git export.

## 0.1.16-alpha.1 — shared Copy-on-Write workspaces — 2026-11-09

- Add an operator-only Copy-on-Write preparation path with one verified source
  image per node, separate writable workspace layers and guarded runtime views.
  A bounded batch prepares independent slots concurrently.
- Add a bounded node worker for exact run, capture and cleanup selections.
  A local Linux trial stopped, captured and deleted one agent's workspace while
  another agent kept writing through a separate view of the same source image.
  Owner requests and acceptance remain explicit. See [the operator command](docs/node-work-selection.md).
- Support an explicitly registered source filesystem with durable ownership
  and writeback checks. Missing or mismatched placements fail closed.
- Include a Rust mount helper in the Linux archive, with the same dependency
  reports, checksums and provenance as the service and runtime init. Installation
  grants no host privileges; the optional helper needs a protected host copy and
  explicit administrator approval. See [the setup and recovery profile](docs/experimental-cow.md).
- Recover the same two running containers after terminating a shared worker.
  Exercise exact mount replay, independent lock contention and refusal of a
  different source or unprotected helper before the existing capture/conflict/export drill.
- Publish first/repeat four-workspace measurements and raw data, including
  cases where Git worktree remains faster. Measurements identify the earlier
  development build and do not claim new release measurements or production readiness.
- Publish signed Linux x86-64 and ARM64 packages after installed shared-worker
  recovery checks. Independent verification matched the original archives,
  all signed subjects and the exact producing workflow. A separate ARM64
  installation passed the same-node recovery, overlapping-task and Git-export
  scenario. See the [release evidence](docs/evidence/cow-workspace-release-20261109.json).

## 0.1.15-alpha.1 — faster repeat Connected workspaces

- Stage authorized Git history in one private scratch file.
- Reuse verified Git metadata on the same node for repeat preparations of
  the same authorized revision. Each workspace receives its own index, refs
  and object files.
- Reuse the validated object-store directory within protected reads and
  buffer baseline manifest writes with the existing durability barriers.
- Publish paired Linux ARM64 measurements for fresh and repeated
  Git-compatible workspaces. See the [preparation benchmark](docs/benchmark-preparation.md#protected-reads-and-manifest-writing--9-november-2026).

## 0.1.14-alpha.1 — faster workspaces on guarded Linux volumes

- Synchronize staged source files once on an exclusive Linux ext4 volume and
  report its writeback time in preparation diagnostics.
- Let the Connected PR example select prepared Git-compatible workspaces explicitly.
- Exercise two conflicting agent edits on one protected native branch, a resolved
  version with a fresh check and review, and a separate Git history export.
  See the [installed Standalone drill](docs/native-integration.md#installed-two-agent-overlap-drill).

## 0.1.13-alpha.1 — Git-compatible Connected workspaces — 2026-11-08

- Prepare full Connected workspaces with private Git metadata for agents that
  use Git locally. The checkout starts at the exact imported commit. Managed
  capture keeps selected file changes against that base after the runtime stops,
  regardless of changes to the local Git index, refs or configuration. See the
  [operator workflow](docs/local-node.md).
- Add a first-run guide with installation checkpoints and an illustrated walkthrough
  of the recorded two-task GitHub PR trial. Add community entry points for setup
  questions and pilot feedback.
- Publish an opt-in file-preparation comparison with Git worktree, a deterministic
  fixture and raw observations. The first small macOS sample favors Git worktree;
  it does not establish large-repository or end-to-end performance.
- Expose materialization counters in `node prepare-once` JSON: source reads/bytes,
  content written, copied local bytes, logical workspace bytes and filesystem entries.
  Reopened/recovered placements report `preparation_statistics: null`, rather than
  inventing historical measurements. See [node diagnostics](docs/local-node.md).
- Split the preparation probe into workspace request and node command timings.
  Record available materialization counters and support reproducible fixture sizes.
- Add a playable MP4 and a static storyboard to the recorded Connected trial.

## 0.1.12-alpha.1 — operator-assisted Connected recovery — 2026-11-02

- Enforce durable quarantine before any new GitHub connection. Discover all host
  branches/PR states, compare them with retained operations and preserve complete
  inventories through restartable, hashed-page uploads. Missing local records do
  not imply an empty remote history.
- Inspect exact retained PR, queue/removal, check and delivery identities through
  read-only App access. Keep operator decisions, immutable receipts and current
  context hashes; an old success is never fresh validation or merge permission.
- Acquire explicitly selected missing Git revisions, preserve independent source
  pins and verify native/Git mappings on the server. A repository-wide review
  checks every retained binding, current decision and source obligation together.
- Add bounded `restore-reconnect plan/probe/activate/status/cancel`. Admit one fresh
  connection only after operator-confirmed external fencing, fresh observations
  and atomic re-review. Old connections remain disabled and old writes are not
  replayed. Backups predating their first binding can register one permanently
  disabled discovery target before following the same recovery path.
- Record an [installed ARM64 trial](docs/evidence/connected-restore-live-20261102.json)
  of real backup/restore, live source discovery and retained/new proposal export.
  The receipt keeps its actual development source/archive identity; it is not
  evidence for host writes, managed agent execution or every later release binary.
- Add a [recovery and upgrade guide](docs/connected-recovery.md). No database schema
  or third-party dependency change from 0.1.11. The metadata component now uses the
  existing Rust Git projection component for source verification. Upgrade client/server together for restore
  context v2; old context hashes cannot authorize new work. Full publication/queue
  disaster certification, external fencing automation and production readiness
  remain open.
- Publish [signed Linux x86-64/ARM64 packages](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.12-alpha.1)
  after installed runtime/cold-restore acceptance, independent signature/source
  verification and a separate signed ARM64 installation/backup verification.

## 0.1.11-alpha.1 — local recovery continuation — 2026-11-01

- Add `backup restore-configure` after explicit quarantine and operator fencing.
  Recheck current metadata, copy objects into a separate live store and prepare
  private configuration for the exact restored database. New credentials and
  service startup remain explicit; Connected reconciliation remains unfinished.

- Add an offline `backup restore-quarantine` step after staging: drain old file
  workspaces, cancel pending native candidates, disable old nodes and revoke old
  GitHub connections while preserving source, history and recorded outcomes.
  Journal the transaction for safe retries; this does not activate the service.

- Fence generic background-job claims, renewals and acknowledgments while their
  repository is frozen or retired. Serialize them with repository state changes,
  retain pending jobs, and skip locked repositories during claims. This does not
  stop an already running worker or authorize recovered-deployment activation.

- Publish [signed Linux x86-64/ARM64 packages](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.11-alpha.1)
  after installed recovery acceptance and independent signature/source/asset checks.
  No schema or dependency change from 0.1.10. Full Connected disaster recovery,
  old-node recovery cleanup and unattended production operation remain unfinished.

## 0.1.10-alpha.1 — restore staging — 2026-10-30

- Add `backup restore-stage` for trusted cold backups into an isolated local
  PostgreSQL server. Create a new database and private copied inventory, verify
  restored identities/objects, and revoke old tokens with an append-only audit.
  Retain partial failures and the precise target identity; never overwrite an
  existing destination, create runnable configuration or authorize activation.
- Extend the existing PostgreSQL and installed native recovery drills to use
  the operator command, require denial of old credentials, and deliberately
  issue selected new credentials for inspection/replacement-node execution.
- No schema or dependency change from 0.1.9. Publish
  [signed Linux x86-64/ARM64 packages](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.10-alpha.1)
  after installed recovery acceptance and independent signature/subject checks.
  Full activation and Connected recovery remain open.

## 0.1.9-alpha.1 — local initialization — 2026-10-30

- Add `init` to create private service configuration, local object storage and
  operator-state directories from a protected PostgreSQL connection file. Existing
  destinations are refused; interrupted output is retained. Database migration,
  repository/credential setup and process startup remain explicit.
- Exercise generated configuration in the existing real PostgreSQL diagnostic
  test and installed managed/native workflows. Publish
  [signed Linux x86-64/ARM64 packages](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.9-alpha.1)
  after installed acceptance and independent signature/subject verification.
  No schema migration or new dependencies from 0.1.8.

## 0.1.8-alpha.1 — cold backup — 2026-10-30

- Add experimental operator `backup create` and `backup verify` for a stopped
  local PostgreSQL/object-store deployment and explicitly enumerated private
  state. Copies have an exact inventory and durable completion marker; existing
  output, active service/write locks and missing/corrupt live objects are refused.
  This does not implement safe restore activation or Connected reconciliation.
- Extend the installed native recovery drill to use the operator commands and
  preserve enumerated private journals/configuration with the dump and objects.
  Existing restore, corruption refusal and replacement-node checks remain.
- No metadata migration from 0.1.7. Publish
  [signed Linux x86-64/ARM64 packages](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.8-alpha.1)
  after installed backup/recovery acceptance and independent signature/subject
  verification. Full restore activation and Connected recovery remain incomplete.

## 0.1.7-alpha.1 — saved external task requests — 2026-10-30

- Add `client api-run-new` to save external task/workspace identities before
  creation and replay the same request after an uncertain response. Existing API,
  permissions and logical-close behavior remain unchanged; no execution is inferred.
- Exercise saved creation and replay after close in the installed external-task
  workload, alongside explicit API creation and MCP. No schema migration from 0.1.6.

- Publish [signed Linux x86-64/ARM64 packages](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.7-alpha.1)
  after installed task/runtime acceptance and independent signature/subject verification.

## 0.1.6-alpha.1 — MCP external tasks — 2026-10-30

- Expose external API task creation/status/close through three scoped MCP tools.
  Context registration does not execute code, attest isolation or grant validation;
  closing retains accepted changes and does not stop an external process.

- Exercise the packaged MCP adapter in installed Linux acceptance alongside the
  existing CLI and managed-runtime scenarios. No schema migration from 0.1.5,
  new permissions or managed process launch; full mode readiness remains open.

- Publish [signed Linux x86-64/ARM64 packages](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.6-alpha.1)
  after installed MCP/runtime acceptance and independent signature/subject verification.
  This does not establish compatibility with every MCP host or full mode readiness.

## 0.1.5-alpha.1 — workspace preparation and native queue helper — 2026-10-30

- Add `native-advance` to journal and resume preparation of one pending native
  candidate; checks, review and integration remain separate authorized actions.

- Add native `queue_pending` for bounded discovery of pending entries without
  saved entry IDs. Pages are repository-scoped live reads, not integration claims.

- Synchronize newly materialized files in bounded batches (up to 32 open files and
  four workers per active preparation). Every file still completes synchronization
  before the manifest and parent directories are synchronized and the workspace
  is published; write, thread creation or synchronization failures abort preparation.
  No object format, database schema or public API changes.

- Add an opt-in source-import benchmark with an actual CLI/service/PostgreSQL
  sample and explicit scope limits; no performance superiority claim.
- No schema migration from 0.1.4. Stop tasks/workers and the service before updating
  binaries together; retain source data, credentials and private retry journals.
  Native queue helpers remain experimental; Connected PR Preview scope is unchanged.

- Publish [signed Linux x86-64/ARM64 packages](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.5-alpha.1)
  after installed runtime CI and independent signature/subject verification.
  MCP external task tools in the later 0.1.6 release are not part of this tag.

## 0.1.4-alpha.1 — external agent API contexts — 2026-10-29

- Add `api-run-create/status/close`: pin an exact source and accept immutable
  proposals from a controller with its own execution environment. Explicit API
  delivery and external provenance do not assert runtime isolation or test success.
- Retain accepted changes after logical close; fence new writes and preserve
  idempotent receipts. Managed runtime preparation/capture remain separate.
- Add schema 032; stop services/workers, back up, install the new binaries and
  explicitly migrate with the new CLI before restarting together. See [the API workflow and upgrade contract](docs/external-api-runs.md).
- Publish [signed Linux x86-64/ARM64 packages](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.4-alpha.1);
  installed API and managed/native runtime scenarios passed before signing.
  Independent verification matched source, subjects, invocation and metadata hashes.

## 0.1.3-alpha.1 — local service diagnostics — 2026-10-29

- Add `doctor --config` for redacted local configuration, path, database and schema
  diagnostics without implicit provisioning. See [scope and repairs](docs/doctor.md).
- Publish signed Linux x86-64/ARM64 packages tested through installed runtime CI.
  This does not certify full deployment health or a fresh live GitHub/LLM trial.

## 0.1.2-alpha.1 — resumable workspace requests — 2026-10-28

- Add `client workspace-new`: persist a generated workspace ID and request key
  before requesting preparation; reuse the state file after a lost response.
  See [workspace requests](docs/workspace-new.md). Existing permissions and
  explicit node/runtime preparation remain required.
- Signed Linux x86-64/ARM64 packages exercise the new command and receipt replay
  in installed managed-runtime CI. No new live GitHub trial is asserted.

## 0.1.1-alpha.1 — setup fixes — 2026-10-28

- Report an actionable, redacted error when the configured PostgreSQL schema
  cannot be resolved before migration or startup. Schema creation remains an
  explicit operator action; existing migration and durability checks still apply.
- Publish signed Linux x86-64/ARM64 packages and an [installed ARM64 setup report](docs/evidence/connected-preview-setup-20261028.json).
- Add one [Connected setup path](docs/connected-pr-preview.md) covering the installed
  binary, schema, Connected authority and minimal App/local permissions.

## 0.1.0-alpha.1 — Connected PR Preview — 2026-10-28

Signed Linux x86-64/ARM64 packages and installation commands are in
[the release](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.0-alpha.1). The installed ARM64 two-agent workflow published two
real draft PRs, retained publication identities on re-entry, cleaned both workspaces
and exported the retained changes to verified ordinary Git bundles. Temporary
service access was revoked. See [the scoped report](docs/evidence/connected-pr-preview-20261028.json).
The preview supports the documented Linux operator profile: exact-revision
workspaces, two isolated scripted tasks, immutable changes and proposed GitHub
PRs. GitHub handles checks, review and merge. The helper preserves operation IDs
and Rust publisher journals across uncertain replies; it does not provision a
host, issue credentials or operate a merge queue.

Standalone, full Connected publication disaster recovery, remote workers, S3,
VFS and structural merge remain outside this first preview. There is no production
support or measured performance advantage. Standard ELv2 has no workspace limit.

## Unreleased component history

- Versioned canonical objects, immutable directory trees and exact change preconditions.
- Local immutable object storage with digest checks and no-clobber publication.
- Bounded native history traversal and all best merge bases.
- Bounded native snapshot merge with exact sibling renames, structured conflicts and real-Git reference tests.
- PostgreSQL idempotent transactions, repository fencing and leased outbox.
- Exact validation-context binding and fail-closed evidence evaluation.
- Object catalog, durable upload receipts, persistent root pins and generation-safe retirement.
- Native ChangeSet intake with immutable versions, execution lineage, atomic pins and process-loss replay.
- Repository credentials, local Unix-socket service and CLI, immutable delivery profiles.
- Bounded native graph uploads with durable completion and restart/replay.
- Explicit native directory capture and resumable import from a private local pack.
- Authenticated workspace baseline listing and verified file download with lifecycle fences.
- Managed isolated agent execution with durable requests, resource limits and process-loss recovery.
- Resumable immutable ChangeSet API/CLI with server-computed trees and exact run/base lineage.
- Native policies, refs and serial integration queue with exact candidate checks/reviews, atomic publication and crash-safe CLI/API replay.
- GitHub App bindings and owner-requested exact source import, scoped read access, private Linux download and resumable full-history acceptance without publication permission.
- Experimental native GitHub queue delivery with explicit owner/bridge grants, exact-head GraphQL dispatch, retained legacy async-result recovery and separately authorized dequeue. Uncertain writes are not automatically retried.
- Retained queue membership, actual main and candidate parents, with scoped reads and exact signed-event correlation after process loss. Complete group/check/policy/final-tree verification remains pending.
- Exact candidate-check collection linked to retained membership, with separate push/merge-group suite identities, bounded read access and crash-safe replay. Attempt, workflow definition and final merge verification remain pending.
- Explicit selected workflow-attempt/job/check collection, with immutable source linkage and separate current-attempt comparison. Trusted definitions and final merge authorization remain pending.
- Owner workflow policies with immutable queue pins, generation-fenced dispatch, bounded executed root-file capture and crash-safe replay. A file match does not certify runtime context, host policy or final merge.
- Exact published-candidate identity/tree/parent and target-ancestry observations, bound to retained membership with crash-safe replay. CI context and complete merge admission remain separate gates.
- Owner-approved managed checks of exact imported GitHub queue candidates, with shared trusted runtime evidence, revocation fences and retained receipts. Required App-check publication and full live Connected acceptance remain pending.
- Managed checks of published PR heads before queue admission, sharing the same runtime and scoped lifecycle. PR evidence is separate from group evidence; populated group records survive the additive schema upgrade.
- Execution-derived required App-check publication with explicit owner/bridge permissions, one-shot dispatch, immutable reports and CLI recovery after lost replies. An uncertain write is not retried; full live Connected admission remains a release gate.
- Contract tests and product documentation.

Earlier entries describe component increments, not completed mode releases.
