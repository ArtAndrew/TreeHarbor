//! Local immutable objects. Durable metadata publication and GC live in the
//! metadata layer; storing a blob alone never acknowledges an agent change.

use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};
use treeharbor_core::{Error, FRAME_HEADER, MAX_PAYLOAD, Object, ObjectId, ObjectStore, Result};

mod managed;
pub use managed::{DurableObject, ManagedStore, PreparedObject};

/// An already opened immutable object, not an authorization token. On supported
/// Unix filesystems the descriptor retains its inode after catalog GC unlinks it.
/// Open under catalog protection; verify bytes outside the database transaction.
#[derive(Debug)]
pub struct OpenedObject {
    file: File,
    id: ObjectId,
    length: u64,
}
impl OpenedObject {
    pub fn length(&self) -> u64 {
        self.length
    }

    /// Blocking, bounded IO. The coordinator must run this in its bounded IO pool.
    pub fn read(self) -> Result<Object> {
        self.read_with_file().map(|(object, _)| object)
    }

    fn read_with_file(mut self) -> Result<(Object, File)> {
        let mut bytes = Vec::with_capacity(self.length as usize);
        (&mut self.file)
            .take(self.length + 1)
            .read_to_end(&mut bytes)
            .map_err(io_error)?;
        if bytes.len() as u64 != self.length {
            return Err(Error::Storage("opened object length changed".into()));
        }
        Ok((Object::decode_verified(self.id, &bytes)?, self.file))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TenantId(String);
impl TenantId {
    pub fn new(value: impl Into<String>) -> Result<Self> {
        let value = value.into();
        if value.is_empty()
            || value.len() > 64
            || !value
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            return Err(Error::InvalidObject("invalid tenant identifier"));
        }
        Ok(Self(value))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The root must belong to the service and must never be writable or mounted
/// inside agent runtimes. Filesystem identity isolation is an external boundary.
#[derive(Clone, Debug)]
pub struct LocalStore {
    objects: PathBuf,
    staging: PathBuf,
}

/// Immutable objects in an unpublished, single-writer temporary directory.
/// Each file is synced on write. The caller must seal the store before
/// publishing the directory. A failed write requires discarding the stage.
pub struct StagedStore {
    store: LocalStore,
}

impl StagedStore {
    pub fn open(stage: &tempfile::TempDir, tenant: &TenantId) -> Result<Self> {
        if fs::read_dir(stage.path())
            .map_err(io_error)?
            .next()
            .is_some()
        {
            return Err(Error::Storage("object stage must start empty".into()));
        }
        Ok(Self {
            store: LocalStore::open(stage.path(), tenant)?,
        })
    }

    /// Persist each shard's directory entries before the stage is published.
    pub fn seal(self) -> Result<()> {
        for shard in fs::read_dir(&self.store.objects).map_err(io_error)? {
            let shard = shard.map_err(io_error)?;
            if !shard.file_type().map_err(io_error)?.is_dir() {
                return Err(Error::Storage("invalid object stage shard".into()));
            }
            sync_directory(&shard.path())?;
        }
        sync_directory(&self.store.objects)
    }
}

impl ObjectStore for StagedStore {
    fn get(&self, id: ObjectId) -> Result<Object> {
        self.store.get(id)
    }

    fn put(&self, object: &Object) -> Result<ObjectId> {
        let bytes = object.encode()?;
        let id = ObjectId::hash_frame(&bytes);
        let path = self.store.path(id);
        let parent = path
            .parent()
            .ok_or(Error::Storage("object parent missing".into()))?;
        ensure_private_dir(parent)?;
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(path) {
            Ok(mut file) => {
                file.write_all(&bytes).map_err(io_error)?;
                file.sync_all().map_err(io_error)?;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                if self.store.get(id)?.encode()? != bytes {
                    return Err(Error::InvalidObject("existing object differs"));
                }
            }
            Err(e) => return Err(io_error(e)),
        }
        Ok(id)
    }
}

impl LocalStore {
    pub fn open(root: impl AsRef<Path>, tenant: &TenantId) -> Result<Self> {
        let root = root.as_ref();
        ensure_private_dir(root)?;
        let root = root.canonicalize().map_err(io_error)?;
        let objects = root.join("objects");
        ensure_private_dir(&objects)?;
        let objects = objects.join(tenant.as_str());
        ensure_private_dir(&objects)?;
        let staging = root.join("staging");
        ensure_private_dir(&staging)?;
        let staging = staging.join(tenant.as_str());
        ensure_private_dir(&staging)?;
        Ok(Self { objects, staging })
    }

    fn path(&self, id: ObjectId) -> PathBuf {
        let hex = id.hex();
        self.objects.join(&hex[..2]).join(&hex[2..])
    }

    pub fn contains(&self, id: ObjectId) -> Result<bool> {
        match self.get(id) {
            Ok(_) => Ok(true),
            Err(Error::MissingObject(_)) => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// Orphan staging files are intentionally retained on a hard crash. A
    /// future GC worker may remove them only after consulting upload leases.
    pub fn staging_directory(&self) -> &Path {
        &self.staging
    }
}

impl ObjectStore for LocalStore {
    fn get(&self, id: ObjectId) -> Result<Object> {
        self.open_object(id)?.read()
    }

    fn put(&self, object: &Object) -> Result<ObjectId> {
        let bytes = object.encode()?;
        let id = ObjectId::hash_frame(&bytes);
        self.write_verified_frame(id, &bytes)?;
        Ok(id)
    }
}

impl LocalStore {
    /// Open a verified local locator so callers can enforce their aggregate byte
    /// budget before decoding. This provides no repository authorization or pin.
    pub fn open_object(&self, id: ObjectId) -> Result<OpenedObject> {
        let path = self.path(id);
        let metadata = fs::symlink_metadata(&path).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                Error::MissingObject(id)
            } else {
                io_error(e)
            }
        })?;
        if !metadata.is_file() || metadata.file_type().is_symlink() {
            return Err(Error::Storage("object is not a regular file".into()));
        }
        let file = File::open(path).map_err(io_error)?;
        let metadata = file.metadata().map_err(io_error)?;
        if !metadata.is_file() {
            return Err(Error::Storage("opened object is not a regular file".into()));
        }
        if metadata.len() > (FRAME_HEADER + MAX_PAYLOAD) as u64 {
            return Err(Error::TooLarge);
        }
        Ok(OpenedObject {
            file,
            id,
            length: metadata.len(),
        })
    }
}

impl LocalStore {
    // Only callers that have canonicalized/hashed the bytes may use this path.
    fn write_verified_frame(&self, id: ObjectId, bytes: &[u8]) -> Result<()> {
        let tmp = self.stage_frame(id, bytes)?;
        tmp.as_file().sync_all().map_err(io_error)?;
        self.place_frame(id, bytes, tmp)?.sync()
    }

    fn stage_frame(&self, id: ObjectId, bytes: &[u8]) -> Result<tempfile::NamedTempFile> {
        let path = self.path(id);
        let parent = path
            .parent()
            .ok_or(Error::Storage("object parent missing".into()))?;
        ensure_private_dir(parent)?;
        let mut tmp = tempfile::NamedTempFile::new_in(&self.staging).map_err(io_error)?;
        tmp.write_all(bytes).map_err(io_error)?;
        Ok(tmp)
    }

    fn place_frame(
        &self,
        id: ObjectId,
        bytes: &[u8],
        tmp: tempfile::NamedTempFile,
    ) -> Result<PlacedFrame> {
        let mut path = self.path(id);
        let (file, created) = match tmp.persist_noclobber(&path) {
            Ok(file) => (file, true),
            Err(error) if error.error.kind() == std::io::ErrorKind::AlreadyExists => {
                // Never repair corruption by overwriting an immutable address.
                let (existing, file) = self.open_object(id)?.read_with_file()?;
                if existing.encode()? != bytes {
                    return Err(Error::InvalidObject("existing object differs"));
                }
                (file, false)
            }
            Err(error) => return Err(io_error(error.error)),
        };
        path.pop();
        Ok(PlacedFrame {
            file,
            parent: path,
            created,
        })
    }
}

struct PlacedFrame {
    file: File,
    parent: PathBuf,
    created: bool,
}

impl PlacedFrame {
    fn sync(self) -> Result<()> {
        if self.created {
            self.file.sync_all().map_err(io_error)?;
        }
        sync_directory(&self.parent)
    }
}

fn io_error(error: std::io::Error) -> Error {
    Error::Storage(error.to_string())
}
fn sync_directory(path: &Path) -> Result<()> {
    File::open(path)
        .map_err(io_error)?
        .sync_all()
        .map_err(io_error)
}
fn ensure_private_dir(path: &Path) -> Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    match builder.create(path) {
        Ok(()) => {
            sync_directory(path)?;
            if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
                sync_directory(parent)?;
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            let metadata = fs::symlink_metadata(path).map_err(io_error)?;
            if !metadata.is_dir() || metadata.file_type().is_symlink() {
                return Err(Error::Storage(
                    "storage directory is not a private directory".into(),
                ));
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if metadata.permissions().mode() & 0o077 != 0 {
                    return Err(Error::Storage(
                        "storage directory must have mode 0700".into(),
                    ));
                }
            }
        }
        Err(e) => return Err(io_error(e)),
    }
    Ok(())
}
