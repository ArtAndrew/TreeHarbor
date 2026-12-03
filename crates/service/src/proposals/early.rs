//! A receipt binds both complete Git trees. Check the imported snapshot once
//! per base and reuse its immutable object identities for the other edit.
use super::*;
use std::{collections::VecDeque, sync::Mutex};
use treeharbor_core::{GitOid, RevisionRef};
use treeharbor_git_bridge::SnapshotProjection;

#[derive(PartialEq, Eq)]
struct Key {
    tenant: String,
    repository: Uuid,
    epoch: i64,
    native_tip: ObjectId,
    git: GitOid,
}

type Cached = Option<(Key, Arc<SnapshotProjection>)>;
#[derive(Clone, Default)]
pub(crate) struct Cache(Arc<Mutex<Cached>>);

fn projection_error(err: treeharbor_git_bridge::Error) -> Failure {
    match err {
        treeharbor_git_bridge::Error::Limit => fail(413, "early_snapshot_limit"),
        _ => fail(409, "early_git_tree_mismatch"),
    }
}

impl Cache {
    pub(super) async fn resolve(
        &self,
        db: &mut Metadata,
        store: &ManagedStore,
        auth: &Authorization,
        epoch: i64,
        read: &ProposalRead,
        permit: Permit,
    ) -> Result<Option<Arc<SnapshotProjection>>> {
        let Some(expected) = read.early_git_trees() else {
            return Ok(None);
        };
        let Ok(RevisionRef::Git(git)) = expected.git_revision.parse() else {
            return Err(fail(409, "early_git_tree_mismatch"));
        };
        let key = Key {
            tenant: auth.scope().tenant().to_owned(),
            repository: auth.scope().repository(),
            epoch,
            native_tip: read.root().id(),
            git,
        };
        let cached = self
            .0
            .lock()
            .map_err(|_| fail(500, "proposal_worker_failed"))?
            .as_ref()
            .filter(|(k, _)| k == &key)
            .map(|(_, v)| Arc::clone(v));
        let projection = if let Some(cached) = cached {
            cached
        } else {
            let projection = Arc::new(load(db, store, read, expected, permit).await?);
            if projection.root() != expected.base_tree {
                return Err(fail(409, "early_git_tree_mismatch"));
            }
            *self
                .0
                .lock()
                .map_err(|_| fail(500, "proposal_worker_failed"))? =
                Some((key, projection.clone()));
            projection
        };
        if projection.root() != expected.base_tree {
            return Err(fail(409, "early_git_tree_mismatch"));
        }
        Ok(Some(projection))
    }
}

async fn load(
    db: &mut Metadata,
    store: &ManagedStore,
    read: &ProposalRead,
    expected: &treeharbor_metadata::proposals::EarlyGitTrees,
    permit: Permit,
) -> Result<SnapshotProjection> {
    let commit = source(
        db,
        store,
        &ChangeSource::Proposal(read),
        read.root(),
        permit.clone(),
    )
    .await?;
    let Object::NativeCommit(value) = commit.object() else {
        return Err(fail(409, "early_git_tree_mismatch"));
    };
    let origin = value
        .git_origin
        .as_ref()
        .ok_or(fail(409, "early_git_tree_mismatch"))?;
    if value.snapshot != read.snapshot()
        || RevisionRef::Git(origin.oid).to_string() != expected.git_revision
    {
        return Err(fail(409, "early_git_tree_mismatch"));
    }
    let raw_batch = db
        .open_proposal_source_batch(
            read,
            store,
            &[child(&commit, origin.raw)?],
            (treeharbor_git_bridge::early::MAX_PROOF_BYTES + treeharbor_core::FRAME_HEADER) as u64,
        )
        .await
        .map_err(meta)?;
    let raw = verify(raw_batch, permit.clone()).await?;
    let Object::Blob(body) = raw.object() else {
        return Err(fail(409, "early_git_tree_mismatch"));
    };
    let (algorithm, root) = treeharbor_git_bridge::early::commit_tree(&expected.git_revision, body)
        .map_err(projection_error)?;
    if root != expected.base_tree {
        return Err(fail(409, "early_git_tree_mismatch"));
    }
    let snapshot_id = read.snapshot();
    let mut queue = VecDeque::from([child(&commit, snapshot_id)?]);
    let mut seen = BTreeSet::from([snapshot_id]);
    let scratch = Scratch::bounded(
        SnapshotProjection::MAX_OBJECTS,
        SnapshotProjection::MAX_BYTES,
    );
    let mut edges = 0usize;
    while !queue.is_empty() {
        let nodes: Vec<_> = queue.drain(..queue.len().min(128)).collect();
        let mut groups = vec![nodes];
        while let Some(mut group) = groups.pop() {
            let batch = match db
                .open_proposal_source_batch(
                    read,
                    store,
                    &group,
                    treeharbor_metadata::reads::MAX_READ_BYTES,
                )
                .await
            {
                Ok(batch) => batch,
                Err(treeharbor_metadata::Error::ReadLimit) if group.len() > 1 => {
                    let rest = group.split_off(group.len() / 2);
                    groups.push(rest);
                    groups.push(group);
                    continue;
                }
                Err(error) => return Err(meta(error)),
            };
            let hold = permit.clone();
            let objects = tokio::task::spawn_blocking(move || {
                let _hold = hold;
                batch.read()
            })
            .await
            .map_err(|_| fail(500, "proposal_worker_failed"))?
            .map_err(meta)?;
            for object in objects {
                for node in object.children() {
                    edges += 1;
                    if edges > 65_536 {
                        return Err(fail(413, "early_snapshot_limit"));
                    }
                    if seen.insert(node.id()) {
                        if seen.len() > SnapshotProjection::MAX_OBJECTS {
                            return Err(fail(413, "early_snapshot_limit"));
                        }
                        queue.push_back(node);
                    }
                }
                scratch.load(object).map_err(core)?;
            }
        }
    }
    tokio::task::spawn_blocking(move || {
        let _hold = permit;
        SnapshotProjection::new(&scratch, snapshot_id, algorithm).map_err(projection_error)
    })
    .await
    .map_err(|_| fail(500, "proposal_worker_failed"))?
}

pub(super) fn edited(
    projection: &SnapshotProjection,
    scratch: &Scratch,
    snapshot: ObjectId,
) -> Result<(String, String)> {
    let result = projection
        .edited_root(scratch, snapshot)
        .map_err(projection_error)?;
    Ok((projection.root().to_owned(), result))
}
