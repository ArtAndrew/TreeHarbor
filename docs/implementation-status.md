# Implementation status

## 0.1.43-alpha.1 — early server receipts for a pair of Connected changes

A controller can reserve two ChangeSet IDs before launch and save the workers’ changes to PostgreSQL as soon as the workers stop. The service verifies a Git path proof and computes both result trees. The same principal can recover the two edited files, original bytes and task IDs from a fresh controller. The saved changes remain in `awaiting_base` until their native versions exist. [Operator guide](../examples/early-tree/README.md) · [Protocol and limits](early-changes.md) · [Comparison with 0.1.42 and Git](benchmarks/early-changesets-v043.md).

## 0.1.42-alpha.1 — batch related objects during a local history import

The Rust client and service support dependency-ordered batches for local full-pack imports. A client can resume its upload against an older service. Each acknowledged group has checked object identities, durable bytes and a committed record of its dependencies. The importer finishes the native base before the submission controller can record a ChangeSet. [Wire format and retry behavior](source-blob-batches.md#upload-a-group-of-related-frames) · [Two-worker timings, interruption and Git exports](benchmarks/import-changesets-v042.md).

## 0.1.41-alpha.1 — start two full-tree edits before history import finishes

The [early full-tree controller](../examples/early-tree/README.md) gives two Linux workers private writable views from a pinned Git commit. Each can edit one declared file anywhere in the supported tree. A stopped pair can be captured on persistent disk while history imports. After import resumes, the service saves each edit as a separate ChangeSet with its original run and base.

## 0.1.40-alpha.1 — resume parallel tasks and reduce cold source imports

The [Connected pilot helper](../examples/connected-pr/README.md#run-a-pilot-from-one-github-commit)
starts from a full GitHub commit on a provisioned operator host. Two named tasks
have separate workspaces, task identities and draft PRs. The [early checkout
controller](../examples/early-checkout/README.md) can resume interrupted
preparation and verify a second pinned file used as read-only task input.
These paths are intended for operator-assisted pilots.

File-only nodes can experiment with [reusing verified regular-file data](experimental-cow.md)
when building an image for a changed commit. The prepared images remain
independent. Select this option explicitly and include its disk costs when
comparing with Git.

Cold imports can group more small blobs per local request and overlap durable
file syncs. Packed conversion now verifies the graph once during capture and
checks the published file identities. Opening the finished pack independently
still verifies every frame. [Source upload protocol](source-blob-batches.md)
· [Packed Git import](git-import.md#packed-local-git-import-manifest-v4).

## 0.1.39-alpha.1 — review past GitHub bindings after returning to Connected

Restore review covers operations from earlier GitHub connections after a round trip
through Standalone. Operators can select a replacement publisher from the current
Connected epoch once every retained connection passes review. [Operator procedure](restore-review.md#after-returning-from-standalone).

## 0.1.38-alpha.1 — export observed PR source during recovery

A repository reader can download the exact saved head of an observed Connected
pull request while the GitHub publisher is offline. The server verifies the
repository epoch and durable PR pin on each read and at completion.
[Export and verify the Git commit](live-source-export.md#recover-the-recorded-head-of-a-connected-pull-request).

## 0.1.37-alpha.1 — recovery with PostgreSQL's default schema

The 0.1.36 ARM64 package verified a Connected backup containing two accepted
changes, then stopped during staging because the archive tried to create
`public` in a fresh PostgreSQL 18 database. The staging fix handles that archive
layout and revokes old service tokens before returning a staging receipt.
Quarantine and GitHub reconciliation follow staging.
[Retry an affected backup](restore-stage.md#retry-a-public-schema-restore).

## 0.1.36-alpha.1 — keep a completed Standalone run

The two-agent example can retain a Git bundle, a verified native backup or
both. The backup includes the source objects, database and native queue journal.
[Run the example](../examples/standalone/README.md#keep-a-native-backup) ·
[Recover the repository on another host](standalone-host-recovery.md).

A November 19 recovery drill used the signed 0.1.35 ARM64 package on two
Linux VMs with independent PostgreSQL clusters. After the source VM stopped,
the replacement served all three original branches, seven commits, four
change versions and three recorded checks. A new branch survived a service
restart and a retry. [Checkpoint and results](evidence/standalone-host-recovery-20261119.json).

## 0.1.35-alpha.1 — recover a GitHub queue request

After an interrupted queue command, run `github queue --recover-only` with the
original queue ID and journal. If delivery already started, the CLI reconciles
the existing attempt. If the request is still pending, the operator can decide
whether to send it. The two-agent pilot uses ordinary GitHub review and merge.
[Signed Linux packages](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.35-alpha.1) · [Queue recovery](github-queues.md#run-the-assigned-bridge).

On November 19 the installed Linux ARM64 package read a pending request twice
before the operator enqueued PR #14 once. GitHub merged the checked commit.
After a service restart, TreeHarbor returned the same digest for that merge.
PR #15 remained a draft. [Single-PR trial and evidence](demo.md#verify-a-merge-after-restarting-treeharbor).

## 0.1.34-alpha.1 — retry a Git-compatible workspace request

In Connected, `client workspace-new --git-compatible` saves the workspace ID
and request key before it contacts the service. A retry with the same file
can recover the original receipt. Use a fresh file when the agent moves to
another base commit. File-only workspaces still use the original state format.
[Workspace creation and recovery](workspace-new.md#keep-private-git-history-for-a-task)
· [Run a pair on another commit](../examples/connected-pr/README.md#run-another-pair-after-the-base-branch-advances).

On November 19 the signed ARM64 package also recovered a real GitHub draft PR
after an interruption between its publication and the operator's journal write.
Both tasks' exported commits matched their PR heads after workspace cleanup.
[Trial with PRs #14 and #15](demo.md#retry-after-github-accepts-a-pr).

## 0.1.33-alpha.1 — configure a pair from saved source and placement

The [Connected example](../examples/connected-pr/README.md#configure-one-immutable-task-pair)
can generate its private v1 config from a completed Git import and two prepared
workspace replies. It checks the approved source, repository, workspace IDs and
registered storage slots. It creates six task IDs and six operation keys, and
refuses to overwrite the resulting config. `check` still reads both placements
from the running service before the operator starts the tasks.

The operator supplies the two registered nodes, runtime, credential paths,
approved commands and selected output files. Deployment, GitHub App setup
and runtime registration are still operator tasks.

In a local PostgreSQL trial, the Rust CLI returned the same imported source
for both nodes. The setup command consumed
the replies, `check` read both live workspaces, and cleanup removed both. The
recorded GitHub PR trial is shown in the [two-agent demo](demo.md).

## 0.1.32-alpha.1 — confirm a created GitHub check after a missing read

`github check-publish` can confirm a check when GitHub accepts its creation
and an immediate read of the returned ID gets a 404. The publisher reads the
checks on the same commit twice. It reports delivery only when the stable
result matches both IDs and the contents of the creation receipt. If the lookup
is inconclusive, the operator can use the original journal and `--recover-only`.
[Operator guide](github-check-publications.md#request-and-run).

All 17 local HTTP tests in the check-publication suite passed. They cover an
exact match, a missing check, drift, duplicate results, conflicting provider
IDs and a single create request. In the earlier live run GitHub merged
[acceptance PR 12](https://github.com/TreeHarbor/TreeHarbor-acceptance/pull/12).
The operator's log identified the publication stage but did not record which
request returned 404. TreeHarbor's final merge receipt for that trial is still
outstanding.

## 0.1.31-alpha.1 — smaller local Git import packs

`git-import --packed` and `github import --packed` can store all reachable
native frames in a single file. The default layout still writes a file per
object. A Connected bridge can produce its scoped Git workspace pack with
either layout. Older clients can continue to read the default layout.
[Capture and compatibility](git-import.md#packed-local-git-import-manifest-v4).

`cargo test -p treeharbor-service --test git_packs` passed all four cases,
including canonical bytes, corruption, concurrent publication and the Git
workspace pack's epoch. A local Connected transport test used PostgreSQL,
interrupted an upload, restarted the service and checked Git export. Its
completed `github import --packed` retry read the registered result without an
App key. A fresh import from a live GitHub App using this flag is still unverified.

## 0.1.30-alpha.1 — run a prepared pair to two draft PRs

The Connected example checks both placements before requesting either run.
`run-to-pr` saves the two changes and drives the existing Rust publisher. A
completed pair can report the original PR numbers from its journal after
cleanup. The helper still requires a provisioned service, two nodes and a
repository-scoped GitHub App. [Run the example](../examples/connected-pr/README.md#execute-and-publish)

Local driver tests cover a mismatched second placement, an interrupted PR
publication and restoring a missing journal file. They use a simulated GitHub
transport. The [recorded live trial](evidence/connected-pr-preview-20261028.json)
exercised the individual phases with two real draft PRs.

On Linux, the new helper replayed a copy of the 0.1.25 journal for
[PR 12](https://github.com/TreeHarbor/TreeHarbor-acceptance/pull/12) and
[PR 13](https://github.com/TreeHarbor/TreeHarbor-acceptance/pull/13) twice.
Both invocations returned the same saved identities in a container with no
network, service socket or credentials. This exercises the completed replay path.

The separate 0.1.29 queue trial after a mode transfer reached a
[successful check on the exact GitHub merge group](https://github.com/TreeHarbor/TreeHarbor-acceptance/runs/134627163167).
The five-minute trial ended with PR 12 still open. Final merge verification for
this workflow remains pending.

## 0.1.29-alpha.1 — batch reservations for first source import

The server can reserve 2–32 new file blobs together in PostgreSQL. If any
digest already exists, it rolls back that attempt and takes the usual path
for existing objects. Both paths enforce the upload deadline and byte limit.

Sixteen PostgreSQL upload tests and a service-level restart and replay test
passed. The mixed-batch case checks rollback, a busy object, and reuse of its
existing generation and hold deadline. All ten imports in the Linux benchmark
exported the exact original Git commit. The measured scope starts with an
existing local pack and ends when the server confirms the import.
[Timings and environment](benchmark-preparation.md#reserving-new-source-blobs-in-batches).

## 0.1.28-alpha.1 — grouped source catalogue publication

Source blob batches now use grouped catalogue reads and updates inside the
existing publication transaction. The server checks the full batch's upload
membership, object generations and unexpired reservations before marking any
objects live. Durable file writes, replay and the source pack format are unchanged.

Before the version bump, 15 real-PostgreSQL upload tests passed, including
rollback/restart, replaced generations and contention between two repositories.
The source-import service transport check, strict Clippy and formatting also
passed. The [paired Linux ARM64 benchmark](benchmark-preparation.md#first-source-admission-with-grouped-catalogue-queries--17-november-2026)
measured 15.42 s and 12.46 s median admission. Each sample exported the exact
original Git commit.

The [queue recovery guide](github-dequeue.md#re-enqueue-after-an-interrupted-attempt)
explains when an earlier dispatch blocks a new enqueue. An installed 0.1.27
trial recovered the old intent through explicit dequeue, recording positive
no-send evidence and an unmerged PR's absence. Full managed merge certification
remains open; this recovery did not enqueue or merge a PR.

## Earlier increments

Git bundle conversion syncs each new object in a private staging directory.
Before publishing a pack it syncs the shard directories, writes the manifest
and checks the complete pack. The existing atomic publication path then records
the final directory. The [Linux ARM64 comparison](benchmark-preparation.md#local-git-bundle-conversion-with-durable-staging--17-november-2026)
verified unchanged manifests, replay after interruption and exact Git export.

Connected configuration inspection checks the queue's minimum group wait and
check timeout against one applicable REST rule. A retained GitHub observation
reported 180 for a three-minute group wait. Replaying both reads with the
collector resolved the configuration mismatch. `cargo test -p treeharbor-github`
passed 132 tests, including transport cases that reject contradictory settings
and verify token revocation. See [host-policy settings](github-host-policy.md).

Source import batches consecutive blob frames over the local Unix socket.
Each bounded batch shares reservation and publication transactions while
keeping the existing upload budget and object durability checks. See the
[versioned request and replay rules](source-blob-batches.md).

Connected publication capture retains GitHub's merge timestamp in both reads.
The [candidate evidence reader](github-admission-evidence.md#check-timing-relative-to-merge)
links reported completion times to the exact selected check IDs and candidate.
Passed checks reported after the merge are distinguishable from checks reported
before it. Missing times and same-time observations remain unproven.

The [final merge reader](github-admission-evidence.md#verify-an-observed-merge)
joins the published Git commit to the exact required check and dispatch
receipts and the signed lifecycle of one merge group. It checks the latest
captures and remains usable after the queue entry disappears. Verification
is limited to the supported single-member `MERGE`/`ALLGREEN` profile,
with live certification still open.

Updated: 2026-11-17. This file describes implemented behavior and remaining release
gates. A foundation milestone does not complete either mode.

For a concise current overview, see [what works today](../README.md#what-works-today)
and the [roadmap](../ROADMAP.md). The entries
below retain evidence from individual increments. Their earlier statements about
unfinished work describe the scope at that time; they are not a replacement for
the current overview or the full [release gate ledger](#release-gate-ledger).

## Docker control plane (development)

The [container profile](../examples/control-plane/README.md) runs the service
with a local object directory and PostgreSQL socket. The image uses the static
binary from the Linux package. In CI both native Linux jobs save and reload the
image, compare its binary and license notices with the package, and run it as
the configured non-root user. The signing workflow consumes the resulting
package and image from the successful main attempt.

## Archived GitHub and Standalone handoff preview — 0.1.21-alpha.1

The signed Linux packages include the archived-repository transfer commands.
The local migration drill uses fixture host observations. Both packaged Linux
runtimes also passed the independent Standalone check and Git export workflow.
[Release](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.21-alpha.1) · [Signed Linux jobs](https://github.com/ArtAndrew/TreeHarbor/actions/runs/43176290810)

### Archived GitHub branch import preflight

[`github archive-preflight`](github-connection.md#verify-a-bundle-from-an-archived-repository)
matches a complete Git bundle against the observed branch inventory of an
archived GitHub repository. The shared importer converts each reachable Git
object once and verifies the native history and tree of each branch tip. The
result describes the observed source. Write-authority transfer is separate.

The Git bridge fixture restores shared and independent histories, a merge and
two branch names at one tip for both local Git object formats. Moved, omitted
and unexpected branch heads and advertised tags fail before native writes. The
GitHub transport fixtures check both complete paginated reads, archive changes,
repository token scope and revocation.

The [durable archive spool](git-import.md#durable-archive-branch-spool-v1) retains
one verified native graph for all the observed branches. The local test removes
the original Git repository and bundle, opens the spool through the export
command, and restores the exact branch tips and merge graph in ordinary Git.
Fingerprint mismatch, missing or corrupt merge-parent data, and attempts to
replace an existing spool are refused.

The [archive stage command](github-connection.md#stage-all-archived-branches-in-treeharbor)
uploads the union once, retains every distinct branch tip and closes the
upload in the same transaction as its receipt. It preserves the original
Connected binding and epoch. The PostgreSQL test exercises a failure before
commit, rejects a missing independent branch and a mismatched Git tip, and
replays the same completed receipt after a service restart and upload expiry.

The [server-side verification command](github-connection.md#verify-the-retained-git-history-on-the-server)
reconstructs every named Git tip from the permanently pinned native source in
one Rust projection. It records a proof only for the active binding and epoch
after checking the complete object set. The transport test withholds a merge
parent, verifies exact replay after restart, and revokes the binding between
projection and proof recording.

`github archive-inventory` adds two complete read-only snapshots of branch and
tag tips and open pull requests. The transport fixtures cover pagination,
annotated tag identities, open fork PRs and rejection of changes between reads.
The inventory supplies the data needed to preserve those refs and proposals
at handoff.

The [fresh archive observation](github-connection.md#record-a-fresh-host-observation-for-the-verified-history)
links one assigned bridge report to a verified source receipt and active
epoch. It retains complete tags and open PRs in the bridge's private journal
and records their digests and exact Git branch tips in PostgreSQL. The
transport test rejects stale timestamps, moved tips and another bridge, and
replays the committed receipt after restart and binding revocation.

The offline [archive-preserve command](github-connection.md#preserve-the-observed-git-refs)
matches a complete Git bundle to the saved observation. The CLI fixture
removes the original repository, input bundle and observation directory.
Ordinary Git restores the exact ref set, annotated tag bytes, tag-only commit,
lightweight tree and blob tags, and a fork PR's head, payload and merge base.
The command refuses missing pull refs, a wrong tag type, a missing PR base,
unreachable objects, filtered bundles and truncation without publishing an
output.

[Archive retention and recovery](github-connection.md#retain-and-recover-the-archive)
store the exact bundle and manifest as one pinned object graph. The server
checks the stored bytes and its own observation receipt before recording
retention. The PostgreSQL CLI fixture injects a failure before the receipt
commit and retries the same upload. It removes the local input and
recovers the identical archive after revoking the GitHub binding. With one
object file missing, recovery refuses to publish a directory.

The same fixture runs cold backup and restores the archive from a separate
PostgreSQL database and object store after removing access to the old storage.
It verifies refusal of the old credential and exact recovery with a newly
issued owner credential. Ordinary Git restores the fork payload and annotated
tag from the recovered bytes. Native proposal import and the write-authority
switch remain separate work.

The [archive-proposals command](github-connection.md#prepare-native-proposals-from-the-archive)
produces durable native source and patch objects from the exact archived PRs.
The CLI fixture verifies the patch against ordinary Git's merge base and
shows that a file added only on the current target is outside the patch.
The same fixture records criss-cross and unrelated histories for resolution,
and compares the original pull identities after source loss. The PostgreSQL
fixture also prepares a fork proposal from the cold-restored archive.
The [archive-proposals-stage command](github-connection.md#retain-the-prepared-proposals-on-the-server)
verifies the exact archive manifest, Git commit projections and canonical native
deltas from the uploaded frames. It uses the ordinary object catalogue and
atomically retains the verified roots and the stage receipt. The real
PostgreSQL fixture rejects a forged patch, rolls back a failed receipt write,
completes the original upload on retry and recovers the pinned manifest from
a cold backup. The stage creates no native refs or accepted ChangeSets.
The [archive-activate command](github-connection.md#activate-standalone-from-an-archived-repository)
uses a second matching observation of the archived host to switch an idle
Connected repository to Standalone. Schema 34 stores the original GitHub
pull identity separately from agent runs. The transaction initializes native
refs, imports ready proposals, revokes the old binding and increments the
epoch. Unresolved pulls keep their source in the staged archive. Ready
proposals enter native review with their original discussion link and fresh
validation requirements.

The PostgreSQL/CLI drill uses a real archive with three branches and a fork
PR. It rejects a changed inventory, an active lease, a missing pin and a
credential without both permissions. A forced receipt failure rolls back the
whole transfer. After a service restart the same request succeeds, exact
replay returns the receipt and old-epoch writes are fenced. The native rebase
and candidate review show the original PR identity. A separately authorized
validator and reviewer supply fresh evidence before landing. Ordinary Git
recovers the landed payload and the original merge history from export.
Schema 34 also passes a populated schema-33 agent lineage upgrade.

The [frozen Standalone export](git-export.md#freeze-standalone-writes-and-export-a-handoff-bundle)
captures every branch in the same transaction that fences native writes.
The freeze is durable across restarts. The service leases only its captured
branch roots, and the client publishes a Git bundle, projection and freeze
proof together. An owner can resume at a new epoch while the destination
remains fenced.

The PostgreSQL and CLI drill uses three native branches after archive
activation and a native landing. It verifies busy and rollback paths, exact
replay after restart, root and credential fences, and Git recovery of all
branches. Resuming during the Git projection fences final export publication.
The prior live Git export drill still verifies criss-cross history and scoped
reads across a restart.

The [reverse GitHub handoff](git-export.md#return-write-authority-to-github)
recomputes the frozen branch mapping from native history on the server. An
assigned bridge verifies the full set against the pinned archived repository
using a short-lived read token. An owner can activate Connected while the
target stays archived. The transaction advances the epoch, creates a fresh
binding, retains native refs and proposals and invalidates old queue work.
The host continues to enforce its own CI and review policy after unarchival.

The PostgreSQL transport drill covers both authority changes, real Git bundle
export, stale and mismatched observations, rollback, exact replay after
restart, old-epoch refusal and preparation of a retained proposal in the new
epoch. External host observations in this transport drill come from fixtures.

On November 16, 2026, the signed Linux ARM64 0.1.23 alpha completed one
Connected → Standalone → Connected trial on a test GitHub repository. It
imported 13 branches and eight open pulls, landed the test change after an
exact check and review, and froze its native refs. Ordinary Git verified the
export of all 13 tips before one test branch advanced on GitHub. After a
service restart, the archived destination matched the projection. TreeHarbor
activated Connected, replay returned the same receipt, and the old native
writer was refused. GitHub was unarchived and the new binding passed its read
probe. Publication and queue verification on that binding and a live repeat
transfer after new GitHub history are open.
[Signed release](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.23-alpha.1) ·
[Test PR](https://github.com/TreeHarbor/TreeHarbor-acceptance/pull/11)

### Repeat transfer after GitHub advances — 0.1.22-alpha.1

Archive activation can resume Standalone after a completed handoff back to the
same GitHub repository. It verifies the previously exported graph, preserves
existing native commit identities and attaches new Git commits to their exact
parents. Schema 035 records existing branch updates with the old and new heads.
Activation requires each previously exported branch to retain its prior history.
Missing or diverged branches leave the Connected epoch active.

The transport test advances the Git graph with a merge and an extra branch
between the two transfers. It exercises the populated schema 034 upgrade,
failure at the activation receipt, exact replay, native parent identities and
the Git export of every archived branch. GitHub observations are fixtures.

Both [signed Linux packages](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.22-alpha.1)
passed installed runtime checks, including recovery of all Git branch tips and
the exact merge graph. The signed ARM64 package ran its bundled
[Standalone example](../examples/standalone/README.md) offline. Two agents
edited the same file, a fresh check and review cleared the resolved change,
and ordinary Git recovered the landed content.

## Export multiple branches to Git — 0.1.20-alpha.1

[Git export](git-export.md#export-several-branches) can combine completed source
packs into one bundle. It validates each pack's complete history and compares
the restored branch names and Git tips before publishing. Branches can share a
tip and shared objects are projected once.

The PostgreSQL transport test exports four Standalone branches from a restarted
service. Ordinary Git restores the two criss-cross histories, an independent
root, and two names for one tip. The test checks exact original Git IDs and
file bytes. Removing a shared object from one input prevents publication even
when another input still has it. The archive carries source history. Repository
backup and transfer of write authority have their own gates.

The read-only [`ref_snapshot` action](native-integration.md#capture-the-current-branch-tips)
captures the complete branch set and authority epoch in one transaction. The
transport trial uses that snapshot for the export. It checks the empty result,
repository scoping, stale epoch and credential revocation, and refusal when the
complete set exceeds 128 refs.

The [`client git-export` command](git-export.md#export-all-branches-from-a-live-standalone-repository)
captures the same snapshot and verifies one full source pack per distinct head
before writing the bundle. The PostgreSQL fixture used a read-only credential
after restarting the service. Ordinary Git restored four branches from the
live export. Its native-to-Git mappings matched the manual multi-pack export,
and a stale epoch failed before publishing any output. The fixture verified
temporary pack cleanup.

Both signed Linux packages restored 15 branch tips and the exact merge graph
from a backup. Missing and corrupt second-parent data each caused export
to stop before publishing a bundle. A fresh ARM64 installation also ran
the export command's help and version checks.
[Release](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.20-alpha.1) ·
[Signed Linux jobs](https://github.com/ArtAndrew/TreeHarbor/actions/runs/43006261815)

## Leased controller tasks — 0.1.19-alpha.1

[Remote task assignment](remote-tasks-v1.md) queues an exact registered base
and profile for named external controllers. Each worker uses a distinct agent
principal. The server allocates a new workspace and run on reclaim, rejects
expired source and proposal access, and stores the first accepted ChangeSet
with the task's terminal state. Acceptance closes the logical workspace and
preserves independent ChangeSet pins. Runtime execution and its local journal
remain with the controller.

The PostgreSQL tests raced two workers, replayed claim and renewal, fenced an
expired source session and active upload, and reclaimed with a new run. A
forced receipt failure rolled back both the accepted version and task state.
Retry and cleanup preserved the accepted graph. The HTTPS CLI test exercised
expiry on the database clock, delivery of the same base to a second worker,
submission and receipt replay. Populated legacy migration and API tests passed.
Managed remote runtime recovery on two separate hosts remains a release gate.

An independent ARM64 development trial started with the signed 0.1.18-alpha.1
installation and migrated a populated database from schema 032 to 033. Two Linux
worker VMs used an external controller and gVisor. The controller rejoined the
same running process after a disconnect. After the first node stopped, the
second claimed the expired task, and the first node's late proposal was refused
after reboot. The second worker recovered the original acceptance after a lost
response. The retained patch matched the expected bytes in ordinary Git.
[Implementation PR and CI](https://github.com/ArtAndrew/TreeHarbor/pull/177)

The independent trial was repeated with the signed 0.1.19-alpha.1 archive.
It verified the cold backup inventory, the old and new schema boundary,
process rejoin, reassignment, one retained receipt and the exact Git patch.
[Release](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.19-alpha.1) ·
[Signed Linux jobs](https://github.com/ArtAndrew/TreeHarbor/actions/runs/42857008927)

## Controller source checkout — 0.1.19-alpha.1

[`source-checkout`](source-reads.md#prepare-a-controller-directory) prepares a
private directory on a controller's host from an owned workspace and its
registered selection. It verifies the snapshot, paginated directories, selected
blobs, modes and links, then checks the live fence before a no-clobber rename.
It uses the existing Unix and HTTPS APIs and requires no server upgrade.

The macOS ARM64 CLI/HTTPS/PostgreSQL integration test passed for a full and a
sparse checkout. It checked executable modes, relative links, refusal to
overwrite edits, stale generation, byte limit, task close and token revocation.
The same scenario submits a ChangeSet, loses the reply and recovers its single
receipt after restart. Managed remote worker leases and dispatch remain open.

A separate macOS ARM64 development client used the signed Linux ARM64
0.1.18-alpha.1 server over TLS. It selected an executable from the second
page of a 259-entry directory, copied only the requested files and refused
an escaping chain of symlinks without publishing the destination.

## Reuse an imported Git pack — 0.1.18-alpha.1

A co-located node can take a verified Git pack from a fresh Connected import
via [`--git-import-pack`](local-node.md#reuse-an-imported-git-pack). It keeps the
live source authorization and native file preparation, and installs private Git
metadata under the same strict checks as projection. A missing or invalid cache
entry uses native projection. The importer retains the original pack only when
its object set matches the complete reachable history of the selected commit.

Git integration tests cover SHA-1 and SHA-256, exact history, unrelated bundle
objects, scope mismatches and pack corruption. The receipt is versioned and
tested against a fixed vector. Two Linux ARM64 pairs verified the original pack
in sixteen workspaces and cut the first four-workspace batch from roughly 1.7 s
to 0.85–0.87 s after import. [Measurements and scope](benchmark-preparation.md#reusing-the-pack-from-import--10-november-2026)

A separate Linux fixture changed one byte in the retained pack after import.
The node used native projection, produced the exact Git history and a clean
working tree, and completed workspace deletion. The signed ARM64 package
passed reuse, corruption fallback, cleanup and Git export on an independent
installation. That trial also switched between signed 0.1.17 and 0.1.18
on one disposable native store. Both Linux architectures passed installed
runtime and revision-image checks before signing.
[Release](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.18-alpha.1) ·
[Signed build](https://github.com/ArtAndrew/TreeHarbor/actions/runs/42829202104)

## Git pack projection — 0.1.18-alpha.1

The Git bridge projects verified leaf objects from their first traversal
read and buffers temporary pack writes under both existing byte budgets.
Typed graph validation, original Git identity, pack verification and final
durability still apply. The [paired ARM64 trial](benchmark-preparation.md#first-build-git-projection--10-november-2026)
reduced the pack-building phase and verified identical resulting pack bytes.
Its total first-batch results vary, and the baseline Git worktree remains
faster for initial preparation in that workload.

## Bounded revision images — 0.1.18-alpha.1

Fresh dedicated ext4 source volumes can opt in to
[multiple exact images](experimental-cow.md#multiple-revisions-on-one-source-volume).
The existing single-image profile remains available. The node reopens and
detaches each workspace using its original lower image, and refuses new keys
when the configured capacity is full.

A development ARM64 run with PostgreSQL and gVisor prepared an updated
revision while the original runtime kept writing after worker loss. The
worker reclaimed that container, and both agents' retained proposals recorded
their respective bases. Cleanup of the first workspace left the other running.
The test refused a third image at capacity, reused an existing image, and
replayed cleanup after a worker died before the database acknowledgement.

[Signed 0.1.16 benchmark data](benchmark-preparation.md#adjacent-revisions-on-signed-0116--10-november-2026)
records the first-build cost on two adjacent revisions. The new profile
provides coexistence. It still builds a new image on a cache miss.

## Standalone empty repository — 0.1.17-alpha.1

[`source-pack --empty`](native-integration.md#start-a-new-project-with-empty-history)
creates a complete version 3 native pack with zero files and one parentless
commit. It has the same durable output and import contract as existing packs.
Selected-directory capture continues to use version 1. The empty option
rejects a source directory or path selection. A protected native ref and
its policy are configured through the existing repository-scoped commands.

The installed native acceptance starts from the empty revision, runs an agent
and a separate check to publish the first file, and then runs the two-agent
conflict, fresh review/check, recovery and Git-export drill on that history.
Full two-mode acceptance also requires migration and Connected queue and
publication recovery verification.

The [0.1.17-alpha.1 release](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.17-alpha.1)
ships the tested Linux x86-64 and ARM64 packages. The [signed producer](https://github.com/ArtAndrew/TreeHarbor/actions/runs/42787341454)
installed and exercised each archive before attesting it.

## Restricted agent HTTPS — 0.1.17-alpha.1

The [agent HTTPS profile](agent-https.md) adds an opt-in TLS 1.3 listener next to
the local Unix socket. An external controller can register a task, read its exact
source and submit an immutable proposal with its repository-scoped credential.
The CLI checks the certificate and server name against an explicitly provided CA.
The listener limits its own connections and rejects operator-only routes and
command methods even when the token has the corresponding local permissions.

The Connected PostgreSQL transport test exercised the actual CLI, TLS and object
store. It rejected a wrong CA, name, tenant and repository, a revoked token,
oversized JSON, plaintext and local-only operations. The handshake deadline
closed an idle connection. The test left a submission reply unread, verified
its commit in PostgreSQL, killed the server, and recovered the same receipt
and a single stored ChangeSet version on retry. The accepted diff remained
readable after logical close. Existing Unix-socket proposal replay passed in
both authority modes.

An independent ARM64 install accepted, replayed and read a retained proposal
from a separate macOS controller over HTTPS. The controller supplies execution.
Managed worker scheduling and execution on separate hosts remain open.

## Pinned first-run guide — 2026-11-10

The [first-run guide](try-treeharbor.md) pins the signed 0.1.17-alpha.1 archive
and uses its bundled helper with the Git-compatible workspace option.
It gives the exact download, attestation and installation commands and separates
the install checkpoint from service, App and runtime preparation.

In the earlier 0.1.16-alpha.1 trial, a fresh public ARM64 download matched source
`c48c14b52c64a8ffb8b32cfd26ae4a565216a359` and checksum. Installation in a new
Linux directory preserved the CLI, runtime init and pair helper digests.
`python3 -Bu scripts/test-native-checks.py --overlap-only` then used those
installed binaries on a disposable PostgreSQL/gVisor fixture with external
network disabled. Both agent placements were cleaned up, the overlapping changes
required resolution and fresh checks/review, and ordinary Git restored the
retained history. This run covers the local native lifecycle. The complete
Git-compatible flow with live GitHub publication and a real coding agent has
its own acceptance gate.

Earlier full CI baseline: [PR89](https://github.com/ArtAndrew/TreeHarbor/pull/89),
published on 2026-10-28 after all six required checks passed. Both Linux runtime
jobs built, installed and tested the actual packages; their retained archive and
sidecar hash chains were verified without a duplicate offline package build.
The [CI run](https://github.com/ArtAndrew/TreeHarbor/actions/runs/40657685319) passed
414 ordinary tests on Linux and 412 on macOS, 332 real PostgreSQL contracts,
14 static-runtime unit tests per Linux architecture, installed runtime/controller/
managed/native workloads on x86-64 and ARM64, and webhook TLS/failure tests.
These correctness checks do not establish complete mode readiness or performance
superiority. The installed native workload includes deliberate replacement-node
recovery; live GitHub recovery remains a separate release gate.

## Git-compatible Connected workspaces

The Git bridge can seed private Git metadata for a trusted, already prepared
full tree. It checks the projected commit against the pinned Git identity,
builds and checks an independent object database and index, then installs
`.git` atomically. Git does not check out or filter the prepared files. The
bridge tests use real SHA-1 and SHA-256 repositories and verify that a local
commit, hard reset and garbage collection in one checkout leave the other
checkout and the imported source intact.

The metadata layer can reserve a Git-compatible preparation for a full Connected
tree whose original Git identity comes from a completed import in the current
repository epoch. The node's source access is tied to the exact preparation
lease. It cannot use that permission for ordinary repository exports. Each
batch checks authorization, workspace generation and the live worker when
opening the source objects. The PostgreSQL contract covers expiration, reclaim,
draining and rejection of a file-only readiness acknowledgement.

Connected 0.1.13-alpha.1 can explicitly request and prepare this format with
`workspace-create --git-compatible` and `node prepare-once --git /path/to/git
--workspace WORKSPACE_UUID`. The node publishes the full files and private `.git`
together. A versioned receipt binds the exact Git origin to the placement. An
actual Git/PostgreSQL transport test recovered the same placement after an injected
database acknowledgement failure, reopened it with edited files and `.git` metadata,
and cleaned it up.

Managed Connected agent execution and stopped-file capture also use the original
placement binding. A local Linux/gVisor transport test runs real Git inside the
agent, changes HEAD and the index, corrupts `.git/config`, and accepts the file
edit as a ChangeSet against the exact imported base. Its acceptance result replays
after workspace cleanup. The test uses actual PostgreSQL and fixture GitHub
authority evidence. Managed validation retains separate pristine native inputs.

[PR #149](https://github.com/ArtAndrew/TreeHarbor/pull/149) passed all six required
checks and the Git-compatible gVisor scenario on an installed development
archive. The [signed 0.1.13-alpha.1 preview](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.13-alpha.1)
passed installed runtime checks on both architectures. Independent attestation
verification matched the exact release source and all signed subjects. A separate
installation of the signed ARM64 archive passed the Git-compatible gVisor scenario
with fixture GitHub authority. See the [signed release receipt](evidence/connected-git-workspace-release-20261108.json)
and the earlier [development receipt](evidence/connected-git-workspace-pr149.json).

On 2026-11-09, the signed ARM64 executable ran two overlapping scripted gVisor
jobs against one exact commit in a public acceptance repository. Each used a
private `.git` and edited `src/lib.rs` independently. The test driver selected
Git-compatible workspaces with a local change to the packaged helper's readiness
predicate. The installed Rust executable was unchanged. Both exact changes were
accepted and published as separate draft PRs, and ordinary Git verified both
exports. The first export was taken after confirmed workspace deletion. The
second used the retained publication pack after the test driver stopped on a
volume path error before deleting that workspace. All six test credentials
were revoked. The trial covered publication through draft PRs.
[Agent A PR](https://github.com/TreeHarbor/TreeHarbor-acceptance/pull/6),
[agent B PR](https://github.com/TreeHarbor/TreeHarbor-acceptance/pull/7).

Development builds can reuse an exact, verified Git metadata seed on the same
node. A new preparation verifies its current source lease and copies private
metadata into a new placement. The original file validation, publication and
cleanup paths still apply. The [guarded Linux comparison](benchmark-preparation.md#repeated-git-compatible-preparation--9-november-2026)
records a first-read median of 301 ms on repeat preparations, versus 970 ms
before seed reuse and 99 ms for Git worktree in the candidate run. The initial
preparation had a median of 968 ms across four samples.

## Unreleased node preparation diagnostics

`node prepare-once` now exposes the materializer's existing counters in
`preparation_statistics`: source object reads/encoded bytes, source bytes written,
local bytes copied, logical workspace bytes and filesystem entries. Reopening or
recovering a published placement returns an explicit `null`; the observations
are not persisted or reconstructed from changed files. Existing readiness and
`recovered_baseline` semantics are unchanged. No persisted object format, database
schema or dependency changes are needed. See [counter meanings and limits](local-node.md).

Targeted real PostgreSQL CLI tests passed for both native source and Git history
import followed by preparation/reopening with Git absent from the node's PATH.
They check actual materialized content/counters, edited-file preservation and
unavailable historical statistics. These counters are diagnostic data, not a
latency benchmark, physical disk measurement or evidence of performance superiority.

The [phase probe](benchmark-preparation.md#preparation-phases--8-november-2026)
records five randomized waves per system for each of two deterministic fixtures.
The optimized macOS build verified and cleaned all twenty preparations.
The median node command took 411 ms on 131 entries and 5,519 ms on 2,051 entries.
It includes process startup, database operations and file preparation. The raw
reports retain the binary hash, commands' timings and materialization counters.

On a registered exclusive ext4 volume with Linux 5.8 or newer, fresh
preparation uses one filesystem sync for staged source files. The manifest and
publication still have separate durability barriers. An actual Linux `syncfs`
error test confirms that a failed barrier leaves no completion manifest or
publication. Ordinary directories retain batched per-file sync. The
[Linux A/B runs](benchmark-preparation.md#dedicated-ext4-volumes--9-november-2026)
record 320 verified preparations. On this native fixture with four tasks,
the candidate reached a first read in a median 371 ms versus 1,690 ms in
the previous build. Git worktree remained faster on the sampled setup.

Protected read batches now reuse the validated local store for each object
generation. The same catalog transaction protects every open and every
descriptor still verifies its own bytes. Manifest encoding uses buffered
writes with identical bytes and the existing durability barriers. Paired
Linux runs recorded a Git-compatible repeat first-read p50 of 283 ms, down
from 317 ms with seed reuse alone. Git worktree reached 101 ms. The same
series includes file-only preparation and per-phase times.
[Four paired benchmark runs](benchmark-preparation.md#protected-reads-and-manifest-writing--9-november-2026).

A verified node-local source seed also serves repeat preparations with
fresh per-workspace copies. It opens the current source lease and validates
the exact delivered file set before writing or acknowledging a new placement.
The real PostgreSQL transport covers reuse in a new process with an edited
first workspace, then fallback and reconstruction after corrupting the seed.
Four paired local runs with separate cold nodes measured 247 ms median
for repeat Git-compatible preparation and 1,136 ms on the first wave.
The Git worktree repeat median in the candidate runs was 110 ms.
[Verified source file reuse benchmark](benchmark-preparation.md#verified-source-file-reuse--9-november-2026).

The source seed stores verified leaf contents in one bounded local file.
The node validates the cached manifest and each blob before replaying it
into a fresh writable workspace. An unreadable or damaged cache is rebuilt
from the authoritative source. The paired Linux runs measured a repeat
Git-compatible median of 194 ms with the packed seed and 207 ms with the
directory seed. The corresponding Git worktree median was 94 ms.
[Sequential source seed reads](benchmark-preparation.md#sequential-source-seed-reads--9-november-2026).

The [recorded Connected trial](demo.md) has an MP4 with six distinct scenes
verified by decoding, a static storyboard and a direct link to the GIF.

## Experimental Copy-on-Write preparation

An operator-controlled Linux prototype uses a verified lower tree and a
separate writable layer in each registered ext4 workspace volume. The real
prepare, run, capture and cleanup paths check the exact mounted view. A
Standalone PostgreSQL and gVisor test recovered the same view after a worker
stopped before readiness, accepted two independent edits, retried cleanup,
and verified the landed content in Git after conflict resolution and fresh
validation.

On a local two-CPU ARM64 host, four paired Connected benchmark runs verified
384 placements of a 2,051-file source at concurrency four. Median first read
on repeated Git-compatible workspaces was 127 ms with Copy-on-Write, 193 ms
with the regular guarded copy and 98 ms for Git worktree in the same
Copy-on-Write runs. The initial Git-compatible workspace took 1,452 ms with
Copy-on-Write and 1,023 ms with guarded copy. The source was already local and
OS caches were uncontrolled. These measurements used an unreleased prototype;
the packaged profile is recorded below. Source image lifecycle and reboot
recovery still require further work.

A bounded local batch can prepare four separate guarded slots on one node
against one source image per format. The two-format fixture used 17.9 MB for
its lower images on shared nodes and 71.7 MB on independent nodes. In the
same four-run comparison, the first Git-compatible batch reached all four
reads in a median 1.13 s, down from 1.73 s on independent nodes. Repeated
batches reached all four reads in 127 ms with a shared image and 116 ms
with Git worktree in the shared-image runs. All 384 completed placements
passed the content, Git history and cleanup checks. These figures cover
local preparation. The batch returns after all preparations and the test
cleans up each slot serially on a shared node.

On a second synthetic tree with 8,195 files, the same build verified
192 placements. With one Git checkout worker, repeat group medians were
152 ms for Git-compatible Copy-on-Write and 315 ms for Git worktree.
The first group took 2.75 s and 0.40 s respectively. The two-checkout-worker
run measured 339 ms and 1,156 ms for repeat groups, with substantially
more run-to-run variation. Both runs used local source and a two-CPU
Linux VM. This measures time through first file reads with all four
placements, before agent execution or CI.

The prototype also supports an explicitly registered, dedicated ext4 source
volume. It retains one verified volume descriptor before staging and uses
filesystem-wide writeback on supported Linux kernels. A durable ownership
record prevents assigning that source volume as an agent's writable slot.
Registration, reuse and publication share the image lock; changed registration
is rejected before claiming another volume. Existing source images are never
relocated. Missing or mismatched mounts require operator recovery.

The final optimized ARM64 build verified 72 placements on the 8,195-file
fixture. Its first Git-compatible group took 2,068 ms and repeated groups
had a median 161 ms; Git worktree in the same run took 572 ms and 335 ms.
All figures end at the last of four first file reads. These are local
prototype measurements, with five repeated groups and uncontrolled OS caches.
No runtime tasks execute during this preparation comparison. The 31 targeted
materializer/node tests passed, including the failed-writeback boundary.
The separate real-ext4 contract also passed ownership, changed-registration,
old-slot rejection and reopening checks. Required CI now provisions a disposable
source volume for that contract. These development measurements precede the
packaged, operator-only profile recorded below.

A [shared-node development trial](evidence/shared-node-work-20261109.json) then
passed on ordinary placements and on two overlay views of one source image.
Different agent owners edited the same source path. Stopping, capturing,
accepting and deleting the first task's workspace preserved the second task's
ongoing writes and the unchanged source image. Exact selection replay did not
relaunch tasks; an independently rejected wrong-node cleanup did not cancel
other work. The retained proposals passed the existing conflict/fresh-check/Git
export drill. The [bounded worker command](node-work-selection.md) is now packaged in 0.1.16-alpha.1.
It neither creates owner intents nor accepts proposed changes. Its normal-volume
variant is now part of the required installed-package CI and release workflow.
The operator-provisioned overlay profile subsequently passed the packaged
installation and installed-artifact checks recorded below.

Version 0.1.16-alpha.1 packages `treeharbor-cow-driver`, a Rust Linux helper using
direct mount/unmount calls and a lock held by the privileged process. It checks
the fixed layout and exact existing mount before mutation; it refuses elevation
from an executable or ancestor writable by the node account. The installer grants
no new host access. All three executables enter the archive, binary dependency
inventory and native-input report. Native-input report version 2 requires all
three identities; version 1 remains readable only for its original two binaries.

The development ARM64 helper passed an actual PostgreSQL/gVisor test covering
exact replay, wrong-source mount/unmount refusal, contention with a separate
process holding the mount lock, and unsafe executable refusal. A killed shared
worker reclaimed the same two container IDs, then captured/cleaned one task while
the other continued writing. Replays, unrelated operation failure, exact native
conflicts, fresh checks/review and Git export passed. The first boundary-test
attempt called a preparation-only API after requesting a run and was correctly
rejected; correcting that test order assumption yielded the complete pass.

Both required installed-package jobs now run this profile with the actual
archived helper, compare its protected installed copy byte-for-byte and exercise
worker recovery. The same checks run before signing. The
[deployment/recovery guide](experimental-cow.md) records the single-image,
256 MiB and no-automatic-reboot-recovery limits.

The [signed 0.1.16-alpha.1 release](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.16-alpha.1)
uses source `c48c14b52c64a8ffb8b32cfd26ae4a565216a359`.
Independent [main CI](https://github.com/ArtAndrew/TreeHarbor/actions/runs/42656233548)
(attempt 2) and the [signed producer](https://github.com/ArtAndrew/TreeHarbor/actions/runs/42661426400)
(attempt 1) passed. Both Linux architectures ran the installed managed/native
checks, including the protected helper and shared-worker recovery, before signing.
Independent online and bundled verification matched all eight signed subjects
per architecture and the exact source/workflow/producer invocation. A separate
installation of the signed ARM64 archive passed same-container recovery,
overlapping writes, capture/cleanup isolation, fresh conflict checks/review and
Git export. The [release receipt](evidence/cow-workspace-release-20261109.json)
records archive identities and the bounded scope. No fresh live GitHub PR trial,
new release performance measurement or production certification is claimed.

## 0.1.12-alpha.1 release scope

Current documentation additions: [first-run checkpoints](try-treeharbor.md), a
[36-second illustration of the recorded trial](demo.md), and a
[file-preparation comparison](benchmark-preparation.md) with a deterministic
131-entry fixture. Five randomized waves per system passed byte/mode/path
verification and cleanup. Median first read was 410 ms for TreeHarbor and 44 ms
for Git worktree on the sampled macOS ARM64 host. The probe uses a local optimized
build, loaded objects and uncontrolled OS caches; it is not a release package,
cold-cache, LLM, throughput or full-cost benchmark. The fixture was independently
regenerated with the same commit ID; both Python helpers passed syntax checks.
The walkthrough illustrates the existing 0.1.0-alpha.1 trial, not a new execution.

Published [0.1.12-alpha.1](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.12-alpha.1)
packages the operator-assisted recovery additions described below. Use the [Connected recovery guide](connected-recovery.md) for their order,
roles, upgrade boundary and limitations. The development trial keeps its actual
archive/source identities; it is not a trial of every later release binary.
Published artifacts and exact signed-build evidence belong to the selected
[release record](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.12-alpha.1).
Source/tag `ae3fe17f1b5dd92211c9ecbdb500267bb6832690` passed
[main CI](https://github.com/ArtAndrew/TreeHarbor/actions/runs/41434421570) and
[signed producer 41436173654/1](https://github.com/ArtAndrew/TreeHarbor/actions/runs/41436173654).
Both architectures exercised installed managed/native and cold-restore workflows.
Independent online/bundled attestation verification matched all eight signed
subjects per architecture and the exact producer invocation/source/tag. A separate
installation of the original signed ARM64 archive verified recovery commands,
refused replacement and read the retained prior-trial backup without new service
credentials or GitHub access. All eight public asset digests matched the original
files; previous release assets were unchanged. See the [release receipt](evidence/connected-recovery-release-20261102.json).
Full Connected disaster certification and both-mode release gates remain open.

## Installed Connected recovery with real GitHub reads — 2026-11-02

The [scoped acceptance receipt](evidence/connected-restore-live-20261102.json)
records an ARM64 development archive from
[CI 41425099379](https://github.com/ArtAndrew/TreeHarbor/actions/runs/41425099379).
Its archive, installed binaries and sidecars were hash-checked; its CI source tree
matches merged main `a3a03089ca4a98a0f4fa24dee5a707a1b6d5004f`. The archive still
embeds version 0.1.11-alpha.1, but contains later development source. It is not the
published 0.1.11 release artifact or a newly signed release.

The trial accepted an external API proposal, exported it, stopped its service,
created and verified a cold backup using actual PostgreSQL tools, staged a new
database, quarantined old work and configured an independent live store. The old
object store was made unavailable. Client proposal state was read from the staged
backup. Real read-only App discovery covered six branches and five all-state PRs;
all eight distinct observed Git revisions were acquired, preserved and verified
through the Rust mapping path. A fresh probe, sealed capture and atomic review
admitted a new binding. Restart and identical activation retry returned the same
receipt. The retained proposal exported to its original Git commit; a fresh API
proposal exported with the expected bytes and parent. Both exports passed ordinary
`git fsck --full --strict`. The staged backup still verified after new live writes.

The first backup attempt failed because the test container wrapper discarded
`PGUSER` through sudo. Incomplete output was retained, credentials revoked and the
service stopped. After fixing the wrapper, the trial continued from saved accepted
proposal/export receipts to a new backup destination. It did not recreate the
proposal or silently reuse incomplete output. All seven new one-hour service
credentials were revoked; copied old tokens stayed revoked and both trial services
stopped. No GitHub branch/PR/check/queue/policy mutation was sent.

This was a controlled operator-assisted source/reconnection trial. It had no
dispatched host mutations from the pre-backup instance. It does not certify
settlement of unknown post-backup writes, runtime/node replacement, full queue
policy, automatic external fencing, high availability or production readiness.
The policy inspection retained unverified queue configuration and redacted bypass
visibility as limitations; no merge permission was inferred from it.

## Discovery target for a backup without bindings — development

Not included in published 0.1.11-alpha.1. The owner can
[register one prospective recovery target](restore-first-target.md) only when no
GitHub binding survived the backup. The server validates current quarantine,
authority/epoch and assigned bridge, then atomically records a permanently revoked
configuration and explicit prospective provenance. It creates no configured event,
active interval, host operation or assertion that remote history is empty.
Concurrent registration has one winner; restart/replay cannot replace the target.
A mistaken selection requires a fresh staging restore, preserving immutable rows.

The existing inventory/acquisition/Git-proof/source-pin/review/reconnect workflow
then applies to this target. A new active binding requires another UUID and every
normal admission predicate. Tests exercise missing inventory/source, actual Rust
source mapping, competing registration and reconnection, plus real CLI/service
restart and lost activation acknowledgment for both retained and prospective inputs.
Host/quarantine fixtures do not establish live disaster acceptance or external
operator assertions. Both-mode release gates remain open.


## Operator-assisted restored GitHub reconnection — development

Not included in published 0.1.11-alpha.1. The new
[reconnect workflow](restore-reconnect.md) records a bounded owner plan with explicit
external-fencing/settlement assertions, an assigned bridge's fresh read-only probe,
and atomic owner activation. The server re-evaluates the full repository review
inside the binding-insertion transaction; current pins/contexts/inventories and
latest dispositions cannot be replaced with a cached passing hash. Old bindings
remain revoked, old work is not replayed, and checks/policy do not transfer.
External fencing is explicitly not independently verified. The quarantine guard
only recognizes admission for the exact current database/schema/epoch and full
journal fingerprint. Lost acknowledgments and later binding revocation do not
make an activation replay insert another binding. Cancellation and expiry block
new work, while historical receipts remain historical.

Local PostgreSQL trials exercise nonempty source coverage with actual Rust Git
projection, missing live recovery pins after passing review, wrong/old probes, pre-plan inventory, replacement bridge assignment,
cancellation, concurrent admission, reconnect, changed quarantine and revoked-ID
reuse. A real CLI/service process-loss trial covers plan/cancel, saved probe
reporting, activation commit before lost response, worker/server restart and
same-key retry without App files. Host observations and quarantine in these tests
are fixtures; live installed disaster acceptance is still open. A zero-retained-binding
restore first needs the discovery-target registration described above; another-App migration remains explicitly blocked. No new release,
App grant, external credential or live host-policy change accompanies this increment.


## Unreleased repository-wide restore review

The owner-only `github restore-review` command evaluates all retained bindings
under one local repository lock. Omitted inventories remain blockers. It combines
sealed capture freshness, latest current-context `do_not_replay` decisions, every
observed Git revision, known retained targets (including queue bases and combined
check candidates), and independent native recovery pins. See [the guide](restore-review.md).
Bounded samples do not limit evaluation: counts/hashes cover complete dependency
lists. A later decision, changed context or missing pin changes the result.

`local_review_complete` is a limited local predicate, never authorization. Old
bindings remain revoked and ordinary binding creation still fails after a passing
review. External fencing, unknown host-write settlement, final provider evidence
and atomic activation remain unfinished. The API is read-only, uses existing roles,
and adds no schema migration or external permission. Git mapping queries are now
batched with the same verified-receipt/live-pin predicate as per-page coverage.

Local validation passed 11 restore wire/format tests and 14 PostgreSQL restore
contracts, including a new two-binding contract with real Rust mapping proofs,
independent native retention, restart, omission, superseded decisions, lost pins
and unchanged publication fences. An additional real PostgreSQL combined-check
trial confirms its candidate and queue base remain source obligations even without
an inventory. The actual CLI/service process-loss inventory trial now also runs
the owner review without App configuration and verifies global deduplication and
no operation writes. Provider/quarantine/runtime inputs in these fixtures remain
explicitly synthetic; this is not full live disaster acceptance.
Strict metadata/service all-target Clippy, formatting and changed documentation
links passed. Required branch CI is pending; this is not in the 0.1.11 package.

## Unreleased durable inventory and source coverage

`github restore-capture-inventory` retains a completed heads/all-state-PR traversal
as an immutable manifest and hashed pages. All observed refs and PRs participate,
including ordinary names, closed PR heads and explicit foreign/unknown fork origins.
Sealing requires every page, exact counts and unique identities; partial uploads
cannot masquerade as a completed inventory. The existing API request limit is
preserved through pages of up to 16 items. See [the guide](restore-inventory-coverage.md).

The owner's `restore_inventory_coverage` API compares each page's exact Git revisions
with server-generated Rust projection receipts and independent live recovery pins.
A preservation decision alone is insufficient. Missing pins expose missing source
again. Queries require a current quarantine/context and do not grant admission;
zero missing revisions covers only the selected observation, not unavailable host
history, retained unknown dispatches or future host changes. No schema or host
permission change is introduced.

Local verification passed the versioned wire/golden test and real PostgreSQL
contract (missing/duplicate pages, wrong role/identity/time/context, restart,
actual projection proof, removed pin and deleted-fork head). The real CLI/service
trial loses an already committed page response, kills both processes, resumes the
remaining page and seals once without App files, then repeats after another restart.
It leaves bindings revoked and creates no publication attempts. Provider capture
and quarantine are explicit fixtures; fresh host collection reuses the tested
read-only adapter and is not new live installed-App acceptance. Twelve service
GitHub/journal unit tests passed, including full normalization across pages.
Strict metadata/service all-target Clippy, formatting and changed documentation
links passed. All six required checks passed on
[PR135](https://github.com/ArtAndrew/TreeHarbor/pull/135):
[CI](https://github.com/ArtAndrew/TreeHarbor/actions/runs/41413772892) and
[contribution rights](https://github.com/ArtAndrew/TreeHarbor/actions/runs/41413772992).
This functionality is not in 0.1.11.

## Unreleased exact source acquisition during recovery

`github restore-acquire-source` connects an owner's version-3 `acquire_source`
decision to exact Git download/import, the existing durable source-upload journal,
an independent preservation pin and server-side Git mapping verification. The
old binding stays revoked. Current acquisition requires the latest decision,
original quarantine/context and owner authorization; supersession or context
movement stops new work at checkpoints. See [the guide](restore-acquire-source.md).
This adds no schema migration or publication permission.

Local verification passed the owner/context PostgreSQL contract and nine restore
wire/format tests, including v1/v2 compatibility and v3 budget/identity limits.
The actual CLI/service trial starts with source absent from the database and a
real two-commit Git pack retained privately. It uploads the history, loses the
preservation response after commit, kills both processes, removes the local pack
and completes verification after restart without App files or a Git executable.
Further restarts return the same mapping, with one mapping record, retained graph,
no active binding and no publication attempt. Quarantine and external subject
selection are explicit fixtures; this is not live GitHub disaster recovery.
The download path reuses the existing GitHub read-token adapter; the new CLI's
fresh network path has not yet received live installed-App acceptance.
Independent phase-key vectors fix retry identities. Strict metadata/service
all-target Clippy, formatting and documentation file links passed. Required
branch CI passed on [PR134](https://github.com/ArtAndrew/TreeHarbor/pull/134):
[CI](https://github.com/ArtAndrew/TreeHarbor/actions/runs/41409013689) and
[contribution rights](https://github.com/ArtAndrew/TreeHarbor/actions/runs/41409013778).

This closes selected-source acquisition, not complete post-backup discovery,
host-state attestation, external-writer fencing or new-binding admission. Larger
source inputs and full mode/operational release gates remain incomplete. These
commands are not in the published 0.1.11 package.

## Unreleased retained delivery recovery evidence

`github restore-inspect-delivery` reads one retained provider delivery attempt
twice, persists its metadata and payload hash, and compares it with the independently
retained signed inbox. See [the guide](restore-delivery-evidence.md).
The bridge must be assigned to the quarantined binding; both binding and channel
must remain revoked. Provider 2xx status never supplies local receipt or processing
proof. Old attempts, reports and outbox records remain unchanged. This adds no
database migration, App permission, token mint or redelivery.

Seventeen delivery HTTP adapter tests passed, including exact-ID/GUID/callback
checks, missing responses, changed payload/status and GET-only capture. Nine real
PostgreSQL recovery tests passed, including the shared signed-inbox comparison
and new missing/received/conflicting/no-prior-details cases, stale contexts,
scope/time/role refusals and replay after restart and access revocation.
The actual HTTP/CLI recovery trial now captures a retained delivery, loses its
acknowledgment, restarts the server and replays twice without App configuration
or external executables. It retains one receipt and an unchanged old attempt.
The signed receiver is real; provider captures and quarantine are explicit fixture
data. This is not live GitHub disaster-recovery acceptance. The independent v1
wire fixture and strict GitHub/metadata/service all-target Clippy passed.
[PR133](https://github.com/ArtAndrew/TreeHarbor/pull/133) merged after all six
required exact-head checks passed. This is not in published 0.1.11 packages.

Post-backup operation/source discovery, expired provider history, complete event
processing reconciliation, external fencing and verified reconnection remain
required. Matching inbox content does not settle an uncertain old dispatch or
authorize a replacement publisher.

## Unreleased exact check recovery evidence

`github restore-inspect-check` reads one explicitly selected GitHub check twice
and compares its App, name, exact head, external marker and conclusion with the
retained managed-check publication target. Previously retained numeric/node IDs
must match. Changed or pending metadata is preserved as a mismatch; even matching
metadata grants no current validation/publication authority. The assigned read
bridge records immutable evidence without rewriting old attempts or preflights.
See [the guide](restore-check-evidence.md).

Fifteen check-publication transport tests passed, including changed conclusions,
pending/null fields, wrong revisions, missing requested fields and exact identity
refusals. The real PostgreSQL contract passed both unattempted and previously
observed publications, identity/time/scope checks, stale contexts, historical
replay and revoked access. The Connected HTTP/CLI projection/export trial passed
with a committed capture, missing local acknowledgment, server restart and two
CLI retries with no App configuration. It verifies one receipt and unchanged old
publication report. Host captures/quarantine are explicit fixtures, not live
GitHub disaster-recovery acceptance. The trial pins server workers to a 2 MiB
stack, so a developer's larger inherited setting cannot hide report-processing
overflows. Large futures are boxed at the HTTP, GitHub command and queue-report
boundaries; the local trial and timeout/transaction-rollback test passed.
Linux CI exposed the need for these additional boundaries. The corrected
[PR132](https://github.com/ArtAndrew/TreeHarbor/pull/132) merged after all six
required checks succeeded on its exact head, including PostgreSQL and installed
runtime workloads on both Linux architectures. The independent wire fixture, strict
GitHub/metadata/service all-target Clippy, formatting and changed file links passed.
This is not in published 0.1.11 packages.

## Unreleased queue/removal recovery evidence

`github restore-inspect-queue --kind queue|dequeue` resolves the retained operation
to its original PR target, takes two read-only membership snapshots and records
them through the assigned bridge. See [the guide](restore-queue-evidence.md).
The new context wrapper leaves restore context v2 unchanged. Reports use the
existing durable operation ledger; no database migration or new App capability
is required. Old enqueue/removal attempts are never rewritten or settled by
these observations, including when the PR is absent or reported merged.

All 49 queue transport tests passed, including changed/merged/closed/disabled
snapshots, mandatory nullable fields, malformed scope and token revocation.
A real PostgreSQL contract passed queue/dequeue resolution, assigned-role checks,
freshness/scope refusals, unchanged old history, stale-context rejection,
historical replay and revoked access. The Connected HTTP/CLI projection trial
passed with queue and removal receipts committed before a missing local
acknowledgment, service restart and two retries without App configuration or
duplicate receipts. Its quarantine and host captures are explicit fixtures;
this is not a live GitHub disaster-recovery acceptance result. The independent
wire fixture, strict GitHub/metadata/service all-target Clippy, formatting and
changed documentation links passed. All six required checks passed and
[PR131](https://github.com/ArtAndrew/TreeHarbor/pull/131) was merged. This component
is not included in published 0.1.11 packages.

## Unreleased exact PR recovery evidence

`github restore-inspect-pull` captures one explicitly selected PR twice through
an assigned read-only bridge and retains its full snapshots against the current
restore context. The server compares code and metadata, including the complete
operation marker, without changing the old publication attempt or creating a
write grant. A private single-capture journal recovers a lost service acknowledgment
without another host read. See the [operator guide](restore-pull-evidence.md).

Ten host-transport tests passed, including exact-number/node reads, closed/merged
PRs, changed metadata, missing fields and wrong scope, with token revocation on
failures. A real PostgreSQL test passed assigned-role checks, unchanged attempt/
source history, clock/context rejection, mismatch classification, restart/replay
and revoked access. The actual Connected HTTP/CLI projection trial passed its
existing source/export/publication checks plus replay of a retained restore
capture after server restart, with the App configuration absent, one durable
receipt and denial after access revocation. That capture/quarantine is an explicit
fixture; it is not a live GitHub disaster-recovery trial. The independent wire
fixture, three journal tests, strict GitHub/metadata/service all-target Clippy,
formatting and documentation file links passed. All six required checks passed
and [PR130](https://github.com/ArtAndrew/TreeHarbor/pull/130) was merged;
these commands are not in published 0.1.11 packages.

The trusted bridge supplies network observations; the metadata service does not
independently verify a GitHub signature or TLS transcript. Matching captures do
not prove atomic host state, uniqueness among candidate PRs, source bytes or
reconnection readiness. Full Connected and Standalone release gates remain open.

## Unreleased restore effect coverage

Restore context and assessment version 2 include queue removals and webhook
recovery requests, scan pages and individual provider attempts. Scoped joins and
full row hashes retain their identities without sending anything. Decisions can
address a removal, recovery request or the composite recovery/provider attempt.
Missing lists, unsupported old assessment versions and stale context digests are
rejected; historical receipts and source pins remain intact. See the
[context contract](restore-github-assessment.md#version-2-context-and-limits) and
[decision subjects](restore-decisions.md).

Seven targeted PostgreSQL tests passed, including retained effects with shared
delivery GUIDs and provider IDs in separate recovery requests, another binding's
excluded attempts, refusal of stale and version-1 context digests, a changed
removal attempt and overflow without partial results or writes. The webhook rows
are explicit database fixtures with real constraints, not a live redelivery test.
Ten metadata/service unit tests passed, including an independently computed v2
JSON digest and CLI refusal of changed/older contexts. The real PostgreSQL/HTTP
source verification test also passed with the new context and retained its
restart/retry behavior. Strict metadata/service all-target Clippy, formatting
and changed Markdown file links passed. All six exact-head checks passed in
[CI41337635617](https://github.com/ArtAndrew/TreeHarbor/actions/runs/41337635617)
and the contribution-rights workflow before
[PR129](https://github.com/ArtAndrew/TreeHarbor/pull/129) merged.

Queue/check/PR-marker observations, post-backup discovery completeness and safe
reconnection remain incomplete. These records do not authorize replay or establish
that an operation absent from the backup never happened. No new App permissions,
live credentials or database schema migration are introduced. The published
0.1.11 package is unchanged.

## Unreleased verified recovery source mapping

`client restore-verify-source` computes a mapping from a decision's permanent
native-commit pin to an exact expected Git revision. The server reads a scoped,
leased complete graph and runs the existing Rust projector, including raw Git
origin/tree/parent checks. Only its opaque proof can produce the durable mapping
receipt, after a final context/authorization check. A request cannot supply a
success flag, arbitrary source root or executable. See the
[operator guide and version-1 request](restore-source-verification.md).

A Git-oracle test passed for both hash algorithms, mismatched OIDs, false origin
metadata, missing parents and exhausted bounds. A real PostgreSQL/HTTP test passed
actual Git-history upload, server-side verification with no executables in PATH,
wrong-role/forged-field refusal, failed mapping without a success record,
restart/retry and historical retrieval. Its quarantine journal and external branch
identity are explicit fixtures; this is not a live GitHub or full database-restore
trial. A PostgreSQL proof test passed wrong root/revision, state changes between
computation and commit, immutable retry and revoked access. The version-1 wire
fixture rejects client-supplied proof/root/command fields.

The mapping proves retained content correspondence, not current host state,
signature authenticity, discovery completeness or reconnection approval. No schema
migration or new third-party package is introduced; metadata uses the existing
Git-bridge crate's sealed proof type. Standalone's native path still invokes no
Git process. Strict Git-bridge/metadata/service all-target Clippy, formatting and
changed documentation links passed. All six required checks passed in
[CI 41336116484](https://github.com/ArtAndrew/TreeHarbor/actions/runs/41336116484)
and the contribution-rights workflow before
[PR128](https://github.com/ArtAndrew/TreeHarbor/pull/128) merged. These changes are
not in the published 0.1.11 package.

## Unreleased recovery decisions and source retention

The `restore_decision_record` API saves an owner-authored decision against the
exact current manifest/database/binding/effect context. Per-subject predecessor
checks serialize competing reviewers. Historical retry/read receipts survive
reconnect without claiming current validity. `preserve_source` atomically copies
a scoped live native-commit pin, preserving accepted source independently of its
original owner. No old attempts or observations are rewritten, no dispatch job
is emitted and no GitHub binding is reactivated. See the
[operator guide and version-1 request contract](restore-decisions.md).

Five targeted PostgreSQL tests passed (two context tests and three decision tests):
stale-context rejection, role/scope checks, lost-response replay, concurrent
predecessor conflict, wrong/foreign/non-commit source rollback, and retention after
explicit fixture removal of the original source pin/holds. That removal isolates
GC protection; it is not a complete node-cleanup trial. Two independent digest/wire
vector tests passed. The actual dump/restore/configure HTTP drill passed decision
record/retry, bridge refusal and historical read after server restart; it uses
synthetic external identities and makes no live GitHub recovery claim.

External evidence digests and external subjects remain operator assertions. Source
pinning does not verify Git/native mapping or completeness of post-backup discovery.
Complete effect reconciliation and atomic new-binding admission remain open. No
schema migration or new permissions are introduced. Strict metadata/service
all-target Clippy, formatting and changed documentation link checks passed.
[PR127 CI](https://github.com/ArtAndrew/TreeHarbor/actions/runs/41332605723)
passed all required checks; the reviewed tree merged as
`1a227dab7bbaa923e61620134e272297100cd2f0`.

## Unreleased restore state assessment

`github restore-assess` binds a fresh host inventory to authenticated retained
operations for one revoked binding and exact restore manifest/database. The server
requires the assigned bridge's `host.read`, checks current authority/epoch, and
returns bounded identities and row digests under a repository lock. The CLI rereads
the context after host observation and refuses changed input. Comparison classifies
current branch mappings and known/unknown PR identities; queue/check effects remain
explicitly unresolved. No attempts, observations, pins, bindings or journals change.
See [the operator guide and version-1 contract](restore-github-assessment.md).

Four classifier tests, an independent JSON digest vector and two real PostgreSQL
context tests passed, including stable fingerprints across different PostgreSQL
timezone/byte-display settings. Strict metadata/service all-target Clippy passed. The existing
actual dump/restore/configure transport drill also passed fresh assigned-bridge
context reads, owner/wrong-manifest refusal and unchanged restored metadata. The
journal in the isolated metadata tests is a declared fixture; the transport test
uses a real restored database. These are not a live GitHub App recovery trial.
The resolution/admission procedure remains unfinished, and both completion and
publication-authorization flags stay false. [PR126 CI](https://github.com/ArtAndrew/TreeHarbor/actions/runs/41329376148)
passed all required checks; the reviewed tree merged as
`8e372fbbfbe3cf94be370a76bba07276cfa7cac4`.

## Unreleased GitHub restore inventory

`github restore-inventory --config` collects current heads and all PR states
without requiring operation IDs from the restored database. It pins repository
identity on each page, uses only a repository-scoped read token, attempts revocation
after observation errors, and rejects partial/error responses, repeated identities,
inconsistent counts/cursors and exceeded bounds. It never clears quarantine or
replays a publication. See the [operator guide](restore-github-inventory.md).

Six targeted HTTP transport tests passed, covering multiple pages, a merged PR
without a surviving branch, deleted/foreign forks, malformed and missing fields,
GraphQL errors alongside data, scope replacement, cursor/count inconsistencies,
the page budget, lost responses and failed revocation. The exact query shapes
were also accepted by GitHub for the public TreeHarbor repository using existing
GitHub CLI authentication. This is API-schema evidence, not a live App credential
trial or full restore acceptance. [PR125 CI](https://github.com/ArtAndrew/TreeHarbor/actions/runs/41323475570)
passed all required checks; the reviewed tree merged as
`d5d8f0752a4b269b833728cfb62e86492b9de568`.

The report covers an observation interval, not an atomic host snapshot. It omits
tags, source contents, PR bodies/markers and queue/check effects. Durable comparison
with the restored operations, explicit discrepancy resolution and safe reconnection
remain unfinished; `reconciliation_complete` stays false.

## Unreleased restored GitHub binding fence

New GitHub binding creation checks the repository's durable quarantine journal
inside the same repository transaction. It returns HTTP 409 /
`host_recovery_required`; `repository-info` exposes
`github_reconciliation_required`. Quarantine/configuration also lock repository
rows without waiting, so a binding transaction started before quarantine cannot
resume after revocation with an earlier eligibility observation. No schema
migration, authority/epoch rewrite or new license restriction is introduced.

The targeted real PostgreSQL dump/restore test passed refusal of a held repository
row, refusal of reconnection with fresh credentials through the restored HTTP
service, persistence across restart/lost local receipt, exact metadata retention
on refusal, historical revoked-binding inspection and successful binding of an
unrestored control repository. Existing retained-source/export checks also passed.
[PR124 CI](https://github.com/ArtAndrew/TreeHarbor/actions/runs/41322172745) passed
all required checks, and the reviewed tree merged as
`fd3c5ee26e746252c3069b7ed7b62c2308e2792c`. This is not live GitHub reconciliation; the
verified resolution/reconnection procedure remains unfinished. The
[operator guide](restore-configure.md#connected-recovery-from-0112-alpha1) distinguishes
this development behavior from released 0.1.11.

## Released 0.1.11-alpha.1 local recovery continuation

`backup restore-configure` requires prior quarantine and explicit acknowledgment
of external fencing. It verifies current metadata predicates, creates a separate
verified live object copy and prepares private configuration for the exact restored
database. It does not issue credentials or start a process. The backup stays
unchanged when the recovered service writes to its new store. See the
[operator workflow](restore-configure.md); Connected reconciliation and recovery
cleanup remain unfinished.

The targeted PostgreSQL transport test passed actual startup from generated
configuration, a newly issued reader, retained proposal/export with original
objects unavailable, current-state refusal despite a valid old receipt, required
acknowledgment and output-reuse refusal. A connection-string test covers quoting
of user/password/Unix paths. These local tests preceded the version-only bump;
installed x86-64/ARM64 acceptance subsequently passed in
[PR122 CI](https://github.com/ArtAndrew/TreeHarbor/actions/runs/41317800085),
attempt 1, for reviewed head `72e19c8542e80c2fc36d94ea61699f02bf05ee11`.
Both packages used the generated configuration and its new socket, recovered
source with the original store unavailable, rejected old nodes, ran a fresh gVisor
check, published/exported the exact native candidate, and verified that new writes
left the copied backup unchanged. The reviewed tree merged as
`6de30952b6d25e85a7ff5088d7fe2c0706c883f0`.

[Main CI](https://github.com/ArtAndrew/TreeHarbor/actions/runs/41318749932) and
[signed producer](https://github.com/ArtAndrew/TreeHarbor/actions/runs/41319732315),
both attempt 1, passed for that source. The original installed packages passed
the same recovery scenario on x86-64 and ARM64. Independent official online and
bundled attestation verification matched all eight signed subjects per architecture
and the exact producer invocation. The eight public assets in
[0.1.11-alpha.1](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.11-alpha.1)
were read back with matching names, sizes and SHA-256 digests. Previous release
assets were unchanged. Native component inventory remains partial; this is not
live Connected disaster-recovery certification or full mode readiness.

## Restore quarantine — included in 0.1.11-alpha.1

`backup restore-quarantine` verifies the copied staged backup and restored target,
requires revoked tokens and stopped writers, and withdraws old execution intent
in one journaled transaction. It drains file workspaces, requests stops without
inventing runtime outcomes, cancels pending native candidates/queue entries,
disables previous nodes and revokes old GitHub bindings/event channels. It keeps
source/history/pins/checks, uncertain publication journals, outbox and authority
epochs. It emits no runnable configuration or credentials and starts no service.
See [restore quarantine](restore-quarantine.md) for prerequisites and retry limits.

Local PostgreSQL recovery testing exercises retained source/export, an unassigned
workspace, disabled node and revoked GitHub binding/channel metadata, refusal of
changed backup identity, live tokens or conflicting writers, late transaction
rollback, and replay after losing the local completion receipt. GitHub records in
this test are declared metadata fixtures, not live provider recovery.
[PR121 CI](https://github.com/ArtAndrew/TreeHarbor/actions/runs/41315816902) passed
the installed x86-64/ARM64 quarantine, replacement-node gVisor check, exact native
publication/export and cleanup path, alongside all required branch checks.
That candidate still supplied its own configuration; the subsequent configuration
command is a separately tested increment. This is not full
activation, Connected disaster recovery or production readiness.

## Generic outbox freeze enforcement — included in 0.1.11-alpha.1

The internal PostgreSQL `Metadata::claim`, `renew` and `acknowledge` primitives
now lock the repository before changing a job lease and require an active
repository. Claims skip locked/frozen/retired repositories; renewals and
acknowledgments reject an inactive repository without rewriting the job.
Pending and expired work remains available after an explicit thaw, with ordinary
lease-generation fencing. Repository locks serialize these operations with freeze.

The targeted PostgreSQL transaction suite passed nine tests, including retained
job/lease records, locked-repository skipping, inactive-state refusal, stale-worker
reclaim and observed database lock waits for concurrent freeze versus renewal or
completion. All required branch checks passed in
[PR120 CI](https://github.com/ArtAndrew/TreeHarbor/actions/runs/41314138093)
before the protected merge.

This is not a public node authorization change, a universal epoch fence or an
external side-effect authorization. Domain-specific authority/epoch checks remain
necessary; a database freeze does not stop an existing runtime or publisher.
Restored deployment activation and Connected reconciliation remain unfinished.

## Released restore staging — 0.1.10-alpha.1

`backup restore-stage` verifies and copies a trusted cold backup, creates an unused
UUID database on an explicitly isolated local PostgreSQL server, restores it through
actual `pg_restore`, checks schema/storage/live-object identities, and revokes all
previously unrevoked tokens with append-only audit records. It retains incomplete
output and records the selected target before database creation; only a successful
final receipt reports `staged`. It does not generate runnable configuration, issue
new credentials, stop the old deployment or authorize activation/publication.
See [operator prerequisites and limits](restore-stage.md).

The targeted real PostgreSQL transport test passed preservation of accepted source,
exact table/sequence comparison with explicit revoke/audit differences, old-token
denial, inspection using a newly issued reader, missing-original-store export,
wrong-digest refusal, destination reuse refusal and identifiable incomplete output
after an executable failure. The existing installed native drill now invokes the
same command and explicitly rotates selected inspection credentials. Both installed
Linux architectures passed staging, original-store-loss export, corrupt/missing-object
refusal, old-node denial and a fresh gVisor check with exact native publication/export
and cleanup. No migration or dependency change is required from 0.1.9.
This does not certify live Connected recovery or complete either authority mode.

Released source: `df7bb976c06c55d522278192724a563138fa0a96`.
[Main CI](https://github.com/ArtAndrew/TreeHarbor/actions/runs/41095830287) and
[signed producer](https://github.com/ArtAndrew/TreeHarbor/actions/runs/41097779078),
both attempt 1, passed. Independent official online/bundle signature verification
matched all eight signed subjects per architecture and the exact producer invocation.
[0.1.10-alpha.1](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.10-alpha.1)
contains the eight original public assets with server digests checked before and
after publication; earlier releases were not replaced. Package provenance does not
prove complete native dependency coverage, reproducible builds or full readiness.

## Released local service initialization — 0.1.9-alpha.1

`init --directory --database-url-file` creates a new private source-enabled
configuration, object directory and operator-state directory. It validates the
existing local PostgreSQL/configuration rules without connecting; the connection
string stays in protected files. An exclusive directory create refuses all existing
destinations. Directories and configuration are synchronized; configuration is
published last without overwrite. Partial output is retained for inspection.
No migrations, source/backend binding, credentials, repositories, authority changes
or processes are created. See [local initialization](init.md).

Targeted unit checks passed private file/directory behavior, concurrent ownership,
unchanged prior state, invalid input before mutation and redacted output. The
existing real CLI/PostgreSQL diagnostic test now starts from generated configuration
and passed missing/unmigrated/current schema checks plus actual server startup
after explicit migration. The installed managed workflow now also uses `init`
before its complete source/task/native/recovery path. Both Linux architectures
passed in [PR116 CI](https://github.com/ArtAndrew/TreeHarbor/actions/runs/41059444607).
This is not database/runtime provisioning, unassisted onboarding evidence or full
mode readiness. No schema or dependency change is required from 0.1.8.

Released source: `2c402a934a6bb828e6a63484004c35685a235304`.
[Main CI](https://github.com/ArtAndrew/TreeHarbor/actions/runs/41081551897) and
[signed producer](https://github.com/ArtAndrew/TreeHarbor/actions/runs/41083420653),
both attempt 1, passed. Both signed packages exercised init, destination-reuse
refusal, explicit database migration, API/MCP and managed/native task workflows,
backup/replacement-node recovery and Git export. Independent official online and
bundled signature verification matched all eight subjects per architecture and the
exact producer invocation. Public readback of
[0.1.9-alpha.1](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.9-alpha.1)
matched all eight original assets by name, size and SHA-256; 0.1.8 remained unchanged.

## Released experimental operator cold backup — 0.1.8-alpha.1

`backup create` saves an actual PostgreSQL custom dump, the complete local object
backend, service configuration and enumerated private state. It uses an exported
snapshot, non-waiting SHARE locks on schema tables and the cooperating service's
socket lock. All runtimes, publishers, GC and administrator writers must already
be stopped; these locks do not discover or fence other infrastructure. Private
descriptor-relative copies reject symlinks, hard-linked regular files and special
files. Byte/entry/depth/time limits, live locator digest/length checks and a final
synced v1 inventory bound this backup path. `backup verify` checks exact inventory
against the separately retained manifest digest, without executing SQL or starting
the service. See [operator instructions](backup-restore.md).

Local actual CLI/PostgreSQL/pg_dump/pg_restore acceptance passed: all retained
table contents and sequence values match in a new database, an accepted external
agent ChangeSet is readable, and native source history exports with the original
object path absent. Active service and table writes are refused; repeated output,
missing/corrupt live objects, incomplete over-budget output, changed/missing/extra
backup files and incorrect manifest identity fail. Private traversal tests and
strict service Clippy passed. [PR113 CI](https://github.com/ArtAndrew/TreeHarbor/actions/runs/41046161956)
passed all required checks, including the real Linux backup/restore test using
tools from its PostgreSQL18.6 container, not a simulated dump. The change merged
at `5214ee1499b12994a10aa45e87d93ebb18f731f2`.

The 0.1.8-alpha.1 release extends the existing installed native recovery drill
to call `backup create`/`verify`, preserve explicitly listed private journals and
credentials, verify exact payload limits and reject output reuse before restoring
the database and objects. This keeps the existing actual gVisor check/review/land,
Git export, corruption refusal, old-node revocation and fresh-node recovery tests.
Both installed architectures passed in
[PR114 CI](https://github.com/ArtAndrew/TreeHarbor/actions/runs/41049157732),
[main CI](https://github.com/ArtAndrew/TreeHarbor/actions/runs/41050661368) and
[signed producer](https://github.com/ArtAndrew/TreeHarbor/actions/runs/41052176043),
all attempt 1. The tagged source is `cc9a9043911ff6377244c474f53cf54652cdfb99`.
Independent official online and bundled signature verification matched all eight
signed subjects per architecture and the exact producer invocation. The
[published release](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.8-alpha.1)
contains unchanged producer artifacts; public readback matched all eight assets
by name, size and SHA-256, and the prior release remained unchanged.

This does not complete the full crash/power-loss campaign, recovery of all authority
modes, or authorization to restart copied node journals/Connected publishers. Safe
operator restore activation, old-infrastructure fencing, GitHub reconciliation
and full release gates remain open. No metadata migration or agent permissions
are added.

## Released journaled external task creation — 0.1.7-alpha.1

`client api-run-new --state` generates and saves both task/workspace IDs and the
request key before calling the existing `api_run_create`. Its private versioned
intent binds repository scope, authority/epoch, exact base/profile and labels.
It reuses no-clobber file publication and file/parent synchronization. Changed or
malformed state is rejected before network IO; uncertain outcomes retain the file.
Replay returns the original receipt, including after logical close; current status
remains a separate read. There is no new backend command, permission or runtime.

Local verification passed real CLI/server/PostgreSQL loss/restart/concurrent retry
in both authority modes, closed-context replay and invalid intent preservation.
The existing installed external-task scenario now uses the helper for one agent
and retains explicit creation for the other, followed by the MCP scenario.
That complete Python API scenario also passed locally against the real service,
PostgreSQL and source import. Targeted service unit/transport tests and strict
service all-target Clippy passed. Both installed Linux architecture jobs passed
in [PR111 CI](https://github.com/ArtAndrew/TreeHarbor/actions/runs/41020358577).
The helper is included in [0.1.7-alpha.1](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.7-alpha.1), not in 0.1.6.

Released source: `88cd5c5a06f02d5ffcd3dbc798d7300e083c4056`.
[Main CI](https://github.com/ArtAndrew/TreeHarbor/actions/runs/41021649696) and
[signed producer](https://github.com/ArtAndrew/TreeHarbor/actions/runs/41023210955),
both attempt 1, passed. Both signed packages exercised saved external task
creation/replay after close, explicit API and MCP tasks, existing managed/native
runtime workflows, cleanup/export and scoped cold restore. Independent official
online/bundled verification matched the eight signed subjects per architecture
and producer invocation; public asset hashes match the original artifacts.
Coverage remains scoped, not a real LLM-host trial or full mode/production readiness.
See [external tasks](external-api-runs.md#save-creation-identities-automatically).

## Released MCP external task contexts — 0.1.6-alpha.1

The MCP adapter exposes three additional named tools: `api_run_create`,
`api_run_status` and `api_run_close`. They forward the existing authenticated API
operations with no new permissions or schema changes. A controller can register
its own task, read exact source, submit immutable proposals and logically close
the context without a TreeHarbor runtime node. Execution and isolation remain
the controller's responsibility; `execution_observed` stays false.

Local verification passed the independent stdio wire test and the real
two-client MCP/service/PostgreSQL scenario on both supported protocol lifecycles.
The scenario now creates external contexts through MCP, replacing its earlier
SQL-inserted runtime facts. It checks overlapping proposals, replay, restart,
foreign-owner/stale-generation refusal, logical close, retained acceptance and
access revocation. This is API workflow evidence, not a real LLM or runtime trial.
[PR107 CI](https://github.com/ArtAndrew/TreeHarbor/actions/runs/40935220636) and
[main CI](https://github.com/ArtAndrew/TreeHarbor/actions/runs/40937948721) passed.
This addition is included in [0.1.6-alpha.1](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.6-alpha.1),
not in 0.1.5. See [the MCP workflow](mcp.md#start-a-task-using-your-own-execution-environment).

The existing installed managed-runtime workload now also exercises a complete
external API task through the packaged MCP stdio adapter, using the 2025-11-25
initialization lifecycle. It requires exact source reads, immutable proposal
acceptance, logical close/replay, retained review and no runtime work scheduled
by these API operations. The complete added Python scenario passed locally with
the real Rust service, PostgreSQL, source import and scoped credentials, alongside
both existing external CLI task scenarios. The initial Linux CI found incorrect
response unwrapping in the new test: source bytes accompany the metadata result,
rather than being inside it. The corrected test reads that envelope explicitly.
Local verification is not Linux installation evidence. The corrected
[PR109 CI](https://github.com/ArtAndrew/TreeHarbor/actions/runs/41013312530) passed,
including both installed Linux workflows.

Released source: `fef8b1166141f1e9d485cfdfe85ead25c6a26e8b`.
[Main CI](https://github.com/ArtAndrew/TreeHarbor/actions/runs/41014304208) and
[signed producer](https://github.com/ArtAndrew/TreeHarbor/actions/runs/41015146257),
both attempt 1, passed. Both signed packages exercised the installed MCP task,
the two CLI external tasks and existing managed/native runtime workflows,
cleanup/export and scoped cold restore. Independent official online/bundled
signature verification matched the exact eight subjects per architecture and
producer invocation; public release asset hashes match the original artifacts.
The metadata reports retain their explicit coverage limits. This is not an
actual LLM-host trial, complete mode certification or production readiness.

## Released preparation update — 0.1.5-alpha.1

[`native-advance`](native-advance.md) discovers one pending native entry and saves
its identity before requesting candidate preparation. Repeating the command uses
the same private journal and reads current candidate status; it does not run
checks, grant review or publish code. The real CLI/service/PostgreSQL transport
test drops the response after candidate creation commits, restarts the service,
and resumes one candidate from the unchanged journal. Its execution evidence is
explicitly a trusted fixture, separate from actual runtime acceptance.

The installed Linux acceptance scenario now uses this helper before actual
gVisor checks, review, publication and Git export. It also repeats the command
after publication to require current `landed` status rather than the saved start
receipt. Both installed Linux architecture jobs passed this scenario in
[PR105 CI](https://github.com/ArtAndrew/TreeHarbor/actions/runs/40930827791) at
`6855b3672107505a96054a9ea49062be840159f0`. This verifies the stated helper and
workflow, not an automatic queue controller.

[Release 0.1.5-alpha.1](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.5-alpha.1)
uses source `2d0f99b1a57ef759ab4b31f1a94620ec3da10b1a`.
[Main CI](https://github.com/ArtAndrew/TreeHarbor/actions/runs/40934470497) and
[signed producer](https://github.com/ArtAndrew/TreeHarbor/actions/runs/40937724165),
both attempt 1, passed. Both installed architecture jobs exercised the helper,
actual checks, publication, replay after landing and retained-history export.
Official online and bundled signature verification matched all eight signed
subjects per architecture and the exact source/tag/producer invocation. Public
readback matched all eight release assets by name, size and SHA-256; the prior
release was unchanged. This update also includes bounded parallel file
synchronization and an opt-in source-import benchmark. No schema migration from
0.1.4, fresh live GitHub trial, complete mode readiness or performance superiority
is claimed. The MCP external task tools above were merged after this tag and
remain unreleased.

## Released external API contexts — 0.1.4-alpha.1

The Rust service/CLI now exposes `api-run-create/status/close`. Atomic creation
pins an exact base/profile and records caller-declared task lineage; it schedules
no preparation or execution. API delivery uses `source_ready`, not physical
readiness. External runs use `recorded/closed`, not observed execution outcomes.
Proposal acceptance adds explicit external provenance and still computes trees
from exact expected-before operations. Closing releases only the workspace pin,
fences new reads/writes and preserves accepted versions and saved receipts.
See [protocol v1 and upgrade requirements](external-api-runs.md).

Local verification passed three real PostgreSQL/object-store contracts covering
two overlapping proposals, owner/generation fencing, schema constraints, atomic
creation rollback, accept/close concurrency, pin retention after holds expire and
populated schema-31 upgrade with old receipt replay. Two actual CLI/HTTP scenarios
in Connected/Standalone passed with Git/runtime executables absent, including
server loss before object publication and after accepted commit. A separate
actual Connected projection test passed export to ordinary Git after API context
close, including interrupted projection preparation and exact parent preservation.
Two v1 vector/claim-rejection unit tests passed; 28 existing upgrade regressions
passed. The final versioned candidate passed both v1 tests, all three metadata contracts,
the three external CLI/HTTP paths and an existing MCP transport regression.
Strict all-targets metadata/service Clippy passed. The final
[PR100 CI](https://github.com/ArtAndrew/TreeHarbor/actions/runs/40865102668) and all
six required checks passed before protected merge.

[Release 0.1.4-alpha.1](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.4-alpha.1)
identifies source `6f095bc123abba186f8cfe06b73fe3cf35893663`.
[Main CI](https://github.com/ArtAndrew/TreeHarbor/actions/runs/40866514507) and
[signed producer](https://github.com/ArtAndrew/TreeHarbor/actions/runs/40867813404),
both attempt 1, passed all jobs. Both installed Linux architectures exercised two
scoped API contexts, overlapping proposals, close/replay and retained diffs,
alongside the existing managed/native acceptance. Independent official online and
bundled signature verification matched all eight subjects per architecture, the
exact source/tag/workflow and producer invocation, and unchanged metadata/data
hashes. Public readback verified the release body and all eight asset names,
sizes and SHA-256 digests; the previous 0.1.3 release/tag remained unchanged.
No new live App permissions, service credentials or fresh GitHub/LLM trial were
used. This release does not certify either full mode or performance.


## Released local service doctor — 0.1.3-alpha.1

`doctor --config` inspects private configuration, source/socket directory rules,
the socket path, PostgreSQL namespace resolution and durability settings, and the
installed schema version/digest. Its JSON output uses fixed redacted diagnostics;
failure returns a nonzero exit status. It does not create a namespace, migrate,
adopt a storage backend, alter permissions, or bind/remove a socket. Passing
means only that the listed prerequisites passed: runtime, host permissions,
storage identity/integrity, actual writes/capacity and restore remain unchecked.
See [scope and repairs](doctor.md). Earlier preview packages do not include this
command.

Targeted local verification passed the actual CLI failure/redaction/no-clobber
test, five existing local configuration/permission tests, and one real PostgreSQL
CLI test covering absent namespace, existing unmigrated namespace and current
schema, with no implicit table/storage/socket creation. Strict all-targets service
Clippy passed. [PR97 CI](https://github.com/ArtAndrew/TreeHarbor/actions/runs/40843493976)
passed all five jobs, with the separate required contribution-rights check also
successful. Both installed Linux x86-64/ARM64 managed-runtime scenarios checked
doctor before/after explicit migration and absence of implicit storage/socket
writes. The implementation merged through the protected branch in
[PR97](https://github.com/ArtAndrew/TreeHarbor/pull/97). The release version merged
after all six required checks in [PR98](https://github.com/ArtAndrew/TreeHarbor/pull/98).

[Release 0.1.3-alpha.1](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.3-alpha.1)
identifies source `159a5b3c9f9a0a1fd44f810385b737e8a39242c8`.
[Main CI](https://github.com/ArtAndrew/TreeHarbor/actions/runs/40846950270) and
[signed producer](https://github.com/ArtAndrew/TreeHarbor/actions/runs/40850358952),
both attempt 1, passed all jobs. Independent official online and bundled
verification matched all eight signed subjects per architecture and the exact
producer invocation; metadata/data audits matched unchanged downloaded bytes.
Public readback verified all eight asset names, sizes and SHA-256 digests and the
exact release notes. Prior 0.1.2 assets/tag remained unchanged. No new App rights,
live service credentials or fresh live GitHub/LLM trial were used. The full
Connected/Standalone, recovery and benchmark goals remain incomplete.

## Released workspace request CLI — 0.1.2-alpha.1

`client workspace-new` generates and durably retains a workspace UUID and request
key before submitting the existing creation command. Same-file retries and
concurrent first writers share that intent. Changed scope/base/profile/authority/
epoch and malformed state fail without replacement; credentials are not stored.
It returns the historical `requested` receipt, not current file/runtime readiness.
See [usage and recovery](workspace-new.md). Existing server authorization,
idempotency and explicit node/runtime preparation remain unchanged.

Local macOS verification passed two focused journal tests, one real PostgreSQL
CLI regression exercised in both Connected and Standalone, and strict service
all-targets Clippy. The regression kills the CLI after a committed response is
withheld, restarts the server, replays the original intent, and concurrently
creates a second task with two callers while checking exactly two workspaces and
two preparation events overall. No Git executable or GitHub access is used.
These checks preceded the workspace-only version bump; locked metadata is checked
separately. The existing Linux managed-runtime acceptance now uses the shortcut
for its first installed workspace and replays its receipt after preparation.
[Patch release](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.2-alpha.1)
identifies source `44474218dcba4ce476707fa3a0419812e94615a5`.
[Main CI](https://github.com/ArtAndrew/TreeHarbor/actions/runs/40738139609) and
[signed producer](https://github.com/ArtAndrew/TreeHarbor/actions/runs/40739938601),
both attempt 1, passed. Both signed Linux packages passed installed managed/native
runtime CI; the managed scenario uses `workspace-new` and replays its saved request
before and after file preparation. Independent official signature verification
matched all eight subject names/digests per architecture and the exact producer
invocation. No fresh live GitHub trial, App permissions, service credentials or
host policy changes occurred. Standalone authority fixtures test this command;
they do not certify the complete Standalone release.

## Released setup patch — 0.1.1-alpha.1

[Patch release](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.1-alpha.1) identifies source
`5c8a7d176e79ff20cc67ae1e0b25e0fd4c0852ed`. [Main CI](https://github.com/ArtAndrew/TreeHarbor/actions/runs/40712058332)
and [signed producer](https://github.com/ArtAndrew/TreeHarbor/actions/runs/40713915691),
both attempt 1, passed. Independent official verification matched the source/tag,
eight subjects per architecture and exact producer invocation. Both signed packages
passed installed managed/native runtime CI before attestation.

The additional installed ARM64 trial checked actual migrate/serve failures for a
missing namespace, no implicit schema/socket, explicit creation and migration,
healthy startup, graceful shutdown and cleanup of its own test namespace. It issued
no service credentials and made no App/PR changes. The [operator setup report](evidence/connected-preview-setup-20261028.json)
is not a signed execution attestation. Historical two-agent GitHub evidence below
identifies its original alpha.1 source separately. Manual provisioning, real LLM
integration, full Connected/Standalone readiness, recovery and performance remain
separate work. Old alpha.1 assets and tag were not changed.

## Setup diagnostic implementation — 0.1.1-alpha.1

A configured PostgreSQL search path must now resolve to that exact schema before
migration or startup. Missing/unusable namespaces return a bounded operator hint;
no connection string or schema identifier is printed. The startup pool preserves
this specific diagnostic while other connection failures remain redacted. Schema
creation stays explicit, and existence does not bypass migration/durability checks.
The namespace check shares the existing backend-PID query rather than adding a
new startup round trip.

One real PostgreSQL regression passed locally: actual migrate/serve CLI failures,
no implicit schema creation or listening socket, then explicit schema creation,
refusal before migration and successful migration/validation. Five local service
boundary tests, formatting and strict affected-package Clippy passed. The first
run exposed the pool swallowing the new error; its corrected regression passed.
Only workspace version metadata changed afterward; locked/offline metadata agrees
across fourteen packages with unchanged external dependencies. These were the
pre-CI implementation checks; the released source/build/setup evidence is above.
Published alpha.1 artifacts are unchanged.

## Connected PR Preview alpha.1 — 2026-10-28

[Alpha.1](https://github.com/ArtAndrew/TreeHarbor/releases/tag/v0.1.0-alpha.1) ships unchanged signed archives from source
`ff82efcedfeedcf3fea063a45c0d71fd4a8ceebc`. [Main CI](https://github.com/ArtAndrew/TreeHarbor/actions/runs/40678308430)
and [signed package CI](https://github.com/ArtAndrew/TreeHarbor/actions/runs/40679998124)
passed. Both architectures passed installed runtime/package tests and independent
signature/digest verification. The additional installed Linux ARM64 trial observed
two concurrent gVisor tasks, accepted immutable changes and published draft
[PR4](https://github.com/TreeHarbor/TreeHarbor-acceptance/pull/4) and
[PR5](https://github.com/TreeHarbor/TreeHarbor-acceptance/pull/5). Re-entry kept the
original publication attempts; after safe workspace deletion, both changes exported
to Git and passed strict fsck and expected-byte comparisons. All six temporary
local principals were disabled, authentication refused, and the test service stopped.

The [operator-recorded report](evidence/connected-pr-preview-20261028.json) is not a
signed live-execution attestation. It identifies scripted fixtures, manual setup,
ARM64-only live GitHub scope and the exact checked source. GitHub remains responsible
for CI/review/merge. No combined-candidate or merge approval was asserted. Standalone,
full Connected recovery, unassisted onboarding, LLM integration, production readiness,
customer adoption and performance superiority remain unproven/incomplete. The full
release ledger below covers broader work and is not the alpha.1 acceptance checklist.

## Binary-derived Rust dependency reports

Pinned cargo-auditable/Syft tooling now builds and inspects the actual static
binaries on both Linux architectures. [Package CI](https://github.com/ArtAndrew/TreeHarbor/actions/runs/40357750059)
retains checksummed reports beside archives. The audited archives each contained
589 manifest files and 279 Rust library components; binary, observation and report
hashes matched, and both reports passed the official CycloneDX 1.7 JSON schema.
Normalization boundaries also refuse ordinary binaries without an embedded graph,
even when source metadata is available. Declared licenses and source archive
checksums are joined without claiming they identify compiled native inputs.
This is Cargo coverage, not a complete native SBOM or signed provenance.
See [report scope](binary-dependency-reports.md).

## Canonical linked-input observations

The canonical package build now uses fresh target/capture directories and a
target-specific GNU linker wrapper. The collector selects unique records by
actual executable hashes and observed source/session/target, then emits only
root-relative input inventories and tool hashes. Rust dependency observations and
packaging bind the native sidecar, and runtime-test receipt v2 retains it with the
tested archive. See [dependency-report coverage](binary-dependency-reports.md).

Local helper/regression suites exercised 41 cases (two Linux-only cases skipped
on macOS). A tiny native Linux Cargo thin-LTO/debuginfo build passed through the
wrapper and its recorded hash matched the final executable. That exposed Cargo's
library-path environment; only reviewed sysroot/target paths are accepted and
cleared for GNU child tools. The [PR85 checks](https://github.com/ArtAndrew/TreeHarbor/pull/85)
subsequently passed actual canonical builds and installed runtime workloads on
Linux x86-64 and ARM64. Both retained version-2 runtime bundles passed independent
archive, manifest, binary, Rust-report and native-report consistency checks. Their
source is the tested PR merge revision, distinct from its feature head. Native
component/member completeness and signed source/build provenance remain unproven.

## Current GitHub configuration observations

An operator can request a separate repository-scoped token for ruleset detail
reads with `policy-inspect --include-ruleset-bypass` or
`queue --host-policy-group SEQUENCE --host-policy-ruleset-bypass`. GitHub may
hide bypass actors from the primary observation token. The auxiliary token
requests Administration write and Metadata read, verifies the exact
repository, and reports revocation together with the primary token. The
existing complete-evidence requirement still applies to every ruleset.
See [host-policy scope](github-host-policy.md).

The analyzer recognizes the optional extra-approval rule and caller-bypass
indicator conservatively. Zero-approval interpretation requires the whole
effective/source policy to agree; missing legacy-review settings need explicit
supplementary absence. Positive, malformed, incomplete or contradictory evidence
remains unproven, and conversation requirements remain visible. Raw identities and
existing encoding vectors are preserved.

The configuration collector also reconciles check timeouts with one explicit REST
minute-valued rule, accepting direct equality or an exact sixtyfold observed
GraphQL value. Other/ambiguous values refuse collection. This does not change
ordinary queue decoding or establish merge authority. See
[host-policy scope](github-host-policy.md).

Local combined contract/transport tests passed 207 cases, including actual
loopback provider fixtures, and strict Clippy/formatting passed. The
[PR84 checks](https://github.com/ArtAndrew/TreeHarbor/pull/84) subsequently passed.
Local analysis of saved provider observations found no remaining unknown
configuration fields; this is not a fresh installed-App report. Full Connected
acceptance remains required.

## Retaining runtime-tested development archives

Runtime CI now preserves the exact archive installed for its managed/native
lifecycle tests, after comparing the installed binary hashes with the archive and
dependency sidecars. The receipt distinguishes the actual checkout, PR head and
workflow run/attempt. It is unsigned and covers those runtime tests only; it does
not establish complete Connected acceptance, native dependency coverage or build
provenance. A separate managed-check App template now documents the permissions
needed for that development workflow without changing the original template.
The [PR82 checks](https://github.com/ArtAndrew/TreeHarbor/pull/82) passed on both
architectures. The retained runtime bundles were independently checked against
their receipts, all 590 manifest files, binary hashes and dependency-report links.
The unsigned receipts record the tested merge revision separately from the PR head.

## Selecting one workspace preparation

`node prepare-once --workspace WORKSPACE_UUID` selects an exact queued workspace
inside the existing repository/node/storage lease scope. An unknown, unavailable
or already prepared selection never falls back to another workspace. `--slot`
continues to choose placement independently; omitting the workspace flag keeps
normal scheduling. Reclaim preserves the attempt/slot and fences the older worker.
The new real PostgreSQL regression, 81 ordinary affected-package tests, strict
Clippy, formatting and CLI help passed locally. The installed Linux harness
prepares the later of two pending workspaces first and checks unknown/completed
selection. That scenario passed on x86-64 and ARM64 in
[PR83](https://github.com/ArtAndrew/TreeHarbor/pull/83).

## Selecting one node execution

`node run-once --run RUN_UUID` restricts the existing node/storage-scoped lease
claim to that execution. Unknown, foreign-node, actively leased and completed
runs return idle without consuming another task. Omitting the flag retains normal
scheduling. Authorization, stop handling and lease-generation fences are unchanged;
no database or object format changes. The real PostgreSQL regression passed locally
for out-of-order selection, no fallback, lease reclaim and revoked access. The
Linux harness exercises two queued tasks on one node through the actual CLI.
That scenario passed on x86-64 and ARM64 in
[PR81](https://github.com/ArtAndrew/TreeHarbor/pull/81).

## Replacement-node recovery drill

The cold restore workload now also retains a requested but unexecuted check.
After restoration, it explicitly revokes the old node credentials and restarts the
service; the old worker credentials must produce an explicit authentication error (rather
than an unrelated missing permission or transport failure), the old worker must
fail with Engine transport available, and no execution evidence may appear for
its check. That candidate cannot land. A newly registered node with fresh local
state, a bounded volume and a new approved program executes a fresh exact check
through gVisor, publishes the native candidate, exports it to ordinary Git and
cleans up. This tests deliberate replacement after stopping the original writers;
it does not resume an old task or reconcile a Connected GitHub publisher.
The scenario passed locally on Linux ARM64 using the actual installed PR79
package. Both architecture CI legs for this increment remain required; this is
not a release approval.

## Static toolchain notice inventory

The package builder now requires seven unchanged upstream notice files for the
pinned Rust standard library, compiler-builtins, libm and musl. A tracked manifest
binds their hashes and compiler version; omission, replacement, an unexpected path
or an unreviewed compiler pin refuses packaging. These files are third-party legal
materials, not additional TreeHarbor implementation. This closes a notice-inclusion
gap; a complete binary SBOM, build-input linkage and signed provenance remain open.
See [the inventory](../third-party/toolchain/README.md).

## Development installation and restore acceptance

[Package CI](https://github.com/ArtAndrew/TreeHarbor/actions/runs/40327207139)
built static Linux x86-64 and ARM64 archives, verified hashes, installed into fresh
prefixes and executed the CLI. The [packaging guide](release-packaging.md) describes
scope and temporary development artifacts. No approved release exists yet.

Runtime CI now uses installed service/runtime-init binaries for the managed agent
and native check workloads. The subsequent [cold restore drill](backup-restore.md)
uses real PostgreSQL dump/restore and copied objects, then verifies published history,
accepted changes and failure on missing/corrupt objects with original storage absent.
Both installed-runtime and cold-restore legs passed in the final successful
[PR76 CI](https://github.com/ArtAndrew/TreeHarbor/actions/runs/40318740436).
These legs do not establish Connected host reconciliation or safe resumption of
restored workers.

The installed static workload exposed a real mode-000 teardown failure: passing
raw filesystem flags through the standard open wrapper lost `O_PATH`. The runtime
now uses a typed `rustix` open, retains ownership/type checks, and has Linux/musl
regressions for unreadable directories, links and foreign ownership. Safe diagnostics
expose only the error kind, with a test excluding private error text.

## Connected Preview priority and candidate assessment

The 0.1.0-alpha.1 version is a build candidate, not a published release. A reviewed
scripted fixture and scratch-image recipe are included for the installed live
trial. Signed tagged artifacts and that complete trial remain unverified.

The experimental [agent-pair helper](../examples/connected-pr/README.md) uses the
installed Rust CLI for two prepared runs, stopped-file capture and optional
operator-controlled GitHub branch/PR publication. It preserves exact IDs, private
write-ahead requests and Rust publisher state directories on retry. Eighteen local
controlled-reply cases and the PR89 CI suite passed, including concurrent dispatch, lost replies,
snapshot mismatch and operator-file separation. These are orchestration tests;
the helper's complete installed GitHub/runtime workflow remains unverified. It
does not provision a host, issue credentials, operate a queue or authorize merges.

A separate tag-only signed-package workflow is prepared. It checks the exact
tag/source/workflow and an independent successful main CI attempt, then builds,
installs, runtime-tests and attests the same bytes in each producer job. It uses
the standard pinned GitHub action/CLI and retains candidates without publishing a
release or creating tags. Signing and the tagged execution remain unverified;
adding the workflow alone does not close the release gate. See
[packaging](release-packaging.md#preparing-signed-alpha-candidates).

The node CLI now accepts `seal-once --seal UUID`, selecting only that stopped-file
capture within the existing node/storage/authorization/lease scope. Unknown,
unavailable or completed selections return idle without claiming another task;
unqualified scheduling remains available. Local checks passed 22 PostgreSQL seal
contracts, 7 node and 18 service unit tests, plus CLI parsing/help. The
[PR87 installed-runtime CI](https://github.com/ArtAndrew/TreeHarbor/actions/runs/40650475574)
subsequently passed on x86-64 and ARM64: two eligible captures on one node, exact
later selection, idle/refusal without consuming earlier work, and preserved legacy
scheduling. The retained tested archives and sidecar hash chains were verified;
this is not signed provenance or complete Connected onboarding.

The next release targets one installed workspace-to-PR workflow for controlled
pilots: two isolated agents, immutable changes, real GitHub PRs and safe cleanup.
GitHub's ordinary checks, review and merge process handle the proposed changes.
Small alpha.1.x patches address pilot blockers; alpha.2 prioritizes repeat use and
onboarding based on observed feedback. TreeHarbor queue automation and full
Connected publication disaster recovery follow as separate verified increments.
Existing queue/candidate components below remain experimental; their complete
certification no longer blocks the PR-focused first alpha. See the
[release order](../ROADMAP.md).

Durability, exact identities, runtime/credential separation, no duplicate writes
on retry, verified installation and signed artifact gates remain. Standalone is
a later milestone. Neither an alpha tag nor the current tests establish production
readiness or complete the full two-mode roadmap.

Candidate policy capture now retains complete supplementary visibility in each
actual provider observation round (Report v2, QueueObservation v10), with the old
v1 encoding preserved. Explicit `--host-policy-settings` requests the existing
Contents-write grant for settings reads; the default does not escalate privileges.

The optional `host_policy_sequence` on `queue_admission_evidence` joins a fresh
capture to the owner-reviewed configuration, exact checks/candidate, latest
membership and current trust. Supported complete results can report a bounded
current admission assessment; `merge_verified` remains false and no write grant
is issued. Unknown review/workflow requirements and multi-member policy coverage
remain unproven. See [the contract](github-admission-evidence.md).

Schema 31 adds an immutable [check-dispatch policy record](github-check-publications.md#retained-dispatch-policy-record)
for new successful candidate publications under complete owner policies. It is
transactional with the one-shot dispatch grant and has a historical read action.
It is not complete candidate admission or merge authorization; older dispatches
are not backfilled. Installed-App acceptance of this increment remains open.

Schema 30 retains authenticated report sources. Legacy rows retain their payloads
with unknown attribution, so a new assessment requires fresh attributable evidence;
a replay cannot silently upgrade an old report's trust.

Local verification includes independent v1/v2 encoding vectors, actual HTTP
transport fixtures, PostgreSQL current-policy/source-revocation and populated
schema-upgrade tests, plus real CLI/service recovery for both report versions
after a committed response is lost. Provider payloads in these tests are fixtures;
this increment still needs full CI and live installed-App acceptance before its
behavior can count toward the release gate.

## Owner-reviewed configuration pins

AdmissionPolicy version2 binds a complete Configuration v1 to the owner-approved
policy. Adoption checks the exact upstream repository/base, effective rules and
entire required App/name set. The existing generation CAS, immutable records,
queue/execution fences and replay receipts apply without a database migration.
V1 bytes/digests stay unchanged. Explicit restoration creates a new generation
and does not revive an old queue, even when the required checks are identical.

`github policy-draft` constructs private reviewable input from a stable inspection
and managed/workflow requirements without hand-written rule hashes. It works
offline and refuses output overwrite. `policy-plan` previews the next context names
without approval, including a false `required_matches` during host setup.
`policy-adopt` explicitly stores the reviewed policy with a generation and replay
key; mismatching configured checks cannot be adopted.

Independent v2/v1 encoding tests, real PostgreSQL queue/CAS/ABA boundaries, actual
CLI/service crash recovery and private-file CLI tests exercise this increment.
Local verification on 2026-10-26 passed 388 ordinary workspace tests, 25
PostgreSQL admission regression cases, two CLI/service recovery scenarios,
formatting and strict workspace Clippy. Provider observations in those tests are fixtures. A pin records owner intent,
not a claim that GitHub currently enforces it. Current candidate-bound supplemental
visibility, complete review/workflow proof and final admission remain unfinished.
See [reviewed configuration](github-admission-policy.md#review-and-pin-complete-configuration-version2).

## Configuration inspection before the first PR

`github policy-inspect --config <private-app-config> --base <branch>` reads two
bounded configuration rounds independently of PRs, queue entries and local service
state. The default token is read-only; `--include-queue-settings` explicitly
requests Contents-write solely for GitHub's queue configuration read. No implicit
scope expansion, host mutation, policy approval or admission occurs.

A versioned configuration wrapper binds Profile v1 to explicit ref/repository
visibility, protection flags and complete bypass lists, without changing earlier
profile bytes. The report retains drift and revocation outcome. Supplementary
absence can resolve only specific absent REST fields when the sources agree;
contradictory, malformed, unknown or redacted data remain unproven.

Seven new contract tests, five network scenario groups and the CLI private-input
case cover independent encoding vectors, target/identity substitution, incomplete
or duplicate lists, drift, exact permission requests, revocation and errors.
These are local synthetic-provider tests, not an installed-App acceptance claim.
See [configuration inspection](github-host-policy.md#inspect-configuration-before-the-first-pr).
Current candidate policy/review/workflow proof and full admission remain open, along with both modes' remaining release gates.

## Effective host-policy analysis

The shared Rust contract now analyzes retained configuration separately from the
candidate. Profile v1 is independent of PR identity, preserves raw policy fields,
and has an independent Python/hashlib encoding vector. The historical API page
includes before/after configuration identities, complete required App/name sets,
distinct review requirements and named unproven conditions.

The interpreter compares all queue settings, rejects ambiguous issuers and unknown
clauses, distinguishes hidden bypass from an empty list, and does not infer review
counts/code-owner/team approval from `APPROVED`. Signature, linear-history,
HEADGREEN, non-MERGE and multi-member policy proof remain explicit missing evidence.
All complete verification flags remain false. Existing report bytes, receipts,
queue state and authorization are preserved; no database migration is required.

The focused contract/GitHub suite passed 172 tests, followed by 13 final interpreter
cases including two additional boundaries. The real PostgreSQL historical-read/
replay test and CLI/server process-loss recovery test passed, as did final strict
workspace Clippy and formatting. Exact-head CI remains required before merge. See [policy analysis](github-host-policy.md#policy-analysis)
for the encoding, supported interpretation and limits.

Complete current host-policy/review/workflow proof and final admission remain open. A historical diagnostic is not merge authorization. Both
mode lifecycles, operations, packaging and comparative benchmarks remain required.

## Host policy and review observations

The experimental [host-policy collector](github-host-policy.md) reads complete
bounded policy and review snapshots twice for an exact retained queue membership.
It keeps raw protection/ruleset documents, source identities and review threads;
redacted bypass actors and unavailable documents cannot become empty policy.
Version9 observations are exclusive, preserve old report formats and do not replace
the latest queue state. The API provides scoped immutable pages and an independently
specified evidence digest. The CLI uses the existing durable report journal.

Local verification passed 357 ordinary workspace tests and 309 real PostgreSQL,
materializer/node and service contracts on macOS, plus strict workspace Clippy,
formatting and the four queue-workload cases. The focused contract/transport suite
passed 161 tests. The actual CLI/service test kills both processes after the policy
report commits but before its reply arrives, then recovers the same receipt without
duplicate effects. It also caught a server stack overflow caused by embedding the
large payload in all queue reports; boxing that payload preserved the wire format
and the reproduced recovery scenario now passes. Exact-head CI remains required
before merging this increment.

Full supported-policy semantics,
owner-reviewed host-policy pins, workflow execution-context proof, final admission
and live host-policy acceptance remain open. Empty capture reasons never mean
permission to merge; all complete verification flags remain false. No App rights
were changed and no live acceptance credentials were issued for this increment.

## Candidate check-set evidence

The experimental [evidence reader](github-admission-evidence.md) evaluates every
pinned admission clause for one exact retained queue candidate. Managed requirements
join original collected runtime facts, immutable publication receipts and the exact
provider check. Report version 2 preserves the authenticated numeric/node ID pair;
legacy v1 bytes and replay remain unchanged and do not gain inferred linkage.

Missing, failed, ambiguous or inconsistent evidence prevents a complete set. PR
checks cannot cover the combined candidate. Historical evidence is distinct from
current source/policy/runtime/owner/reporter trust; revocation or cancellation
invalidates current use without erasing completed facts. Later check captures or
unknown same-context publications also fence current use. The read creates no
approvals, receipts or outbox events. Optional final-publication linkage requires
the same full candidate and membership. Independent encoding vectors cover the
returned historical evidence digest.

Workflow attempt/root-file diagnostics remain separate from execution-context
proof: those clauses still report `workflow_context_unproven`. Complete effective
host/review policy, final admission, unattended operation and live adopted-policy
acceptance remain gates. The complete merge/admission/host-policy flags stay false.
Provider/runtime fixtures are labelled. Required exact-head CI checks must pass
before merge; this is not an installable release.

Local verification passed 345 ordinary workspace tests, 308 real database/service
contracts on macOS, formatting and strict workspace Clippy. The new focused suite
passed 10 PostgreSQL cases and one wire
case; publication contract and loopback transport suites passed 14 and 13 cases.
The real CLI/service recovery case exercises both report versions, including a
committed reply lost to the client, restart and exact replay without duplicate
receipts or outbox effects. Published in PR69 after all six exact-head checks passed.

## Branch admission policy

Experimental [Connected admission policy](github-admission-policy.md) adds
schema29: owner-controlled branch policy references, immutable queue/check pins,
explicit adoption and compare-and-swap generation changes. New actions on adopted
branches require the current pin; revocation leaves a tombstone and restoring
older policy bytes creates a different generation. Legacy requests keep their
original receipts and do not inherit newly adopted approval.

The policy combines offline CheckPrograms/allowed validators and workflow
requirements. The owner-only read-only preview returns the next generation's
required App/name pairs without approving or configuring GitHub. Queue admission
checks the exact required set and reviewed rules fingerprint. Managed approval,
prepare/start/first collection and required-check dispatch check the current policy;
execution transitions also recheck dependencies after receipt/outbox writes.
Historical collected results and late publication reports remain recoverable.
Stale requested executions use normal drain/stop/removal fencing for cleanup.

Check target version2 and execution evidence version3 retain admission identity.
Version2 context names bind epoch/binding/base/generation/program, so older
same-SHA success cannot satisfy a rotated policy. Same-context unknown effects
remain fenced; a distinct new context can progress without retrying the old POST.
Legacy target/evidence encodings and permission grants remain unchanged.

Independent canonical/context/evidence vectors, actual loopback transport tests,
PostgreSQL revocation/ABA/CAS/scope/cleanup/migration tests cover this increment.
The focused suite passed 14 PostgreSQL cases plus one wire case. A real CLI/service
test also passed: process death before commit leaves no policy/receipt/outbox;
after a committed response is held from the client, killing both processes and
retrying returns the original receipt. It also covers owner-only preview, context
rotation, revocation/restoration and preservation of the legacy workflow policy.
Local verification passed 336 ordinary workspace tests and 298 real database/service
contracts, plus formatting and strict workspace Clippy. Provider/runtime fixtures
are labelled; live adopted-policy acceptance remains a gate. Full host/review policy,
workflow execution-context and final-admission certification remain incomplete;
verified merge/admission flags remain false. Published in PR68 after all six
required checks passed.

## Live managed required checks and repair

The [2026-10-25 acceptance record](evidence/connected-required-check-live-20261025.json)
now links actual managed gVisor execution to required GitHub App checks, retained
queue membership and the final published candidate. The original PR passed its
own check; its combined candidate failed. A fresh scripted repair passed separate
PR and combined-candidate executions and merged through the protected GitHub queue.
The Rust bridge then confirmed the exact candidate commit, tree and ordered parents
in the target history. Four distinct managed checks were published; old success
was not reused for a changed candidate. The later same-SHA `push` workflow is kept
separate from the selected `merge_group` workflow.

A real service kill plus deliberately hidden local acknowledgement recovered the
same report and check ID without an App configuration or another publication.
All four check workspaces and both scripted-repair workspaces were deleted through
product cleanup. All five temporary credentials were revoked within the authorized
hour, original grants restored, and the VM copy of the App key removed. The runtime
proxy and temporary volume were also removed. The trial used private operator drivers, an external
sandbox and a pinned offline check program. It is not packaged onboarding, an LLM
benchmark, a full server restore drill or evidence of performance superiority.

The trial also exposed a repeated-removal defect: after a settled removal and a
new enqueue for the same PR, the predecessor still blocked removal of the successor.
The conflict check now recognizes the same settled-removal evidence used by
re-enqueue. Unknown operations, absence without a receipt/positive no-send, and
attempts to remove a predecessor while its successor is live remain fenced.
The new PostgreSQL regression failed before the fix and covers three successive
cycles for both acknowledged-removal and positive-no-send paths. All ten dequeue
PostgreSQL tests passed on macOS and Linux, strict metadata Clippy passed locally,
and the previously refused live cleanup request succeeded after the update. The normal exact-head
CI checks remain required before merge.

Full policy/admission certification and unattended reconciliation remain open.
The product's `exact_candidate_published` content fact is true for the repair,
while `checks_verified`, `host_policy_verified` and `merge_verified` remain false
in the final publication view. No operator override changes those flags.

Experimental [required-check transport](github-required-check-transport.md) now
creates an exact App check after stable PR/group and required-context reads, then
rereads its immutable identity. Unknown writes are recovered by read-only complete
scans without retrying creation. Program/epoch-specific names prevent silently
reusing an older program's context. The initial policy proof requires the documented
legacy-protection profile; it is not a complete host-policy or final-merge proof.
Contract vectors and loopback HTTP tests cover drift, failure boundaries, exact
identities and bounded recovery. The later bounded live trial used explicitly
authorized Checks-write and Administration-read permissions on the test App only.
Experimental [managed check publication](github-check-publications.md) now adds
schema28, explicit Bridge `host.check`, execution-derived owner requests, one-shot
attempt/dispatch records, immutable reports and a private-journal CLI. Source,
owner/validator/runtime trust, binding, epoch and deadline are rechecked at the
dispatch boundary. Unknown writes remain fenced after expiry/cancellation and
cannot be reclassified as not-sent. Historical recovery never renews a grant.
Eight focused PostgreSQL tests passed, including populated migration, preserved
credential scope, negative execution, exact group head, revocation, replay and
expiry during receipt/outbox writes, and concurrent no-send/dispatch fencing.
The actual CLI/server kill regression also
passed: a lost reservation reply is safely closed as not-sent, and a lost committed
report reply replays exactly once without an App key. Git import is real; provider
and terminal-runtime observations in this regression are explicitly fixtures.
The bounded live execution/publication trial above now passed;
these components alone do not complete the product admission gate.

Experimental [managed Connected checks](github-managed-checks.md) now reuse the
trusted offline runtime for an owner-approved exact PR head or queue candidate and
completed Git import. PR checks need no existing inspection or queue entry.
Schema27 preserves collected group evidence and adds the separate PR source;
schema26 introduced immutable approval, source and execution receipts;
current status checks trust again. Unknown exits never become success, and source,
authority or permission changes fence new starts. Publication uses the separate managed-check publisher; execution alone does not
complete host admission. Collector-success fixtures in the original regression
are explicitly synthetic; the separate live record above uses actual execution.

Focused validation: `cargo test -p treeharbor-metadata --locked managed_checks --
--ignored --test-threads=1` passed 7 PostgreSQL contracts. The separate metadata
library suite passed 20 tests, including independent evidence encoding vectors.

Experimental [published candidate evidence](github-publication-proof.md) now compares
an exact retained queue candidate with the PR's final commit and observed target
history, including later descendants. Version8 records stable PR/ref snapshots,
ordered parents/tree and immutable-ID provider ancestry comparisons. It reuses the
assigned bridge, private journal and retained membership. This content fact does
not certify CI context, host policy or complete merge admission; those flags remain
false. The [actual installed-App diagnostic](evidence/publication-read-20261025.json)
matched acceptance PR2's candidate/final commit/tree/parents and current target;
its narrowed read token was revoked. Its historical membership input was an
operator diagnostic, not a product-retained chain. Later-descendant behavior is
tested with labelled fixtures. Squash/rebase mappings and full live source-chain
acceptance remain gates.

Experimental [owner workflow policies](github-workflow-policy.md) now pin exact
App/name, workflow identity, path, root-file bytes and expected context identities.
Additive schema25 stores immutable policies, generation-based active references
and explicit queue pins. Replacement/revocation fences fresh dispatch, including
changing away and back to the same policy. Legacy queues gain no approval.
Version7 file observations revalidate the complete retained attempt/check/membership
chain. A root file match is separate from current policy, CI success and runtime
context. The actual killed CLI/server replay and five PostgreSQL policy/upgrade/
source-linkage cases passed locally. The [installed-App read](evidence/workflow-file-read-20261025.json)
retrieved the actual executed workflow and verified its Git blob and SHA-256 hashes,
then revoked its read-only token. Its source remained a provider diagnostic;
product linkage, owner approval, runtime context, host policy and final publication
were not certified. No native validation or merge authorization is synthesized.

Experimental [exact-attempt evidence](github-group-attempts.md) links a selected
retained merge-group check to its workflow attempt and job through independently
validated provider IDs. Version6 records distinguish historical linkage from a
later current attempt, preserve original queue snapshots and recover after a lost
commit reply. Contract/HTTP fixtures, a real PostgreSQL linkage/replay case and the
actual killed CLI/server regression passed locally. The optional collector needs
Actions-read in addition to the existing read token. An explicitly authorized
permission update kept the test App installed only on the acceptance repository.
The [actual Rust diagnostic](evidence/group-attempt-read-20261024.json) linked its
original merge-group check to attempt 1 and revoked the temporary token. Its source
was a prior provider diagnostic, not a persisted product membership report.
Live product linkage, private entitlement, trusted definitions/policy and final
publication remain unverified.
No native validation or merge authorization is inferred from this evidence.

Experimental [candidate-check captures](github-group-checks.md) now bind two exact
commit/tree check reads to an earlier retained membership report. Version5 records
preserve all bounded suite/run/workflow identities and distinguish `merge_group`
from later same-SHA/name/App `push` checks. The read-only App collector, scoped
`queue_checks` API and real CLI/server killed-process replay passed targeted tests.
The [actual Rust public-repository diagnostic](evidence/group-checks-read-20261024.json)
also passed and revoked its token; product membership linkage and private-repository
entitlement were not part of that diagnostic. Current workflow attempt metadata
does not certify historical check attempts. Trusted definitions, exact attempts,
host policy and final published-history proof remain unfinished, with verification
flags false. No permission expansion, database migration or native-validation
promotion is included.

Experimental [retained group observations](github-queue-groups.md) capture actual
main, bounded complete queue membership and immutable candidate parents twice
using a narrowed read-only App token. Version4 reports survive lost responses,
client/service restart and later missing membership. The scoped `queue_groups`
read API pages original captures and correlates late/reordered signed facts by
binding/epoch/provider identity and exact base/head/tree. Reconnecting an upstream
does not mix new events into old evidence. Two agreeing reads and two-parent
relationships remain separate from CI success and final-merge certification.
The [actual Rust installed-App read](evidence/queue-group-read-20261024.json)
passed for both acceptance PRs after the queue emptied, observing actual main
separately from the older PR base and revoking both narrowed tokens. Populated
membership and crash tests use labelled provider fixtures; live populated-group
capture with this collector and full group/check/policy/final-tree proof remain
unfinished. Upgrade CLI and service together; no database migration is required.

A real installed-App queue test passed on the synthetic repository: both exact
PR heads were enqueued through the Rust CLI. Agent B's group passed three tests
and became main; the combined A+B candidate failed the budget test (`2048 > 1024`),
leaving PR1 open outside the queue. Four signed group events were durably retained.
After service SIGKILL, the actual last local acknowledgements replayed identically
without an App key or Git; attempt IDs, report counts and event digests were
unchanged. Temporary ingress was stopped, the webhook disabled and both one-hour
local credentials revoked and verified rejected. See
[queue evidence](evidence/connected-queue-live-20261024.json).
This is host-enforced validation, not general semantic conflict detection.
TreeHarbor still reports `merge_verified: false`: complete group membership,
required-check policy and final-tree certification remain release gates.

Ordinary PR queue dispatch now uses GraphQL `enqueuePullRequest` with the exact
head, `jump: false` and durable attempt correlation. An actual installed-App
REST async request had returned202 and then failed authorization; old requests
retain their original UUID recovery path and are never silently resent. Version3
queue reports retain separately typed enqueue receipts; contradictory transport
histories, attempts and positive no-send claims are rejected. Read-only observation
omits write-protected queue configuration while retaining and checking queue
identity. Dequeue version2 supports that snapshot without widening token scopes.
Upgrade service and CLI together. See [queue operations](github-queues.md).
Local verification passed 83 transport/contract tests, 21 PostgreSQL queue-related
cases and the actual CLI/server restart regression. Formatting and strict
all-target Clippy also passed. These targeted checks are distinct from the live
installed-App evidence and the full required CI suite.

A live Connected path now passed from the real App-imported synthetic revision
through two simultaneous isolated gVisor tasks, separate immutable ChangeSets,
actual App branch/PR publication and exact selected-check capture. The tasks edit
the same `src/lib.rs` in independent workspaces. Each published head passed three
GitHub Actions tests. Publication, PR and inspection tokens were revoked. After
service SIGKILL/restart, all six completed results replayed identically with no
App configuration or Git executable. See the [reviewed evidence](evidence/connected-live-20261024.json),
[PR 1](https://github.com/TreeHarbor/TreeHarbor-acceptance/pull/1) and
[PR 2](https://github.com/TreeHarbor/TreeHarbor-acceptance/pull/2).
These are scripted acceptance workloads, not LLM or performance results. Neither
PR was enqueued during this earlier observation. The later queue acceptance
above established signed live delivery and combined-candidate rejection; repair
and complete final integration mapping remain unverified.

The experimental runtime adapter now selects native Linux x86-64 or ARM64 from
the compiled controller target and requires matching Engine/image architecture.
It retains the same immutable image, external gVisor isolation, bounded ext4
volume, durable intent and uncertain-outcome rules. It has no emulation fallback
or platform override. The CI runtime matrix exercises both architectures with
the same supervisor/controller/managed-run/native-check suites and a real
foreign-image rejection case. Local ARM64 supervisor and controller acceptance
passed in an isolated Linux VM, including simultaneous tasks, actual resource
exhaustion, autonomous teardown and lost-response recovery. This does not add a
macOS sandbox, automatic VM installer or production security certification.

A live [installed-App read connection](github-connection.md#verification-and-remaining-gates)
passed on the public synthetic acceptance repository on 2026-10-24. The actual
Rust client verified pinned identities and revoked its narrowed temporary token.
The service retained a separate live observation in PostgreSQL; SIGKILL/restart
and replay without an App configuration preserved the exact observation and IDs.
A subsequent [actual App source import](github-import.md#resource-and-verification-boundaries)
passed through a trusted Linux aarch64 bridge: the pinned synthetic root commit
was retained as 15 native objects and restored through server export to ordinary
Git with the original commit/tree, all seven paths and strict object verification.
The imported fixture contains one commit. SIGKILL/restart retained its identity, and
recovery required no App key, Git or original local spool. The later publication
and ARM64 runtime observations above are separate acceptance steps. Complete queue
acceptance and the planned remote command transport remain open.

Completed `github import` retries now print the same v1 result as the initial
completion, including exact native revision/snapshot. The assigned bridge's context
supplies that result from its registered source after current authorization checks;
pending contexts supply null. No schema migration or new permission is needed.
Upgrade CLI and service together; older servers do not supply the new context field.
Local verification passed all 12 metadata import cases, the actual CLI/server
restart and full-history transport case, strict all-target Clippy and formatting.
The upgraded Linux client also returned the exact original result for the live
accepted import without an App key, Git or local spool. Broader live histories,
PR/check/queue acceptance and release operations remain unfinished.

The experimental [MCP stdio adapter](mcp.md) exposes twenty named agent tools
through the existing authenticated service. It fixes repository scope from a
private credential and adds no validation, approval, runtime or publication
authority. Native queue request/cancellation is separate from admission; Connected
queue operations retain the owner/bridge workflow. Candidate identity and managed
check status are separate tools, and historical passing evidence never grants
current admission.

The independent wire client passed lifecycle, scope rejection, bounded-input
recovery and protocol-only output checks. Two actual SDK child clients negotiated
the two supported protocol revisions against PostgreSQL and the HTTP service.
They passed overlapping immutable proposals, exact replay, history/diff reads,
native queue request/replay/cancel without moving main, server/client restart,
stale generation/foreign workspace refusal, immediate revocation and drain.
Runtime facts in this test are explicitly fixtures. Local regression passed 263
ordinary workspace tests and, separately, 257 PostgreSQL/materializer/node/service
tests. The final extended MCP scenario and independent wire test also passed.
Strict all-target Clippy and formatting checks passed. Full MCP host/runtime
onboarding, complete two-mode queue-to-publication acceptance and packaged
installation remain release gates.
All five required PR51 checks passed before merge: 263 ordinary tests on each OS,
265 explicit PostgreSQL/Linux tests, real TLS/failure and gVisor lifecycle/native
publication scenarios, formatting, strict Clippy and contribution rights.

Experimental [event recovery](github-event-recovery.md) now connects owner-bounded
requests, explicit `host.recover` bridge permission, durable PostgreSQL scan/detail/
dispatch records and the resumable `github recover-events` command. Schema 24
preserves old events and permissions. One dispatch per GUID/recovery is authorized;
replay or lost responses cannot grant another send. Accepted/unknown/not-sent
reports remain separate from actual signed inbox receipt.

Because the delivery GUID header is not HMAC-signed, correlation compares a
versioned digest of App-authenticated parsed payload with independently verified
inbox content. Raw signature/body provenance remains separate. Changed payloads
fail closed. Coverage and merge verification stay false, including after a scan
reaches its observed pagination end.

Local targeted checks passed eight real PostgreSQL recovery tests, including
populated schema-23 upgrade, cancellation, expiry during commit, concurrent
same-GUID dispatch and spoofed GUID/content mismatch. The actual CLI/server kill
test passed all four lost-commit boundaries (page, detail, send grant and report),
then resumed without the App key and confirmed receipt through the real HMAC
receiver. Transport/contract regression passed, including read-only content
inspection and changed payload rejection. Provider observations are explicit
fixtures; none establishes a real App installation. All five required PR50 checks
passed before merge: 262 ordinary tests on each OS, 264 explicit PostgreSQL/Linux
contracts, strict Clippy/fmt, TLS failure tests, contribution rights and the actual
gVisor lifecycle/native-publication harness. Installed-App and full queue
membership/check/final-tree acceptance remain open.

The [webhook HTTPS recipe](webhook-https.md) now supplies a dedicated Caddy 2.11.7
configuration for the existing Rust receiver. It proxies only POST /github/events
to the private Unix socket, preserves signed bytes, bounds requests/deadlines and
filters request headers/URI from runtime error logs. Certificates are provided by
the operator; no public DNS, automatic issuer or App installation is provisioned.
It does not expose the general command API or act as a sandbox/rate limiter.

Local acceptance passed all eleven scenario groups using the actual config,
real Caddy, Rust receiver and temporary PostgreSQL schema. Coverage includes TLS
trust and replacement, HTTP/2, exact body/header limits, slow requests, duplicate
headers, retained raw group bytes, restart/replay, revocation, proxy SIGKILL before
and after commit, DB lock timeout and log filtering. An initial test incorrectly
expected HTTP 504 for a DB lock; the existing 5s database lock timeout returns 503
before the receiver deadline. The expectation was corrected without changing
production timeouts. Linux execution passed in the required PostgreSQL CI job;
all five required checks passed for [PR49](https://github.com/ArtAndrew/TreeHarbor/pull/49)
before merge. The App/probe data
in this test is an explicit fixture, not live GitHub evidence.

The [GitHub queue acceptance kit](../examples/github-queue/README.md) now provides a
synthetic Rust seed, a pinned `merge_group` workflow, exact overlapping edits and a
private-App permission template. Its local driver runs actual Git/Cargo: baseline
and three independent proposals pass, a textually clean combination fails its
budget invariant, an explicit new repair passes, and a separate overlap conflicts.
The workload is configured to run in both OS CI jobs. This prepares live-host acceptance;
it is not an installed App or a completed TreeHarbor Connected scenario.

A separate read-only operator diagnostic records bounded queue/commit/check
snapshots using GitHub CLI. Its query was accepted against real TreeHarbor PR47,
returning the merged commit/tree/parent and a null queue. This verifies query syntax
and that observation only; populated queue membership and final mapping still need
the eligible live fixture. Truncated pages are explicit errors. Diagnostic captures
always keep `merge_verified: false` and cannot register product validation.

Merged signed-event intake (PR47, schema23) has passed all five required checks.
Inspected CI logs include 244 ordinary tests on each OS, 255 explicit database/Linux
transport tests and 42 actual gVisor runtime PASS lines. The receiver validates
original bytes, commits scoped immutable events/dedup/outbox before acknowledgement,
and recovers after process loss. Actual installed-App callback acceptance, delivery
backfill, complete group membership/check/final proof and the full operational/
installation/benchmark gates remain open. Older entries below record prior stages;
their local counts and then-pending features are historical, not current totals.

Experimental [explicit queue removal](github-dequeue.md) adds an independent Human
PR-scoped authorization, one-shot Bridge dispatch, immutable PostgreSQL reports
and a recoverable `github dequeue` command. Original local queue cancellation
never gains remote-write authority on upgrade. Dequeue waits for terminal original
enqueue evidence; absence, elapsed time or an unavailable result cannot substitute.

Schema22 retains source/grant/history data and adds monotonic positive no-send
evidence. QueueObservation v2 distinguishes a completed preflight failure from a
lost host response; v1 reports remain readable and cannot assert no-send. A new
explicit intent is fenced while an earlier removal could still execute. Known
merge revisions/trees and late receipts survive newer missing observations.

Local verification: 239 ordinary workspace tests passed, as did nine final focused
PostgreSQL cancellation tests. The actual CLI/server kill scenario recovered lost
committed grants and reports without the App key or a Git executable. Strict
all-target Clippy passed. The full explicit database/materializer/node/service run
passed 239 tests. All required exact-head CI remain mandatory before merge. Provider tests are labelled fixtures: minimal
live App permissions, real queue behavior and complete group/final-tree proof
remain unverified. Both-mode lifecycle, operations, installation and benchmark
release gates remain open.

Experimental [GitHub queue delivery](github-queues.md) joins an explicit Human
`host.queue` request to the assigned Bridge's `host.merge` capability, durable
one-shot dispatch and private CLI recovery journal. Selected head checks, PR/base,
rules and queue configuration are recollected before an exact-head native queue
PUT. Replay or an unknown response cannot trigger another PUT. Async result GETs
use the retained UUID and a separately narrowed Contents-write token; that API
requires write permission even though recovery only reads it.

Schema21 preserves previous records/grants and retains append-only queue reports.
Late journal reports preserve the provider UUID without replacing a newer snapshot.
Terminal async results survive later missing responses. A confirmed failure permits
a new explicit owner request; a404, expiry or local post-dispatch cancellation does
not. Actual CLI/server process-loss tests and provider transport fixtures cover
recovery, scope, concurrency and stale targets. No fixture proves a live installed
App. Durable merge-group events, membership/check/final-tree proof
and real host acceptance remain unfinished; `merge_verified` stays false.

Local verification: 231 ordinary tests passed. The explicit database/materializer/
node/service run passed 228 tests and exposed a malformed key in the new CLI test
journal. After correcting that fixture, the remaining CLI scenario passed, including
late-UUID and terminal-result replay without App configuration or Git. Formatting
and strict all-target Clippy passed. Required Linux/macOS, PostgreSQL and actual
gVisor CI are still required before merge; these local results are not live-host
acceptance.

New [exact GitHub check observations](github-inspections.md) provide an owner
request, assigned read-only bridge, typed capture and recoverable `github inspect`
command. Check names and App IDs are pinned to the exact published head. PR head,
base and active ruleset snapshots are compared before/after capture. Missing,
ambiguous, rerunning or non-success results never become selected success. These
are historical observations, not complete host-policy verification or permission
to merge; legacy protection/statuses and merge-group validation remain distinct.

Schema20 preserves existing PR/publication/source records and grants. A shared pure
Rust contract evaluates reports without introducing HTTP/JWT into metadata. The
inspection deadline is independent of earlier branch delivery; current version,
projection cancellation, binding, credential and epoch still fence collection.
Capture/report replay, source staleness, populated upgrade and actual CLI/server
process-loss tests use explicit provider fixtures. Actual installed-App, queue,
full both-mode lifecycle and installable release gates remain open.

Local verification for this inspection increment: 220 ordinary tests and 221
explicit PostgreSQL/materializer/node/service tests passed. Six final focused
inspection tests and the actual CLI/server recovery test passed after historical
receipt handling was finalized. Formatting and strict all-target Clippy passed.
Required Linux/macOS, PostgreSQL and real-runtime CI remain mandatory before merge.

New [GitHub pull request delivery](github-pulls.md) connects an owner-selected
observed branch publication to PR creation or explicit title/body updates. Schema
19 retains immutable intent/lineage/full-graph pins, one-shot dispatch, scoped
provider identity and uncertain-outcome recovery. The Rust CLI journals before
claim, uses narrowed App tokens and checks current eligibility before token creation
and the single host write. Repeated attempts observe only; they cannot authorize
another POST/PATCH. Code updates remain separate branch publications.

Tests cover lost host responses, closed/ambiguous PR search, stale sources, scope/
revocation/epoch/deadline fences, concurrent claims, populated schema18 upgrade and
actual CLI/server restart after losing a committed grant. Host observations are
explicit fixtures, not real installed-App evidence. Large escaped PR text survives
journal recovery. Metadata PATCH preflight is not atomic with a simultaneous human
edit on GitHub. Full installed-App, exact checks/queue, automatic lifecycle,
operational recovery and installable two-mode release gates remain open.

Local verification: 209 ordinary tests and 214 explicit database/materializer/node/
service tests passed. A final focused run passed all eight PR transport tests and
the additional escaped-text journal regression. Formatting and strict workspace
Clippy passed. Linux-only host/runtime paths remain subject to required CI; none
of these results substitutes for installed-App acceptance.

New [accepted-version GitHub projection](github-projection.md): an owner selects
the exact current accepted ChangeSet version and binding. The service derives one
immutable commit from the retained base/operations/result and acceptance time,
reserves and syncs it, then commits a full-graph pin and replayable ready receipt.
Version, binding, authority, permission and deadline fences apply after IO and
after receipt/outbox writes. The assigned publisher exports through a separate
`host.publish` purpose; `host.read` tokens do not gain publication access. This
does not register a base, move a ref or approve any checks/merge.

Local verification: 187 ordinary tests and 200 explicit PostgreSQL/materializer/
node/service tests passed, plus the separate public HTTPS connection test.
Five focused projection tests passed again after final HTTP/error assertions.
Coverage includes concurrent completion, cancellation/version/access changes after
disk IO, expiry inside receipt/outbox writes, full-graph retention, populated
schema-16 upgrade and actual CLI/server kills before and after commit. Exported
Git history passes strict fsck with the exact original parent and accepted content.
These fixtures do not prove a real installed App or PR/queue workflow.

Schema 17 preserves existing imports/bindings/credentials without added grants.
Actual GitHub branch/PR creation, check/queue reconciliation and installed-App
acceptance remain release gates, as do the full two-mode operational requirements.

New [exact GitHub source import](github-import.md): an owner fixes the Git commit,
binding, epoch, deadline and budgets. Only the assigned Bridge's `host.read` may
upload that request; Human source routes remain separate. Schema 16 preserves
existing bindings/observations/credentials and partially uploaded Human sources.
Completion checks the native root's GitOrigin and full graph membership, pins the
source base and commits a replayable receipt/outbox without writing main or granting
validation. Current access, cancellation, binding and expiry fences apply after IO
and after transactional writes.

The Rust CLI uses fresh one-repository App access, private full-history fetch and
native conversion, a durable intent and resumable object upload. The Linux Git
download supervisor bounds time/per-process resources, detects parent loss and
refuses redirects; hard aggregate quotas and arbitrary process teardown still
require an external runtime. Failed partial stores cannot masquerade as completed
bundles. Network download currently supports GitHub.com/SHA-1/Linux only.

Local verification: 185 ordinary tests and 194 explicit PostgreSQL/materializer/
node/service tests passed. This includes expiry inside request/begin/finish writes,
populated schema-15 upgrade, wrong Git identity, revocation between disk write and
publication, concurrent completion and actual CLI/server restart followed by exact
Git export. Strict all-target Clippy and formatting passed. Linux smart-HTTP,
redirect/timeout/parent-loss fixtures run separately in required CI; local macOS
tests do not prove those Linux behaviors. A real installed-App import and the full
PR/check/merge-queue workflow remain release gates.

New [durable GitHub bindings](github-connection.md): Human repository owners
configure/revoke immutable Connected bindings; only the assigned Bridge with
`host.read` can register a bounded connection attempt and its immutable observation.
This permission is separate from publication and cannot be granted to agents.
Schema 15 preserves existing tokens/grants without expanding their permissions.
Current scope, assignment, authority epoch, revocation and post-write expiry are
checked. CLI retries retrieve completed observations without the App key or a new
network probe. Historical receipts do not reactivate revoked bindings or confer
publication readiness. PostgreSQL stores identifiers/observations, never App keys
or temporary GitHub tokens. The server trusts its assigned bridge reporter.

Local verification: 183 ordinary tests and 187 explicit PostgreSQL/materializer/
node/service tests passed. New cases cover concurrent binding/report requests,
post-write expiry, immutable receipts, cross-tenant/role/epoch/revocation fences,
unchanged existing credentials after upgrade, and actual CLI/server restart.
The CLI rejects substituted App pins before network access and reads completed
observations with the App configuration removed. Those observations are trusted
fixtures; they do not establish an installed-App or complete Connected pass.

The earlier [GitHub App connection probe](github-connection.md): an explicit trusted
operator command checks App/installation/repository/owner identity, requests and
verifies one-repository read access, independently enumerates token scope, reads
repository metadata and revokes the temporary token. HTTPS/API version, response
bounds, deadlines, redaction and no-redirect/no-retry behavior are explicit.
Queue ownership eligibility is reported separately from unverified configuration.
That probe alone does not bind a repository. Source import is a separate command;
PR publication and queue admission remain unimplemented.

Local verification: 182 ordinary workspace tests and 178 explicit PostgreSQL/
materializer/node/service tests passed; strict all-target Clippy and formatting
passed. New HTTP-client fixtures include identity substitution, scope escalation,
expiry/suspension, lost token response, bounded slow/large responses and revocation
failure. OpenSSL independently verifies a fixture JWT signature. A separate real
public GitHub HTTPS test passed with API version 2026-03-10 and no credentials.
These are not installed-App/real-host integration evidence: authenticated App
setup, authenticated real-host import, PR/check/queue reconciliation and confirmed merge
remain release gates. Existing native runtime checks remain required in CI.

Explicit [workspace cleanup](workspace-cleanup.md) now joins schema-14 release
metadata to a guarded physical node operation, owner status and `node cleanup-once`.
A durable intent precedes unlink; a separate completion record precedes atomic
source-pin/slot release. The node checks the existing runtime journal and current
Engine, retains the registered placement inode, and resumes after partial deletion.
Completed receipt reads avoid the node/slot locks, including during successor work.
The assigned validator can explicitly release a collected native check's workspace;
immutable evidence remains available and final publication still rechecks context.

Local tests cover real file deletion, permissions, symlink/hardlink containment,
worker SIGKILL during unlink, after local completion and after metadata commit,
slot reuse, CLI/HTTP ownership and exact replay. Database tests cover current
fences, concurrent claims, expiry during writes, populated schema-13 upgrade and
retention of accepted ChangeSet graphs. These are distinct from real Linux/runtime
evidence. The required gVisor harness also passed removed-runtime proof, worker-loss,
active successor replay, check-file release before publication, and source/Git
export after agent-file deletion in
[CI 39932578201](https://github.com/ArtAndrew/TreeHarbor/actions/runs/39932578201).
A missing real runtime marker blocked deletion despite a database removal record.
These observations apply to the pinned Linux/runtime profile, not arbitrary
unmanaged code or host replacement.
Local verification: 169 ordinary tests and 178 explicit PostgreSQL/materializer/
node/service integration tests passed (four concurrent integration cases), including
actual CLI drain/delete/replay and collected-check release. Formatting and strict
all-target Clippy passed. CI independently passed 169 tests on each Linux/macOS
runner, 178 PostgreSQL integration tests and the actual runtime harness. The five
required checks remain mandatory for subsequent heads.
Automatic cleanup scheduling, abandoned-journal/artifact retention, node replacement
and full release gates remain open. This increment is not a product release.

Experimental [managed seals](managed-seals.md) now connect filesystem capture to
owner acceptance. A [selected-file capture library](capture-format-v1.md)
now creates an independently verifiable immutable artifact from an exact baseline,
with explicit replacements/deletions/exclusions and sparse coverage checks. This
library does not prove runtime quiescence. Schema 13 now adds durable owner requests,
stop/cancel, fixed deadlines and fenced node claims, with PostgreSQL tests. A node
adapter rechecks removed runtime identity and persists a separate completion record.
Scoped server publication binds an immutable declaration, proves baseline
membership from the exact original snapshot and commits ready pins/receipts
atomically. The node adapter connects capture to publication and supports exact
completed-response replay. [Owner HTTP/CLI commands](managed-seals.md) now request,
inspect, cancel and accept seals. Acceptance computes the exact sealed operations
through the shared native engine, preserves original run/base lineage, enforces
version CAS and atomically retains the result without carrying over checks.
Automatic workspace cleanup, the wider fault matrix and full release gates remain open.

Local capture/acceptance verification: 164 ordinary tests passed; 164 explicit
PostgreSQL/materializer/node/service tests passed with four parallel test cases.
Seven new publication tests cover scoped baseline proofs, child-first uploads,
restart/reclaim, exact replay, quotas, GC retention, current access fences and
expiry inside finalization. These database tests use trusted runtime fixtures.
Four additional acceptance tests cover version CAS, borrowed reservations, current
access/epoch/drain fences, GC retention and expiry inside final commit. An actual
CLI/server test kills the server before object publication and after commit,
recovers the exact accepted binary/directory result and rejects forged identities
or result bytes. Independent reservation vectors and strict wire tests are included.
These local tests do not prove the real-Linux capture adapter. The required
gVisor harness separately exercises two real writing agents, capture/acceptance, worker
loss after artifact durability, markerless recovery, active-writer stop, exact
checks/review/publication and restoration into ordinary Git. This path passed in
[CI 39912060970](https://github.com/ArtAndrew/TreeHarbor/actions/runs/39912060970),
together with Linux/macOS Rust checks and PostgreSQL contracts. It remains required
on subsequent changes. This evidence covers that pinned Linux/runtime profile,
not arbitrary unmanaged writers, other runtimes or a complete mode release.

New review increment: [immutable review diffs](review-diff.md) show an exact
accepted ChangeSet version, prepared integration candidate or two registered
native revisions through read-only HTTP/CLI. Candidate diffs compare the captured
target head against the prepared merged result and expose immutable target,
policy, proposal and run context. Retained candidates remain inspectable after
supersession, cancellation or publication, subject to current repository/access
fences. Reading never approves a candidate or makes old checks current.
Byte paths, empty directories and bounded text/page behavior remain unchanged.

Ordinary [proposal version updates](change-proposals.md) now atomically make that
ChangeSet's older pending queue entries/candidates stale, matching rebase behavior.
Published history and old evidence remain retained. New candidates require fresh
checks/review; failed updates and completed-request replays cannot repeat mutations.

Local verification for this candidate-review increment: 148 ordinary workspace
tests and 144 explicit PostgreSQL/materializer/node/service tests passed, along
with formatting, strict Clippy and independent fixture reproduction. The required
Linux gVisor job also tests candidate inspection against checked files and ordinary
version replacement during a running check. Local macOS tests do not prove that
runtime behavior. The complete release gates below remain open.

New rebase increment: [immutable ChangeSet rebase](change-rebase.md) adds owner
start/status/cancel and durable server preparation of one accepted version on an
exact native base. Schema 12 retains original run/version lineage and pins, and
atomically makes pending older candidates stale. This creates a single-parent
revision without moving refs or copying validation. General history stack rewriting
remains open; this does not complete Standalone.

New history increment: [scoped native history](native-history.md) now exposes
commit display, deterministic all-parent or first-parent log pages, ancestry and
all best merge bases through actual HTTP/CLI. Queries read only verified commits
from registered repository roots, with current authority/permission fences and
GC holds. They neither move refs nor implement rebase.

New source-history increment: [live source export](live-source-export.md) downloads
a registered native base and its complete reachable graph through scoped reads.
The CLI verifies a bounded binary archive and atomically publishes a full native
pack v3, usable for reimport and optional Git export. Actual CLI tests restart the
server, remove original source packs and recover both imported Git origins and
newly published two-parent native commits. Full server backup remains unfinished.

New interop increment: [Git bundle import](git-import.md) converts an exact Git
commit's complete parent/tree graph into a durable full-source pack v2. Import
preserves original commit IDs/bytes, verifies first-parent deltas, and feeds the
existing scoped resumable source upload and native workspace preparation. No
network credential, main-ref update, authority cutover or CI approval is implied.
The local native path works with Git absent after optional import/export.

New increment: [managed native checks](managed-checks.md) bind approved offline
commands to exact candidate files and derive validation from removed, bounded
runtime observations. Schema 11 persists programs, executions and immutable
evidence. Generic agent exits and manual reports cannot satisfy registered programs.

An [installed Standalone overlap drill](native-integration.md#installed-two-agent-overlap-drill)
now connects those components on one protected native `main`. Both agents edit
the same path from one revision. The first lands after a real check and review,
the second reports a content conflict, and its resolved version requires fresh
evidence. The signed ARM64 run verified native history and an ordinary Git
restore after workspace cleanup. Its native commands ran in an isolated network
namespace, with Git execution observed at the explicit export step. [Run receipt](evidence/standalone-agent-overlap-20261109.json)
The node verifies pristine inputs before first start; recovery uses the existing
runtime and preserves build outputs. A required Linux scenario now exercises this
path in `scripts/test-native-checks.py`; local database tests cover replay, current
assignment/credential fences, missing-exit errors and populated schema-10 upgrade.
Local verification: 104 ordinary workspace tests and 117 real PostgreSQL/transport
tests passed, with fmt and strict Clippy. The first real-runtime pass is
[CI 39728681125](https://github.com/ArtAndrew/TreeHarbor/actions/runs/39728681125).
The required job retains the added server-death/collection replay and node-revocation
checks on every subsequent head. Automatic scheduling, logs/artifacts, retention
and release gates remain open.

New admission increment: [native integration](native-integration.md) adds durable
policies/refs, a serial queue, immutable proposal/integration commits, scoped check
runs and human reviews, exact final admission and atomic publication. Schema10
preserves accepted schema9 data. Actual CLI/server restart tests merge compatible
same-file changes and report a conflicting third proposal without Git on PATH.
Validation outcomes in those transport tests are trusted fixtures; the managed
check path above has a separate real-runtime harness. Automatic scheduling and a
complete Standalone release remain open.

The [native snapshot merge](native-merge.md) combines exact
base/current/proposed trees, preserves original inputs and reports structured
conflicts. Real-Git reference fixtures and a no-Git local-storage test pass locally.
The library has explicit conservative limits; its output now feeds native admission.

New increment: [immutable change proposals](change-proposals.md) expose owner-scoped
resumable blobs and server-computed result trees through HTTP/CLI. Schema9 adds
purpose-specific upload state; accepted proposals preserve original run/base lineage.
Local PostgreSQL/transport tests passed, including server process loss and exact
replay. The required Linux harness also submits overlapping real managed-agent output.
Managed filesystem sealing now has the separate acceptance path above. Managed
offline checks are described above.

Development increment: [managed AgentRun](managed-runs.md) requests, owner-bound
status/cancellation, immutable runtime policy/placement records and terminal receipt
replay now have real PostgreSQL tests. Schema 8 preserves existing runs and reserved
preparations. The actual service/CLI-to-gVisor path passed in
[CI 39641169748](https://github.com/ArtAndrew/TreeHarbor/actions/runs/39641169748):
native import, bounded preparation, simultaneous isolated agents, cancellation/drain,
resource outcomes and worker-loss recovery. No complete authority mode is implied.

| Component | Evidence | Remaining |
|---|---|---|
| GitHub App connection/import/projection | Live scoped import and two isolated agent proposals published as real App branches/PRs, exact head-check capture and restart recovery; actual enqueue, signed group callbacks, passing main and incompatible combined-candidate rejection | Complete group/policy/final-tree verification, repair workflow, incremental reuse and unattended operation |
| Canonical SHA-256 object format | Versioned framing, independent golden vectors, strict decoder | Compatibility policy for later formats |
| Immutable directory trees and operations | Exact expected-before checks, canonical subtree operations v2, bounded structural diff, structural sharing, explicit deletes; native merge and Git reference matrix | General history rebase, broader rename/base support, live-server Git interop |
| Local object store | Atomic no-clobber writes, digest verification, file/directory fsync, tenant directories, physical generations and upload receipts | S3, backup/restore, kill fault campaign |
| Native DAG and admission | Scoped history/log/ancestry/merge-base HTTP/CLI, persisted refs/policies/queue/checks/reviews, verified candidate commits, final transactional admission and no-Git CLI/process-loss tests | General history stack rebase, automatic scheduling, full lifecycle and recovery |
| Review diff | Read-only exact ChangeSet/candidate/revision HTTP/CLI, retained integration/policy/version/run identity, scoped GC holds, bounded byte paths and text, actual Git path oracle and restart/page/error tests | Review UI, persistent diff indexing and larger-repository profiling |
| PostgreSQL metadata and outbox | Real database transaction/idempotency/lease tests; repository authority/epoch checks; additive schema 28 with publication, queue, event recovery, owner policy, PR/group managed-check and required-check delivery ledgers; local service pool and crash/replay | Remote service integration and full server restore |
| Native ChangeSet intake | HTTP/CLI immutable proposals and separate ready-seal acceptance, scoped blobs, computed versions, original run lineage, atomic pins/outbox and process-loss replay | GitHub base synchronization, remote transport and retention |
| Protected incremental source reads | Pinned sessions, verified frontiers, bounded prefix batches and descriptors surviving local GC; authenticated workspace-root sessions | Per-tenant service quotas, bulk node delivery and S3 |
| Native file materialization | Private copies from exact snapshots, full/sparse selection, staged expansion preserving edits/deletions, bounded IO and filesystem checks; guarded node publication and selected capture after runtime removal | Cache/reflink, wider capture fault matrix and Git-compatible format |
| Object catalog and retention | Receipt-bound publication, typed edges, atomic persistent pins, read holds, generation-safe retirement/retry; independent reachability model | Automatic GC/reconciliation/dry-run, abandoned-upload cleanup, S3 and full restore |
| Exact validation and native publication | Context binding, immutable scoped receipts, current check runs, reviewer policy, final target/policy/revocation checks and atomic ref/audit/queue/pin commit | CI artifacts/logs, automatic check scheduling, evidence retention policy, review UI |
| Credentials and agent commands | Repository-scoped opaque tokens, transactional revocation, distinct actor classes, owner-bound reads and strict command dispatch shared by CLI/HTTP/MCP | Remote transport and production identity/admission integration |
| Local HTTP service and CLI | Actual Unix-socket server/client, trusted admin and file-preparation node CLI, private credentials, bounded HTTP/pool, strict startup schema, SIGKILL replay, cancellation/rollback, reconnect and graceful shutdown tests | TLS/remote access, packaged installation |
| Workspace baseline API | Owner/generation/epoch-bound directory pages and verified blob download, repeated authorization, final revocation/drain rejection, bounded response ownership, actual CLI/HTTP tests | Bulk delivery to nodes, remote streaming, persistent cache and runtime binding |
| Source graph uploads | Authenticated scoped sessions, child membership, fixed deadlines/budgets, backend identity, binary HTTP/CLI, concurrent retry, restart and schema-v5 upgrade tests | Incremental reuse, streaming/batching and automatic cleanup |
| Native directory import | Explicit selection, descriptor-relative capture, durable pack/journal v1, independent vector, actual CLI-to-server partial-upload recovery and completed replay with Git absent from PATH | Incremental reuse, automatic spool cleanup and runtime-proven snapshots |
| Source delivery profiles | Canonical full/sparse format with independent vectors, immutable scoped definitions, workspace foreign-key binding, v4 upgrade, authenticated CLI/HTTP and exact node use | Profile retention and generation-aware expansion |
| Workspaces and runtime | Owner-bound requests, exact source/runtime bindings, trusted actual observations, drain and terminal replay; real CLI/PostgreSQL/gVisor recovery tests; selected capture/accept API | Automatic resource release, scheduling, wider fault matrix and host replacement |
| Runtime task supervisor | Linux namespace init, privilege guards, environment clearing, guest process limit, child reaping and deadline; real gVisor CI harness | Automatic workspace cleanup and production runtime provisioning |
| Local runtime controller | Versioned immutable profiles, restricted Engine API, bounded ext4 identity, exclusive durable volume assignment and create/start/remove journal; real-runtime fault harness and managed-run adapter | Provisioning, host/engine replacement recovery and cleanup automation |
| Workspace preparation reservations | Operator-registered node storage, scoped job claims, immutable source/slot/attempt identity, renewal/reclaim, exact file-ready observation and drain retention; real PostgreSQL race/upgrade tests | Cleanup scheduling after runtime removal |
| Workspace cleanup | Exact placement/run, current node claims, durable deletion journal, descriptor-relative physical removal, atomic source-pin/slot release, owner status, node CLI and collected-check release; local crash/reuse/expiry/GC tests | Broader runtime/fault matrix, automatic scheduling, journal retention and node replacement |
| Local preparation node | Private physical root identity/OS lock, durable placement intent, exact no-replace publication, independent concurrent slots, current authorization and file-ready acknowledgment; actual process-kill recovery and import-to-files CLI tests | Scheduler/daemon, automated volume provisioning, remote workers, fenced volume migration and cleanup scheduling |
| MCP adapter | Experimental stdio adapter with twenty scoped tools, pinned official SDK, two real client protocol revisions, exact proposals/queue requests and restart/revocation tests | Full host/runtime onboarding, complete two-mode publication and packaged installation |
| Git source export | Local native-pack CLI and bounded Rust full-DAG projection to self-contained Git SHA-1/SHA-256 bundle; isolated batch Git, exact mapping, verified original Git metadata/IDs, restored fsck and no-replace publication | Backup metadata, incremental projection, GitHub delivery |
| Live source export | Scoped registered-base reads with GC holds and authority/credential fences; streaming archive v1 and atomically verified pack v3; actual CLI restart/merge/origin roundtrip | Other retained proposals, all-ref export, full metadata backup, incremental transfer, longer jobs and cleanup |
| Git history import | Pinned self-contained SHA-1/SHA-256 bundle, all-parent native graph, replayed deltas, exact original metadata, atomic full-source pack v2 and resumable HTTP/CLI upload; scoped Linux/SHA-1 App download verified on the live synthetic root | Broader live histories, incremental imports, multi-ref cutover, automated cleanup, larger-repository profiling |
| Connected | Partial: real App import, isolated agent execution, accepted changes, branch/PR publication, exact head-check capture, signed live callbacks and durable replay | Complete installed-App source-to-main workflow with managed required checks, exact group/final-tree verification and operational acceptance |
| Standalone S2 | Partial: durable native admission/publication, scoped history/candidate diff and single-ChangeSet rebase through CLI/API without Git, managed offline checks, registered-source export, plus explicitly separate transport fixtures | General history stack rewriting, full lifecycle, cutover, full server backup/restore |
| Release and benchmarks | Not released or measured | Clean installation, artifacts, SBOM/provenance, comparison and operating cost |

## Local verification

macOS arm64, Rust 1.99.1, 2026-10-21:

```text
cargo test --workspace --locked --offline
100 tests passed without external services, including independent policy/reservation vectors, candidate parent/delta verification and the real-Git merge oracle.
113 PostgreSQL integration tests passed explicitly against local PostgreSQL 18.6: transactions 7, catalog 12, intake/admission 20, protected reads 9, materializer 10, access/commands 10, profiles/upgrade 2, uploads/upgrade 7, preparation/run ownership/upgrade 17, node recovery 7, service process/transport 12.
The native admission suite covers missing/stale/ambiguous/revoked evidence, separate roles/owners, concurrent publication, cancellation, repository boundaries, populated schema9 upgrade and retained graph roots. The CLI test kills the actual server before object catalog publication and after candidate commit, then retries the same request. It independently reads persisted merged content and both-parent ancestry.
Both database URL variables are required for the explicit ignored integration suites.
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
Passed.
cargo fmt --all
Applied before the checks above.
Earlier published CI evidence (Linux, macOS, PostgreSQL and gVisor; commit c086d3a):
https://github.com/ArtAndrew/TreeHarbor/actions/runs/39624242714
The node increment adds its real database suite to the required PostgreSQL CI job.
```

The separate `gVisor task supervision` CI job exercises the
[runtime supervisor](runtime-supervisor.md) on a real disposable Linux runtime.
It is not run by the ordinary local test command, and the macOS checks do not
provide sandbox evidence. The harness includes namespace teardown, a launcher
which exits before completion, guest PID limits, memory exhaustion and a dedicated
persistent disk capacity. These supervisor-only cases do not produce READY or
Validation receipts; the separate managed-run harness covers the service boundary.

The [local runtime controller](runtime-controller.md) now has a separate real-engine
fault harness in the same required job. It delays actual Engine traffic and kills
the Rust controller around create/start/remove, checks independent task volumes,
retains uncertain starts and refuses configuration drift. Local tests verify its
canonical profile/intent vectors, journal exclusion and invalid recovery records.
Linux runtime evidence comes from the required CI job, not macOS tests. The additional
managed-run harness uses actual owner CLI requests, native import and volume-backed
preparation. It covers independent same-path writers, owner-bound results, nonzero/OOM/
deadline/disk outcomes, cancellation/drain and real worker death around Engine RPCs.
Permission changes on the task directory cannot disable runtime cleanup. Managed
source sealing is described above; workspace deletion remains unfinished. Task
results cannot grant trusted Validation.

The real runtime run above passed isolation, rejected invalid bootstrap settings,
primary exit and descendant teardown, PID-1 signal/proc attacks, timeout after the
launcher exits, and external cancellation. Exhaustion at task budgets 4/16/64
observed exactly 4/16/64 live tasks including the primary, repeated after reaping;
attempts to raise the hard limit failed. Actual memory exhaustion stopped the
sandbox with an OOM observation. The 128 MiB workspace filled without changing
the separate neighboring volume. These are correctness observations for the
pinned test profile, not throughput measurements or complete node integration.

Test stores used for pure model tests are not a server implementation. Local
storage tests use actual files; they have not yet proved power-loss behavior on
every filesystem. No benchmark timing or customer adoption is claimed.

The catalog tests use real files and PostgreSQL, including simultaneous pin/GC,
duplicate hold tokens, deletion retries, a crash boundary between deletion and
database completion, and published-v1 schema upgrade. Native intake now commits a
ChangeSet version, lineage, graph pins, response and outbox atomically, and recovers
the same receipt after a worker process is killed. ChangeSet submission is now
exposed through local HTTP/CLI with explicit immutable blobs and operations.
Remote transport, automatic workspace cleanup, full application
failure injection, fenced restore and automatic maintenance remain release gates.

Protected local reads now resolve only requested object frontiers and retain opened
file descriptors across GC without holding a database transaction during content
verification. Tests include expired sessions, complete physical collection, generation
reuse, corrupt bytes, resource limits and selective reads without loading commit
parents. Authenticated workspace baseline reads now expose directory pages and verified file
bytes through the local CLI/HTTP service. Bulk node delivery and scheduling remain
absent; runtime isolation is provided by the separate managed-run boundary. See [source reads](source-reads.md) for the wire format,
read limits and the precise revocation boundary.

Native filesystem preparation now consumes these reads and returns a private tree
with a sibling baseline manifest. Sparse expansion copies a previously stopped
tree into a new candidate, preserves edits/deletions/untracked files and adds source
paths without modifying the old tree. Limits, symlink/case behavior and cancellation
are tested using actual files and PostgreSQL. See [manifest v1](workspace-manifest-v1.md).
The bounded baseline loader verifies an independently recorded exact manifest hash,
scope, snapshot and canonical profile, rejects unsafe private-file provenance and
malformed metadata, and preserves current agent files. Tests cover a new process,
the independent v1 bytes/hash and expansion of a reopened catalog-backed tree with
local edits/deletions/untracked files. Historical preparation counters are explicitly
unavailable after loading. This is a baseline recovery primitive, not a node daemon
or proof of execution readiness.
The caller must still prove runtime
quiescence, fence/persist the new generation and bind the result before READY;
none of those steps is implied by a materializer receipt.

[Preparation reservations](workspace-preparations.md) now persist the source,
node and slot identity before physical work, with scoped claims, current lease/
authorization checks and immutable completion observations. This new path records
file readiness with an empty runtime binding; it cannot start an agent through
the legacy running callback. Real PostgreSQL tests cover concurrent retry,
restart/reclaim, expiry during insertion, cross-node/tenant denial, revocation,
drain retention and populated-v6 upgrade. The [local node](local-node.md) now binds
these reservations to a private physical storage identity and exact local intent.
It publishes a synced tree with a placement-bound baseline receipt, then records
file readiness in PostgreSQL. Actual worker kills before publication, after
publication and after acknowledgment recover the same attempt/path; published
files retain their inode and local edits/deletions/untracked files survive reopen.
Concurrent workspaces, queued-IO cancellation, real lease renewal and renewal
blocked behind the completion transaction are exercised. The CLI/HTTP test runs
native import through file preparation and new-process reopening with Git absent.
That file-only test launches no runtime. The separate managed-run harness exercises
bounded volumes and actual runtime execution. Automatic scheduling, volume provisioning
and safe published-tree removal remain unimplemented.

Repository credentials and the [agent command library](agent-commands.md) now check
permission, principal kind, token expiry/revocation and current grants in the
transaction that accepts a write, including receipt replay. Tests exercise
revocation racing with a blocked write, expiry after workspace effects and before
commit, token rotation, scope/identity injection, owner-only reads, node observations,
authenticated ChangeSet acceptance and a populated v3-to-v4 upgrade. Role checks
do not prove that a sandbox ran or that a validation result is true. The local
HTTP/CLI adapter now uses this boundary and provides private credential-file
management plus trusted database administration. Real process tests cover a lost
mutation response followed by server kill/restart and exact receipt replay,
duplicate-server exclusion, stale sockets, revocation, malformed/chunked HTTP,
connection/header deadlines, schema mismatch, pool reconnection and transaction
rollback before pool reuse. See the [local guide](local-service.md).
MCP, remote TLS transport, per-tenant service admission and complete
product workflows remain absent. A Unix socket and private files do not isolate
untrusted code running as the server's OS user.

## Release gate ledger

- [x] Initial core, local store and native history contract tests.
- [ ] PostgreSQL acknowledged-change transactions and replay after process loss.
- [ ] S3 conditional immutable writes and catalog/GC race tests.
- [ ] API authorization, tenant separation, trust boundaries and resource limits.
- [ ] Workspaces, sparse expansion preserving edits, private Git state and drain.
- [ ] Two-agent overlap demo, conflict resolution, rebasing and exact validations.
- [ ] Connected path against real GitHub; required checks cannot be bypassed.
- [ ] Standalone native path with Git absent and host access disabled.
- [ ] Fenced migration between authority modes with one writer.
- [ ] Full-DAG GC, backup/restore and self-contained Git export drills.
- [ ] Contribution-rights process, third-party notices and required GitHub checks.
- [ ] Clean install/update/uninstall; checksummed release artifacts and provenance.
- [ ] Raw tuned-Git and analogue benchmark data, cold/warm and full costs.
- [ ] Pilot onboarding evidence and ten-team recruitment material.

Do not mark unchecked gates complete based on a mock, design paragraph or planned CI job.


## Native Git export increment — 2026-10-22

Added the optional Rust `git-bridge` and `treeharbor git-export --pack ...`.
The library projects complete native DAGs to self-contained SHA-1/SHA-256 bundles;
the CLI consumes completed local source packs. Seven bridge tests and one actual
CLI test cover independent roots, ordered multiple parents, exact binary/mode/link
content, raw path quoting, shared directories, a separately calculated Git object
vector, restored strict fsck, resource failures, killed process groups, concurrent
no-clobber publication and inherited hostile Git configuration. The exporter uses
one generated Git pack (formerly fast-import), without checkout or a process per file.

Local macOS arm64, Rust 1.99.1, Git 2.54.0 (Apple Git-157):
`cargo test --workspace --locked --offline` passed 112 ordinary tests;
`cargo clippy --workspace --all-targets --locked --offline -- -D warnings` passed.
Public format/limits/operations are in [git-export.md](git-export.md). This did
not include automated Git import or leased live-server export (both added later),
GitHub delivery, authority migration or full product backup. No performance
superiority, production readiness or complete mode release is claimed.


## Subtree operations increment — 2026-10-22

Canonical ChangeOperations v2 adds typed Directory before/after edges while all
leaf-only and existing object frames retain v1 bytes/IDs. The core computes a
bounded structural snapshot diff and applies file/directory transitions with all
predicates checked before writes. The candidate builder replays the new delta;
its merge profile is explicitly v2. Source graph upload and Git export accept
mixed-version graphs. Public leaf-only proposal HTTP v1 is unchanged.

Independent Python frame/hash vectors, a 49-pair exact-tree replay matrix,
stale-subtree and overlap rejection, kind/version failures, all budget boundaries,
unchanged-subtree reuse, candidate parent/delta checks and real Git mixed-history
restoration are covered. Real PostgreSQL tests retain both directory graphs during
GC, enforce upload-session membership and replay after reconnect; an old pending
merge-profile reservation must be cancelled/requeued rather than recomputed.
See [format and upgrade boundaries](subtree-operations-v2.md). Git bundle import
was added in the later increment below; agent-facing subtree uploads remain open.


Local verification for this increment (macOS arm64, Rust 1.99.1): 119 ordinary
workspace tests passed. The full PostgreSQL/transport suite passed 119 tests,
then the new old-profile upgrade test passed separately (120 total); the extended
actual CLI/HTTP crash/replay test also passed with a server-derived v2 directory
addition and durable full-graph reads. Strict workspace Clippy and fmt passed.
No runtime outcome is fabricated by the new tests; the existing transport fixture
is explicitly separate from actual task/check execution in required gVisor CI.

## Original Git metadata and exact projection

NativeCommit kind5/v2 adds an optional original Git OID and a typed reference to
the raw commit Blob. Existing v1 IDs remain unchanged; subtree kind4/v2 remains
compatible. Graph pins and read holds retain the raw bytes. Scoped uploads require
the raw child in the same session; they do not authenticate the claimed Git identity.

Export independently verifies original hash, full tree, ordered projected parents,
author/date/message and strict Git structure before publishing a bundle. It preserves
committer, signature and extension header bytes; signature validity is not checked.
New native descendants receive new IDs. A single bounded non-delta pack replaces
fast-import to preserve arbitrary headers. Linux/macOS tests compare actual Git
objects and restored histories for SHA-1/SHA-256; independent Python native vectors
and PostgreSQL retention/upload tests cover the format and reachability.

See [format and upgrade](git-origin-v2.md) and [export](git-export.md). This is the
representation/export prerequisite used by the Git bundle importer added below.
No Connected release, GitHub delivery, migration, performance result or complete
backup/restore is implied. Old readers must be upgraded before kind5/v2 writes.

Local verification (macOS arm64, Rust 1.99.1, Git 2.54.0): the full ordinary suite
passed 122 tests, followed by passing the expanded bridge and CLI suites with two
additional tests (124 total). All 122 real PostgreSQL/transport tests passed.
Strict workspace Clippy and formatting checks passed. Independent native vectors
regenerated identically. Actual runtime isolation remains covered by required
Linux gVisor CI, not by a local macOS container claim.


## Complete pinned Git history import

The isolated bridge now imports self-contained bundles without checkout or a
Git process per file. It verifies exact Git IDs, preserves every reachable
ordered parent and raw original commit, and replays each native delta against
the first parent. Import remains an optional interop boundary; it does not
publish native refs or authenticate claimed authors/reviews.

Full-source pack manifest v2 has an independent Python vector. Its whole output
is private, validated and synced before no-replace publication. Selected-directory
pack v1 bytes and fingerprints remain unchanged. Existing scoped source upload
journals accept either pack and retain their immutable retry identity.

Actual SHA-1/SHA-256 Git fixtures cover independent roots, merges, byte names,
file/directory transitions, binaries, executable bits and links; export after
input deletion restores every original commit ID and raw payload. Corrupt,
incremental, absent-tip, unsupported and budget inputs fail. Concurrent output
publication has exactly one winner. Actual CLI/PostgreSQL tests exercise partial
upload plus server loss, completed-receipt replay, source deletion and native
node preparation/reopen with no Git on PATH.

See [import format, limits and operations](git-import.md). Hard resource isolation,
GitHub delivery, network fetch, multi-ref migration and full backup/restore remain
open. Selected-object bounds do not limit Git's earlier unpacking of unrelated
bundle objects; external disk/memory/CPU quotas remain required.

Local verification (macOS arm64, Rust 1.99.1, Git 2.54.0): full ordinary suite
passed 129 tests; the final targeted suite passed with one additional branch-
selection case (130 total). All 124 real PostgreSQL/transport tests passed,
including both new full-history CLI scenarios. Workspace Clippy with warnings
as errors, formatting and unchanged v1 golden vectors passed. Actual Linux
runtime execution remains a separate required gVisor CI gate.

## Scoped live source export

The service now exports one registered native revision and its complete source
closure through authenticated, leased reads. Authorization/authority changes
reject subsequent batches and final publication. A source read hold prevents
GC retirement during construction; anonymous server scratch outlives neither its
request owner nor process. The client downloads to disk, verifies archive v1,
builds full native pack v3 and syncs a no-replace output. v1/v2 packs remain readable.
There is no Git dependency in this download path or PostgreSQL schema change.

Actual service/CLI tests kill and restart the server, remove original source
packs, export newly published two-parent commits, compare every native frame,
restore with real Git and reimport the downloaded pack. A separate imported-Git
case preserves raw original commit metadata. Database tests cover scoped membership,
wrong bound permission, epoch changes, revoked tokens, expired holds and GC
retention. Independent archive/manifest vectors and corruption, exact-closure,
no-clobber/race tests exercise the client. One deliberately fake Unix HTTP peer
tests interrupted/mismatched downloads and exact retry; it is not server-auth
evidence and is separate from actual server tests.

Local verification (macOS arm64, Rust 1.99.1): the full ordinary suite passed
133 tests, followed by four archive tests including one added typed-closure test
(134 ordinary tests total). All 127 explicitly enabled integration tests passed,
including the real PostgreSQL/server suites and the client fault-transport test.
Formatting and strict workspace Clippy passed. Required GitHub Linux/macOS,
PostgreSQL and actual gVisor checks still apply before merge.

See [format, access rules, resource bounds and cleanup](live-source-export.md).
This does not implement full metadata backup/restore, all-ref migration, export
of every retained proposal, automatic cleanup or incremental/long-running export.
No performance claim or complete mode/release claim is made.

## Scoped native history queries

Added `client history` and `/v1/history/read` for show, log, is-ancestor and
merge-bases. The history core orders complete ancestry children-before-parents,
using raw IDs to break ties; ordered parent lists remain unchanged. First-parent
display is explicit. All best bases, including criss-cross bases, are returned.
Missing data and exhausted budgets fail instead of becoming false/empty results.

The service reuses authenticated registered-base reads and graph holds, traverses
commit edges without loading source file blobs, closes all holds even when the
second root fails, and rechecks access before success. Response-size accounting
includes JSON escaping. Wire v1 has independent request/response vectors. No
native object format or schema migration changed; the service now directly uses
the existing workspace history crate.

Local verification (macOS arm64, Rust 1.99.1): 138 ordinary tests and all 128
explicit integration tests passed, as did formatting and strict workspace Clippy.
Actual PostgreSQL/CLI tests compare criss-cross bases and first-parent history
with Git, remove original inputs, restart the server and use a read-only credential.
They cover complete pagination, nonmember roots/targets/cursors, same-tenant other
repository denial, authority epoch changes, token revocation and hold cleanup.
The existing native publication scenario also reads newly landed merge history.
An independent DAG matrix checks complete membership and parent ordering for 64
generated graphs. Linux/macOS and actual gVisor remain required CI gates.

The initial query profile loads bounded complete ancestry on every page. There is
no persisted ancestry index or performance claim. General history stack rebase, complete lifecycle,
Connected GitHub, backup/restore and release requirements remain open.

## Durable single-ChangeSet rebase

Added owner-authorized start/status/cancel and `/v1/changes/rebase` preparation,
with CLI shortcuts. The core verifies the original proposal, merges exact snapshots,
then writes a new delta and single-parent commit against the pinned new base.
Schema 12 records immutable source/result lineage, retains the original AgentRun,
and atomically pins the new version and supersedes older pending candidates.
The protected branch is unchanged and old evidence cannot admit the new version.

Local verification (macOS arm64, Rust 1.99.1): 144 ordinary tests and 135 explicit
PostgreSQL/transport integration tests passed; formatting and strict workspace
Clippy passed. New tests include actual Git rebase as an independent oracle,
aggregate read/write budgets, immutable source/run retention, simultaneous version
submission versus rebase, revoked credentials/epochs, cancellation/expiry, GC
retention, populated schema-11 upgrade, and CLI recovery after server death at
object publication and after database commit. Actual CLI tests also export and
read the new revision with Git absent. Their CI outcomes are explicitly fixtures.

The required Linux gVisor harness now includes rebase during an actual running
check and fresh check/review before publishing the new version. It remains a
required CI gate, separate from local transport tests. See [wire format, limits,
retry and operational behavior](change-rebase.md). General history stack rewriting,
Connected GitHub, full lifecycle/restore and release/benchmark gates remain open.


## Scoped immutable review diffs

Added `/v1/review/diff` and `client diff` for exact accepted versions or registered
native revision pairs. The endpoint requires repository read permission, retains
both roots with atomic holds, checks current access/authority per batch and before
success, and closes all holds on ordinary failures. Results preserve original
run/base/version identity, byte paths, modes and empty directories. Text is bounded
separately from complete path enumeration; oversized escaped JSON fails explicitly
and can be recovered with smaller pages or metadata-only reads. No refs, reviews
or validation are written.

Local verification (macOS arm64, Rust 1.99.1): 147 ordinary tests and all 140
explicit PostgreSQL/materializer/node/service tests passed. Formatting and strict
Clippy passed. Independent stdlib framing/hash/unified-patch vector, real Git
changed-path comparison, text-patch application, actual server restart/removal of
original source packs, older-version reads after rebase/drain, scoped access,
revocation/epoch/lease fences, GC protection and response-budget recovery are
covered. The required Linux gVisor harness additionally reads actual immutable
agent proposals with reviewer credentials before approval. All required CI jobs
must pass on the exact head before merge. See [review diff](review-diff.md) for the
wire contract, limits and explicit distinction from integration-candidate review.

## Exact GitHub branch transport

The trusted Rust bridge now has a separate branch-publication transport. Native
conversion creates a process-local verified artifact; a bounded Linux worker
checks its bytes and updates only a generated service branch with an explicit
expected old Git commit. The App adapter requests Contents-write/Metadata-read
on one pinned repository, verifies current identity/scope/lifetime, reads before
and after one push, and preserves uncertain outcomes without blind retries.
Source access remains read-only. Failed token revocation is reported separately
from a verified branch observation, with the upstream expiry timestamp.

Tests cover scope/identity/lifetime, stale heads, failed observations and revocation.
Linux ignored tests in the required database job use actual Git smart HTTP with
synthetic credentials: concurrent writers, applied update with lost response,
redirect refusal, modified artifact, deadline and parent-SIGKILL cleanup. These
do not establish installed-App or real GitHub queue acceptance. The required five
checks must pass on the exact PR head before merge.

The CLI joins transport to durable owner authorization and persisted reports.
PR/check/queue operations and real installed-App evidence remain unfinished.
See [branch transport](github-publisher-transport.md).

## Durable publication intent and dispatch ledger

The coordinator now retains owner requests for exact ready projections, derives
branch identities per tenant/repository/ChangeSet, pins their full graphs and
accepts verified mappings only from the assigned HostPublish bridge. A fresh begin
commit issues one dispatch flag; replay returns its receipt without another flag.
Uncertain attempts cannot be reclaimed as permission to send again. Cancellation
after dispatch preserves the attempt; scoped observations can record a remote
effect after a projection or binding stops accepting new work. Main and check
authorization remain unchanged.

Schema 18 is additive. Tests cover populated upgrades, retention, foreign scope,
wrong report/mapping identity, concurrent claims, replay, revoked credentials,
version/epoch/cancellation/deadline fences and rollback after delayed receipt/outbox
writes. The actual Unix-socket CLI/service test kills the server before and after
begin commit, then verifies historical recovery without redispatch permission.
Its Git mapping comes from a real self-contained Git export; its upstream reports
are explicitly trusted fixtures, not installed-App evidence.

The trusted `github publish` CLI now connects these records to branch transport.
It binds a private journal to the exact intent, records mapping/attempt before
claim, and invokes the write adapter only for a fresh dispatch. Current eligibility
is checked before App token creation and before push. Replays use read-only branch
observation, including without Git/source packs. Reports are durable before service
submission, and terminal receipts require no App credentials. Unknown write-token
cleanup cannot be cleared by revoking a later read token.

Journal/guard tests and actual CLI/service recovery tests cover retained reports,
cancelled attempts, exact mappings and missing local/App files. The Linux transport
test additionally drops the actual CLI's begin response after commit, kills the
process, restarts the server and checks that a saved observation recovers without
another dispatch. Its host observation is explicitly a fixture. Full installed-App
publication, PR/check/queue, automatic reconciliation, cleanup and cutover remain
required. See [publication requests](github-publications.md).


## Signed GitHub event inbox

The separate `webhook-serve` command verifies HMAC-SHA256 over original raw bytes
before exposing typed identities. Owner-created event channels route a pinned
App/installation/repository to one tenant, binding and epoch. PostgreSQL retains
immutable raw content, normalized v1 facts, bounded delivery aliases and an outbox
record atomically. Duplicate delivery/content does not produce another logical
fact. Conflicting UUID reuse, missing/revoked bindings and exhausted retention
budgets fail explicitly. No event creates a check, approval or verified merge.

Additive schema23 preserves existing configuration without creating subscriptions.
The public command API creates/revokes channels and pages normalized facts; there
is no agent command for asserting that a webhook was verified. The receiver uses
one or two operator-configured secret files and a separate private Unix socket.
Its App signing key and repository write credentials are not required.

Local verification (macOS arm64, Rust1.99.1): 244 ordinary workspace tests,
247 explicit PostgreSQL/materializer/node/service tests, formatting and strict
all-target Clippy passed. This includes seven inbox tests and an actual receiver/CLI
process test that kills before/after commit and retries the original delivery.
All five required exact-head CI checks must pass before merge. No external dependency versions were added. See
[signed events](github-events.md) for configuration, wire examples and limits.

Automatic delivery reconciliation, retention/archiving, TLS installation,
installed-App callbacks and complete group/membership/check/final-tree proof remain
unfinished. Both complete product modes and all release gates remain required.
