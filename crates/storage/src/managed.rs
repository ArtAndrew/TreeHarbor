use crate::{LocalStore, OpenedObject, TenantId, ensure_private_dir, io_error, sync_directory};
use std::{
    collections::{BTreeMap, btree_map::Entry},
    fs,
    path::{Path, PathBuf},
};
use treeharbor_core::{Error, GitOid, Object, ObjectId, Result};

/// Encode once before reservation/upload. The frame and its descriptors cannot
/// be independently mutated, so publication metadata is derived from the bytes.
pub struct PreparedObject {
    bytes: Vec<u8>,
    id: ObjectId,
    kind: u8,
    references: Vec<(ObjectId, u8)>,
    snapshot: Option<ObjectId>,
    git_origin: Option<GitOid>,
}
impl PreparedObject {
    pub fn new(object: &Object) -> Result<Self> {
        let bytes = object.encode()?;
        Ok(Self {
            id: ObjectId::hash_frame(&bytes),
            kind: object.kind(),
            references: object.references(),
            snapshot: match &object {
                Object::NativeCommit(commit) => Some(commit.snapshot),
                _ => None,
            },
            git_origin: match object {
                Object::NativeCommit(commit) => commit.git_origin.as_ref().map(|o| o.oid),
                _ => None,
            },
            bytes,
        })
    }
    /// Verify the complete client-supplied frame before reserving any catalog state.
    pub fn from_frame(id: ObjectId, bytes: Vec<u8>) -> Result<Self> {
        let object = Object::decode_verified(id, &bytes)?;
        Ok(Self {
            id,
            kind: object.kind(),
            references: object.references(),
            snapshot: match &object {
                Object::NativeCommit(commit) => Some(commit.snapshot),
                _ => None,
            },
            git_origin: match &object {
                Object::NativeCommit(commit) => commit.git_origin.as_ref().map(|o| o.oid),
                _ => None,
            },
            bytes,
        })
    }
    pub fn references(&self) -> &[(ObjectId, u8)] {
        &self.references
    }
    pub fn commit_snapshot(&self) -> Option<ObjectId> {
        self.snapshot
    }
    /// Claimed identity decoded from the verified frame, not a remote attestation.
    pub fn commit_git_origin(&self) -> Option<GitOid> {
        self.git_origin
    }
    pub fn id(&self) -> ObjectId {
        self.id
    }
    pub fn kind(&self) -> u8 {
        self.kind
    }
    pub fn length(&self) -> usize {
        self.bytes.len()
    }
}

/// Minted only after local no-clobber write and fsync. This proves an upload to
/// this configured backend, not a metadata pin or accepted agent ChangeSet.
#[derive(Debug)]
pub struct DurableObject {
    tenant: String,
    backend: String,
    generation: i64,
    id: ObjectId,
    kind: u8,
    length: i64,
    references: Vec<(ObjectId, u8)>,
}
impl DurableObject {
    pub fn tenant(&self) -> &str {
        &self.tenant
    }
    pub fn backend(&self) -> &str {
        &self.backend
    }
    pub fn generation(&self) -> i64 {
        self.generation
    }
    pub fn id(&self) -> ObjectId {
        self.id
    }
    pub fn kind(&self) -> u8 {
        self.kind
    }
    pub fn length(&self) -> i64 {
        self.length
    }
    pub fn references(&self) -> &[(ObjectId, u8)] {
        &self.references
    }
}

/// A configured service-owned backend. Backend labels must be unique and stable
/// in a deployment; do not remap an existing label to a different storage root.
/// Agents must never receive filesystem access to this directory.
#[derive(Clone, Debug)]
pub struct ManagedStore {
    root: PathBuf,
    tenant: TenantId,
    backend: String,
}
impl ManagedStore {
    pub fn open(root: impl AsRef<Path>, tenant: TenantId, backend: &str) -> Result<Self> {
        TenantId::new(backend)?;
        ensure_private_dir(root.as_ref())?;
        let root = root
            .as_ref()
            .canonicalize()
            .map_err(io_error)?
            .join("managed-v1");
        ensure_private_dir(&root)?;
        Ok(Self {
            root,
            tenant,
            backend: backend.into(),
        })
    }
    pub fn tenant(&self) -> &str {
        self.tenant.as_str()
    }
    pub fn backend(&self) -> &str {
        &self.backend
    }
    fn directory(&self, generation: i64) -> Result<PathBuf> {
        if generation <= 0 {
            return Err(Error::InvalidObject("storage generation must be positive"));
        }
        Ok(self.root.join(generation.to_string()))
    }
    pub fn put(&self, generation: i64, object: &PreparedObject) -> Result<DurableObject> {
        let store = LocalStore::open(self.directory(generation)?, &self.tenant)?;
        store.write_verified_frame(object.id, &object.bytes)?;
        Ok(self.receipt(generation, object))
    }

    /// The caller holds an exclusive, verified ext4 mount and its writeback
    /// error cursor from before staging. All data and names must be on that
    /// filesystem. Only a successful second syncfs can mint receipts.
    #[cfg(target_os = "linux")]
    pub fn put_batch_on_volume(
        &self,
        items: &[(i64, &PreparedObject)],
        volume: &fs::File,
    ) -> Result<Vec<DurableObject>> {
        use std::os::unix::fs::MetadataExt;
        if !(1..=128).contains(&items.len()) {
            return Err(Error::InvalidObject("source volume batch size"));
        }
        let device = volume.metadata().map_err(io_error)?.dev();
        let check_device = |metadata: std::io::Result<std::fs::Metadata>| -> Result<()> {
            if metadata.map_err(io_error)?.dev() != device {
                return Err(Error::Storage(
                    "source path left the dedicated volume".into(),
                ));
            }
            Ok(())
        };
        let mut stores = BTreeMap::new();
        let mut staged = Vec::with_capacity(items.len());
        for &(generation, object) in items {
            let store = match stores.entry(generation) {
                Entry::Occupied(entry) => entry.into_mut(),
                Entry::Vacant(entry) => {
                    entry.insert(LocalStore::open(self.directory(generation)?, &self.tenant)?)
                }
            };
            let tmp = store.stage_frame(object.id, &object.bytes)?;
            check_device(tmp.as_file().metadata())?;
            staged.push(tmp);
        }
        // After this fence even a crash partway through placement can leave
        // only fully written bytes at a canonical digest.
        rustix::fs::syncfs(volume).map_err(|error| io_error(error.into()))?;
        for (&(generation, object), tmp) in items.iter().zip(staged) {
            let frame = stores[&generation].place_frame(object.id, &object.bytes, tmp)?;
            check_device(frame.file.metadata())?;
            check_device(fs::metadata(frame.parent))?;
        }
        rustix::fs::syncfs(volume).map_err(|error| io_error(error.into()))?;
        Ok(items
            .iter()
            .map(|&(generation, object)| self.receipt(generation, object))
            .collect())
    }

    fn receipt(&self, generation: i64, object: &PreparedObject) -> DurableObject {
        DurableObject {
            tenant: self.tenant().into(),
            backend: self.backend.clone(),
            generation,
            id: object.id,
            kind: object.kind,
            length: object.length() as i64,
            references: object.references.clone(),
        }
    }
    pub fn get(&self, generation: i64, id: ObjectId) -> Result<Object> {
        self.open_object(generation, id)?.read()
    }
    /// Internal read primitive: caller holds catalog protection until this returns.
    pub fn open_object(&self, generation: i64, id: ObjectId) -> Result<OpenedObject> {
        self.open_generation(generation, id)?.open_object(id)
    }
    /// Reuse the validated local path for each generation within one protected
    /// catalog read. The caller bounds the batch and retains catalog protection.
    /// Each returned descriptor still addresses and verifies its own object.
    pub fn open_objects(
        &self,
        objects: impl IntoIterator<Item = (i64, ObjectId)>,
    ) -> Result<Vec<OpenedObject>> {
        let mut generations = BTreeMap::new();
        objects
            .into_iter()
            .map(|(generation, id)| {
                let store = match generations.entry(generation) {
                    Entry::Occupied(entry) => entry.into_mut(),
                    Entry::Vacant(entry) => entry.insert(self.open_generation(generation, id)?),
                };
                store.open_object(id)
            })
            .collect()
    }
    fn open_generation(&self, generation: i64, id: ObjectId) -> Result<LocalStore> {
        let directory = self.directory(generation)?;
        match fs::symlink_metadata(&directory) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Err(Error::MissingObject(id));
            }
            Err(error) => return Err(io_error(error)),
            Ok(_) => (),
        }
        LocalStore::open(directory, &self.tenant)
    }
    /// Internal maintenance primitive. The catalog orchestrator must commit
    /// RETIRING before invoking it. Never expose it as an agent API.
    /// The generation-qualified location prevents an old GC retry deleting a
    /// newer upload with the same logical digest.
    pub fn remove_retired_generation(&self, generation: i64, id: ObjectId) -> Result<()> {
        let directory = self.directory(generation)?;
        match fs::symlink_metadata(&directory) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(io_error(error)),
            Ok(_) => (),
        }
        let store = LocalStore::open(directory, &self.tenant)?;
        let path = store.path(id);
        match fs::symlink_metadata(&path) {
            Ok(meta) if !meta.is_file() || meta.file_type().is_symlink() => {
                return Err(Error::Storage("refusing nonregular GC target".into()));
            }
            Ok(_) => (),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(io_error(error)),
        }
        match fs::remove_file(&path) {
            Ok(()) => (),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
            Err(error) => return Err(io_error(error)),
        }
        sync_directory(
            path.parent()
                .ok_or(Error::InvalidObject("object directory"))?,
        )
    }
}
