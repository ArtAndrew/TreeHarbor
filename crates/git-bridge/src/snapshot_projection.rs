//! Git tree identities for a snapshot and its edits. Only snapshot contents
//! enter the projection. A native commit's claimed Git origin is never an input.
use crate::{Error, HashAlgorithm, Result, origin, stream};
use std::collections::{BTreeMap, BTreeSet};
use treeharbor_core::{Object, ObjectId, ObjectStore};

type GitIds = BTreeMap<ObjectId, (u8, Vec<u8>)>;
pub struct SnapshotProjection {
    objects: GitIds,
    root: String,
    algorithm: HashAlgorithm,
}

impl SnapshotProjection {
    /// The early-workspace profile includes up to 16,384 filesystem entries.
    pub const MAX_OBJECTS: usize = 16_384 + 2;
    /// Includes canonical frames and directory records in addition to file bytes.
    pub const MAX_BYTES: usize = 160 << 20;

    pub fn new(
        store: &impl ObjectStore,
        snapshot: ObjectId,
        algorithm: HashAlgorithm,
    ) -> Result<Self> {
        let (root, objects) = project(store, snapshot, algorithm, &GitIds::new())?;
        Ok(Self {
            root,
            objects,
            algorithm,
        })
    }
    pub fn root(&self) -> &str {
        &self.root
    }
    /// Known immutable subtrees need no further reads. The changed path and
    /// replacement blobs come from the actual native result of prepare_change.
    pub fn edited_root(&self, store: &impl ObjectStore, snapshot: ObjectId) -> Result<String> {
        Ok(project(store, snapshot, self.algorithm, &self.objects)?.0)
    }
}

fn project(
    store: &impl ObjectStore,
    snapshot: ObjectId,
    algorithm: HashAlgorithm,
    known: &GitIds,
) -> Result<(String, GitIds)> {
    let mut ids = GitIds::new();
    let mut active = BTreeSet::new();
    let mut stack = vec![(snapshot, 3, false)];
    let mut bytes = 0;
    let mut edges = 0;
    while let Some((id, kind, finish)) = stack.pop() {
        if let Some((actual, _)) = ids.get(&id).or_else(|| known.get(&id)) {
            if *actual != kind {
                return Err(Error::InvalidProjection);
            }
            continue;
        }
        if !finish && !active.insert(id) {
            return Err(Error::InvalidProjection);
        }
        let (object, size) = stream::checked_object(store, id)?;
        if object.kind() != kind {
            return Err(Error::InvalidProjection);
        }
        if !finish {
            bytes += size;
            let children = object.references();
            edges += children.len();
            if bytes > SnapshotProjection::MAX_BYTES
                || active.len() + ids.len() > SnapshotProjection::MAX_OBJECTS
                || edges > 65_536
            {
                return Err(Error::Limit);
            }
            if !children.is_empty() {
                stack.push((id, kind, true));
                stack.extend(children.into_iter().map(|(id, k)| (id, k, false)));
                continue;
            }
        }
        let lookup = |id| {
            ids.get(&id)
                .or_else(|| known.get(&id))
                .map(|(_, oid)| oid.as_slice())
                .ok_or(Error::InvalidProjection)
        };
        let git = match object {
            Object::Blob(bytes) => origin::hash("blob", &bytes, algorithm)?,
            Object::Directory(dir) => {
                origin::hash("tree", &stream::tree_bytes(&dir, lookup)?, algorithm)?
            }
            Object::Snapshot { root } => lookup(root)?.to_vec(),
            _ => return Err(Error::InvalidProjection),
        };
        active.remove(&id);
        ids.insert(id, (kind, git));
    }
    let root = ids
        .get(&snapshot)
        .or_else(|| known.get(&snapshot))
        .ok_or(Error::InvalidProjection)?;
    Ok((origin::hex(&root.1), ids))
}
