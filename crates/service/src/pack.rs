//! Durable source spools for selected files, Git history, and native history.
//! Capturing files is not an atomic snapshot of a tree with concurrent writers.
use crate::files;
use rustix::fs::{self as unixfs, AtFlags, Dir, FileType, Mode, OFlags, Stat};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsStr,
    fs::{self, File},
    io::Read,
    os::unix::{
        ffi::OsStrExt,
        fs::{DirBuilderExt, PermissionsExt},
    },
    path::{Path, PathBuf},
    time::Instant,
};
use treeharbor_core::{
    Changes, Commit, Directory, Entry, EntryMode, EntryRef, MAX_PAYLOAD, Name, Object, ObjectId,
    ObjectStore, RepoPath, SourceProfile,
};
use treeharbor_git_bridge::WorkspacePackScope;
use treeharbor_storage::{LocalStore, StagedStore, TenantId};

pub(crate) mod archive_branches;
mod frames;
pub(crate) mod git_export;
pub(crate) use frames::PackStore;

pub const MAX_MANIFEST: usize = 128 * 1024 * 1024;
const MAX_PACK_OBJECTS: u64 = 1_000_000;
const MAX_PACK_BYTES: u64 = 64 * 1024 * 1024 * 1024;
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("source or spool filesystem operation failed")]
    Io(#[from] std::io::Error),
    #[error("source object is invalid: {0}")]
    Object(#[from] treeharbor_core::Error),
    #[error("source/spool resource limit exceeded")]
    Limit,
    #[error("source changed during capture; stop writers and create a new pack")]
    Changed,
    #[error(
        "unsupported source entry or unsafe link; select regular files/directories and relative links"
    )]
    Unsupported,
    #[error("invalid or incomplete source pack")]
    Invalid,
    #[error("pack output must be a new path outside the source, in a private directory")]
    Output,
    #[error("Git history import failed: {0}")]
    Git(#[from] treeharbor_git_bridge::Error),
}
pub type Result<T> = std::result::Result<T, Error>;
#[derive(Clone, Copy)]
pub struct Limits {
    pub objects: u64,
    pub bytes: u64,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            objects: 100_000,
            bytes: 4 * 1024 * 1024 * 1024,
        }
    }
}
impl Limits {
    fn check(self) -> Result<Self> {
        if !(1..=MAX_PACK_OBJECTS).contains(&self.objects)
            || !(22..=MAX_PACK_BYTES).contains(&self.bytes)
        {
            return Err(Error::Limit);
        }
        Ok(self)
    }
}
pub struct Capture<'a> {
    pub directory: &'a Path,
    pub output: &'a Path,
    pub paths: Vec<RepoPath>,
    pub author_name: String,
    pub author_email: String,
    pub message: String,
    pub timestamp_seconds: i64,
    pub limits: Limits,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    version: u8,
    commit: String,
    snapshot: String,
    selection_hex: Vec<String>,
    objects: Vec<String>,
    encoded_bytes: u64,
    filesystem_entries: u64,
}
/// Full history of one Git (v2) or native (v3) commit, not all repository refs.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FullManifest {
    version: u8,
    selection: String,
    source_revision: String,
    commit: String,
    snapshot: String,
    objects: Vec<String>,
    encoded_bytes: u64,
    filesystem_entries: u64,
}
/// Validated complete graph. Source inputs are no longer consulted by upload.
pub struct Pack {
    pub(crate) directory: PathBuf,
    pub(crate) commit: ObjectId,
    pub(crate) snapshot: ObjectId,
    pub(crate) ids: Vec<ObjectId>,
    pub(crate) bytes: u64,
    pub(crate) fingerprint: ObjectId,
    pub(crate) entries: u64,
    store: PackStore,
}
impl Pack {
    pub(crate) fn store(&self) -> &PackStore {
        &self.store
    }
    pub fn commit(&self) -> ObjectId {
        self.commit
    }
    pub fn snapshot(&self) -> ObjectId {
        self.snapshot
    }
    pub fn object_count(&self) -> usize {
        self.ids.len()
    }
    pub fn encoded_bytes(&self) -> u64 {
        self.bytes
    }
    pub fn filesystem_entries(&self) -> u64 {
        self.entries
    }
    pub fn frame(&self, id: ObjectId) -> Result<Vec<u8>> {
        Ok(self.store.get(id)?.encode()?)
    }
    pub(crate) fn into_frames(self) -> (Vec<ObjectId>, PackStore) {
        (self.ids, self.store)
    }
    /// Validate every frame and exact reachable membership before transmitting
    /// source bytes. An edited list cannot smuggle unrelated local objects.
    pub fn open(directory: &Path) -> Result<Self> {
        let directory = files::private_directory(directory).map_err(|_| Error::Output)?;
        Self::open_private(
            directory,
            Limits {
                objects: MAX_PACK_OBJECTS,
                bytes: MAX_PACK_BYTES,
            },
            None,
        )
    }

    fn open_private(directory: PathBuf, limits: Limits, deadline: Option<Instant>) -> Result<Self> {
        let raw = files::read_private(&directory.join("manifest.json"), MAX_MANIFEST)
            .map_err(|_| Error::Invalid)?;
        let value: serde_json::Value = serde_json::from_slice(&raw).map_err(|_| Error::Invalid)?;
        let (manifest, source) = match value["version"].as_u64() {
            Some(1) => {
                let manifest: Manifest =
                    serde_json::from_slice(&raw).map_err(|_| Error::Invalid)?;
                let paths = manifest
                    .selection_hex
                    .iter()
                    .map(|s| decode_path(s))
                    .collect::<Result<Vec<_>>>()?;
                let profile = SourceProfile::sparse(paths)?;
                if profile
                    .paths()
                    .unwrap_or_default()
                    .iter()
                    .map(|p| hex(p.as_bytes()))
                    .collect::<Vec<_>>()
                    != manifest.selection_hex
                {
                    return Err(Error::Invalid);
                }
                (manifest, None)
            }
            Some(version @ 2..=4) => {
                let full: FullManifest =
                    serde_json::from_slice(&raw).map_err(|_| Error::Invalid)?;
                if full.selection != "full" {
                    return Err(Error::Invalid);
                }
                let revision: treeharbor_core::RevisionRef = full.source_revision.parse()?;
                if revision.to_string() != full.source_revision {
                    return Err(Error::Invalid);
                }
                let source = match (version, revision) {
                    (2 | 4, treeharbor_core::RevisionRef::Git(oid)) => Some(oid),
                    (3, treeharbor_core::RevisionRef::Native(id))
                        if id.to_string() == full.commit =>
                    {
                        None
                    }
                    _ => return Err(Error::Invalid),
                };
                (
                    Manifest {
                        version: version as u8,
                        commit: full.commit,
                        snapshot: full.snapshot,
                        selection_hex: vec![],
                        objects: full.objects,
                        encoded_bytes: full.encoded_bytes,
                        filesystem_entries: full.filesystem_entries,
                    },
                    source,
                )
            }
            _ => return Err(Error::Invalid),
        };
        if manifest.objects.is_empty()
            || manifest.objects.len() as u64 > MAX_PACK_OBJECTS
            || manifest.filesystem_entries > 1_000_000
        {
            return Err(Error::Invalid);
        }
        if manifest.objects.len() as u64 > limits.objects || manifest.encoded_bytes > limits.bytes {
            return Err(Error::Limit);
        }
        let commit: ObjectId = manifest.commit.parse()?;
        let snapshot: ObjectId = manifest.snapshot.parse()?;
        let ids = manifest
            .objects
            .into_iter()
            .map(|value| value.parse())
            .collect::<treeharbor_core::Result<Vec<ObjectId>>>()?;
        let store = if manifest.version == 4 {
            PackStore::packed(&directory, &ids, manifest.encoded_bytes, deadline)?
        } else {
            PackStore::loose(LocalStore::open(
                &directory,
                &TenantId::new("native-pack")?,
            )?)
        };
        let mut descriptors = BTreeMap::new();
        let mut bytes = 0u64;
        let mut edge_count = 0usize;
        for &id in &ids {
            if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
                return Err(Error::Limit);
            }
            if descriptors.contains_key(&id) {
                return Err(Error::Invalid);
            }
            let object = store.read_limited(id, limits.bytes - bytes)?;
            let references = object.references();
            edge_count = edge_count
                .checked_add(references.len())
                .ok_or(Error::Limit)?;
            if edge_count > 2_000_000 {
                return Err(Error::Limit);
            }
            for (child, kind) in &references {
                if descriptors.get(child).map(|(k, _)| k) != Some(kind) {
                    return Err(Error::Invalid);
                }
            }
            bytes = bytes
                .checked_add(object.encode()?.len() as u64)
                .ok_or(Error::Limit)?;
            if bytes > limits.bytes {
                return Err(Error::Limit);
            }
            descriptors.insert(id, (object.kind(), references));
        }
        if ids.last() != Some(&commit) || bytes != manifest.encoded_bytes {
            return Err(Error::Invalid);
        }
        let Object::NativeCommit(c) = store.get(commit)? else {
            return Err(Error::Invalid);
        };
        if c.snapshot != snapshot
            || source.is_some_and(|oid| c.git_origin.as_ref().map(|o| o.oid) != Some(oid))
        {
            return Err(Error::Invalid);
        }
        let mut reachable = BTreeSet::new();
        let mut pending = vec![commit];
        while let Some(id) = pending.pop() {
            if reachable.insert(id) {
                pending.extend(
                    descriptors
                        .get(&id)
                        .ok_or(Error::Invalid)?
                        .1
                        .iter()
                        .map(|(child, _)| *child),
                );
            }
        }
        if reachable.len() != ids.len() {
            return Err(Error::Invalid);
        }
        // Fingerprint is a client-spool identity, not a native source-object ID.
        let mut frame = format!("treeharbor-source-pack\0v{}\0", manifest.version).into_bytes();
        frame.extend_from_slice(&raw);
        Ok(Self {
            directory,
            commit,
            snapshot,
            ids,
            bytes,
            fingerprint: ObjectId::hash_frame(&frame),
            entries: manifest.filesystem_entries,
            store,
        })
    }
}
pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn decode_path(value: &str) -> Result<RepoPath> {
    if value.len() > 8192
        || !value.len().is_multiple_of(2)
        || !value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(Error::Invalid);
    }
    let bytes = (0..value.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&value[i..i + 2], 16).map_err(|_| Error::Invalid))
        .collect::<Result<Vec<_>>>()?;
    Ok(RepoPath::new(bytes)?)
}
fn unix<T>(result: rustix::io::Result<T>) -> Result<T> {
    result.map_err(|e| Error::Io(e.into()))
}
fn stable(a: &Stat, b: &Stat) -> bool {
    a.st_dev == b.st_dev
        && a.st_ino == b.st_ino
        && a.st_mode == b.st_mode
        && a.st_nlink == b.st_nlink
        && a.st_size == b.st_size
        && a.st_mtime == b.st_mtime
        && a.st_mtime_nsec == b.st_mtime_nsec
        && a.st_ctime == b.st_ctime
        && a.st_ctime_nsec == b.st_ctime_nsec
}
fn unchanged(a: &Stat, b: &Stat) -> Result<()> {
    if !stable(a, b) {
        Err(Error::Changed)
    } else {
        Ok(())
    }
}
fn confirm_root(fd: &File, path: &Path, before: &Stat) -> Result<()> {
    unchanged(before, &unix(unixfs::fstat(fd))?)?;
    unchanged(
        before,
        &unix(unixfs::statat(unixfs::CWD, path, AtFlags::SYMLINK_NOFOLLOW))?,
    )
}
fn flags(directory: bool) -> OFlags {
    let mut f = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK;
    if directory {
        f |= OFlags::DIRECTORY;
    }
    f
}
#[derive(Default)]
struct Selection {
    whole: bool,
    children: BTreeMap<Vec<u8>, Selection>,
}
impl Selection {
    fn add(&mut self, path: &RepoPath) {
        let mut node = self;
        for name in path.components() {
            node = node.children.entry(name.to_vec()).or_default();
        }
        node.whole = true;
    }
}
struct Builder {
    store: LocalStore,
    limits: Limits,
    ids: Vec<ObjectId>,
    seen: BTreeSet<ObjectId>,
    encoded: u64,
    source: u64,
    entries: u64,
    path_bytes: u64,
}
impl Builder {
    fn create(parent: &Path, output: &Path, limits: Limits) -> Result<Self> {
        fs::DirBuilder::new().mode(0o700).create(output)?;
        File::open(parent)?.sync_all()?;
        let store = LocalStore::open(output, &TenantId::new("native-pack")?)?;
        Ok(Self {
            store,
            limits,
            ids: Vec::new(),
            seen: BTreeSet::new(),
            encoded: 0,
            source: 0,
            entries: 0,
            path_bytes: 0,
        })
    }

    fn put(&mut self, object: Object) -> Result<ObjectId> {
        let frame = object.encode()?;
        let id = ObjectId::hash_frame(&frame);
        if self.seen.contains(&id) {
            return Ok(id);
        }
        if self.ids.len() as u64 >= self.limits.objects
            || frame.len() as u64 > self.limits.bytes - self.encoded
        {
            return Err(Error::Limit);
        }
        self.store.put(&object)?;
        self.encoded += frame.len() as u64;
        self.seen.insert(id);
        self.ids.push(id);
        Ok(id)
    }

    fn initial_commit(
        &mut self,
        root: ObjectId,
        author_name: String,
        author_email: String,
        message: String,
        timestamp_seconds: i64,
    ) -> Result<(ObjectId, ObjectId)> {
        let snapshot = self.put(Object::Snapshot { root })?;
        let changes = self.put(Object::ChangeOperations(Changes::new(vec![])?))?;
        let commit = self.put(Object::NativeCommit(Commit {
            git_origin: None,
            parents: vec![],
            snapshot,
            changes,
            author_name,
            author_email,
            timestamp_seconds,
            timezone_minutes: 0,
            message,
        }))?;
        Ok((commit, snapshot))
    }

    fn directory(&mut self, fd: &File, path: &[u8], selection: &Selection) -> Result<ObjectId> {
        let before = unix(unixfs::fstat(fd))?;
        let names = if selection.whole {
            let mut names = BTreeSet::new();
            for entry in unix(Dir::read_from(fd))? {
                let entry = unix(entry)?;
                let name = entry.file_name().to_bytes();
                if name == b"." || name == b".." {
                    continue;
                }
                Name::new(name.to_vec())?;
                if names.len() >= treeharbor_core::MAX_ENTRIES {
                    return Err(Error::Limit);
                }
                if !names.insert(name.to_vec()) {
                    return Err(Error::Changed);
                }
            }
            names
        } else {
            selection.children.keys().cloned().collect()
        };
        let mut entries = Vec::new();
        for name in names {
            let mut child_path = path.to_vec();
            if !child_path.is_empty() {
                child_path.push(b'/');
            }
            child_path.extend_from_slice(&name);
            let checked = RepoPath::new(child_path)?;
            self.entries += 1;
            self.path_bytes += checked.as_bytes().len() as u64;
            if self.entries > 1_000_000 || self.path_bytes > 64 * 1024 * 1024 {
                return Err(Error::Limit);
            }
            let whole = Selection {
                whole: true,
                children: BTreeMap::new(),
            };
            let child_selection = if selection.whole {
                &whole
            } else {
                selection.children.get(&name).ok_or(Error::Invalid)?
            };
            let name_os = OsStr::from_bytes(&name);
            let stat = unix(unixfs::statat(fd, name_os, AtFlags::SYMLINK_NOFOLLOW))?;
            let kind = FileType::from_raw_mode(stat.st_mode);
            let value = if kind == FileType::Directory {
                let child = File::from(unix(unixfs::openat(
                    fd,
                    name_os,
                    flags(true),
                    Mode::empty(),
                ))?);
                unchanged(&stat, &unix(unixfs::fstat(&child))?)?;
                let target = self.directory(&child, checked.as_bytes(), child_selection)?;
                unchanged(
                    &stat,
                    &unix(unixfs::statat(fd, name_os, AtFlags::SYMLINK_NOFOLLOW))?,
                )?;
                EntryRef {
                    mode: EntryMode::Directory,
                    target,
                }
            } else if !child_selection.whole {
                return Err(Error::Unsupported);
            } else if kind == FileType::RegularFile {
                if stat.st_size < 0
                    || stat.st_size as u64 > MAX_PAYLOAD as u64
                    || stat.st_size as u64 > self.limits.bytes - self.source
                {
                    return Err(Error::Limit);
                }
                let child = File::from(unix(unixfs::openat(
                    fd,
                    name_os,
                    flags(false),
                    Mode::empty(),
                ))?);
                unchanged(&stat, &unix(unixfs::fstat(&child))?)?;
                let mut bytes = Vec::new();
                (&child)
                    .take(MAX_PAYLOAD as u64 + 1)
                    .read_to_end(&mut bytes)?;
                if bytes.len() > MAX_PAYLOAD {
                    return Err(Error::Limit);
                }
                unchanged(&stat, &unix(unixfs::fstat(&child))?)?;
                unchanged(
                    &stat,
                    &unix(unixfs::statat(fd, name_os, AtFlags::SYMLINK_NOFOLLOW))?,
                )?;
                if bytes.len() as u64 != stat.st_size as u64 {
                    return Err(Error::Changed);
                }
                self.source += bytes.len() as u64;
                // A native capture must not silently claim an unresolved LFS
                // pointer is the real large-file content.
                if bytes.starts_with(b"version https://git-lfs.github.com/spec/v1\n")
                    || bytes.starts_with(b"version https://git-lfs.github.com/spec/v1\r\n")
                {
                    return Err(Error::Unsupported);
                }
                EntryRef {
                    mode: if stat.st_mode & 0o111 != 0 {
                        EntryMode::Executable
                    } else {
                        EntryMode::File
                    },
                    target: self.put(Object::Blob(bytes))?,
                }
            } else if kind == FileType::Symlink {
                let mut buffer = [0u8; 4097];
                let size = unix(unixfs::readlinkat_raw(fd, name_os, &mut buffer[..]))?;
                if size == buffer.len() {
                    return Err(Error::Limit);
                }
                let target = &buffer[..size];
                validate_link(checked.as_bytes(), target)?;
                unchanged(
                    &stat,
                    &unix(unixfs::statat(fd, name_os, AtFlags::SYMLINK_NOFOLLOW))?,
                )?;
                if size as u64 > self.limits.bytes - self.source {
                    return Err(Error::Limit);
                }
                self.source += size as u64;
                EntryRef {
                    mode: EntryMode::Symlink,
                    target: self.put(Object::Blob(target.to_vec()))?,
                }
            } else {
                return Err(Error::Unsupported);
            };
            entries.push(Entry {
                name: Name::new(name)?,
                value,
            });
        }
        unchanged(&before, &unix(unixfs::fstat(fd))?)?;
        self.put(Object::Directory(Directory::new(entries)?))
    }
}
fn validate_link(path: &[u8], target: &[u8]) -> Result<()> {
    if target.is_empty()
        || target.starts_with(b"/")
        || target.contains(&b'\\')
        || target.contains(&0)
    {
        return Err(Error::Unsupported);
    }
    let mut depth = path.split(|b| *b == b'/').count() - 1;
    for component in target.split(|b| *b == b'/') {
        if component == b".." {
            if depth == 0 {
                return Err(Error::Unsupported);
            }
            depth -= 1;
        } else if component != b"." && !component.is_empty() {
            Name::new(component.to_vec())?;
            depth += 1;
        }
    }
    Ok(())
}
pub fn capture(request: Capture<'_>) -> Result<Pack> {
    let limits = request.limits.check()?;
    let profile = SourceProfile::sparse(request.paths)?;
    let source_before = unix(unixfs::statat(
        unixfs::CWD,
        request.directory,
        AtFlags::SYMLINK_NOFOLLOW,
    ))?;
    if FileType::from_raw_mode(source_before.st_mode) != FileType::Directory {
        return Err(Error::Unsupported);
    }
    // Open the caller's path, not its canonicalized replacement. Otherwise a
    // concurrent rename to a symlink could redirect the entire capture.
    let fd = File::from(unix(unixfs::open(
        request.directory,
        flags(true),
        Mode::empty(),
    ))?);
    confirm_root(&fd, request.directory, &source_before)?;
    let source = request.directory.canonicalize()?;
    unchanged(
        &source_before,
        &unix(unixfs::statat(
            unixfs::CWD,
            &source,
            AtFlags::SYMLINK_NOFOLLOW,
        ))?,
    )?;
    let parent = files::private_directory(request.output.parent().ok_or(Error::Output)?)
        .map_err(|_| Error::Output)?;
    if parent.starts_with(&source) {
        return Err(Error::Output);
    }
    let name = request.output.file_name().ok_or(Error::Output)?;
    let output = parent.join(name);
    let mut builder = Builder::create(&parent, &output, limits)?;
    let mut selection = Selection::default();
    for path in profile.paths().unwrap_or_default() {
        selection.add(path);
    }
    let root = builder.directory(&fd, b"", &selection)?;
    let (commit, snapshot) = builder.initial_commit(
        root,
        request.author_name,
        request.author_email,
        request.message,
        request.timestamp_seconds,
    )?;
    let manifest = Manifest {
        version: 1,
        commit: commit.to_string(),
        snapshot: snapshot.to_string(),
        selection_hex: profile
            .paths()
            .unwrap_or_default()
            .iter()
            .map(|p| hex(p.as_bytes()))
            .collect(),
        objects: builder.ids.iter().map(ToString::to_string).collect(),
        encoded_bytes: builder.encoded,
        filesystem_entries: builder.entries,
    };
    let bytes = serde_json::to_vec(&manifest).map_err(|_| Error::Invalid)?;
    if bytes.len() > MAX_MANIFEST {
        return Err(Error::Limit);
    }
    confirm_root(&fd, request.directory, &source_before)?;
    files::write_private(&output.join("manifest.json"), &bytes).map_err(|_| Error::Output)?;
    Pack::open(&output)
}

pub(crate) fn capture_empty(
    output: &Path,
    author_name: String,
    author_email: String,
    message: String,
    timestamp_seconds: i64,
    limits: Limits,
) -> Result<Pack> {
    let limits = limits.check()?;
    let parent = files::private_directory(output.parent().ok_or(Error::Output)?)
        .map_err(|_| Error::Output)?;
    let output = parent.join(output.file_name().ok_or(Error::Output)?);
    let mut builder = Builder::create(&parent, &output, limits)?;
    let root = builder.put(Object::Directory(Directory::new(vec![])?))?;
    let (commit, snapshot) =
        builder.initial_commit(root, author_name, author_email, message, timestamp_seconds)?;
    native_manifest(&output, commit, snapshot, &builder.ids, builder.encoded, 0)?;
    Pack::open(&output)
}

pub struct GitCapture<'a> {
    pub git: &'a Path,
    pub bundle: &'a Path,
    pub commit: treeharbor_core::GitOid,
    pub output: &'a Path,
    pub limits: treeharbor_git_bridge::Limits,
}
/// A complete local result is published only after all native frames and its
/// manifest are durable and validated. Does not contact or update a server.
pub fn capture_git(request: GitCapture<'_>) -> Result<Pack> {
    capture_git_inner(request, None, false)
}

/// Write a contiguous source pack. A Connected bridge can also retain the
/// derived Git pack for nodes sharing its private import directory.
pub fn capture_git_packed(
    request: GitCapture<'_>,
    workspace_scope: Option<&WorkspacePackScope>,
) -> Result<Pack> {
    capture_git_inner(request, workspace_scope, true)
}

/// Also prepare a disposable Git pack for a node that can access this same
/// private spool. Source import remains usable when retention is ineligible.
pub fn capture_git_with_workspace_pack(
    request: GitCapture<'_>,
    scope: &WorkspacePackScope,
) -> Result<Pack> {
    capture_git_inner(request, Some(scope), false)
}

fn import_git_frames(
    store: &impl ObjectStore,
    request: treeharbor_git_bridge::Import<'_>,
    scope: Option<&WorkspacePackScope>,
) -> treeharbor_git_bridge::Result<treeharbor_git_bridge::Imported> {
    match scope {
        Some(scope) => treeharbor_git_bridge::import_with_workspace_pack(store, request, scope),
        None => treeharbor_git_bridge::import(store, request),
    }
}

fn capture_git_inner(
    request: GitCapture<'_>,
    scope: Option<&WorkspacePackScope>,
    packed: bool,
) -> Result<Pack> {
    let parent = files::private_directory(request.output.parent().ok_or(Error::Output)?)
        .map_err(|_| Error::Output)?;
    let name = request.output.file_name().ok_or(Error::Output)?;
    let output = parent.join(name);
    if output.symlink_metadata().is_ok() {
        return Err(Error::Output);
    }
    let stage = tempfile::Builder::new()
        .prefix(".treeharbor-git-pack-")
        .tempdir_in(&parent)?;
    fs::set_permissions(stage.path(), fs::Permissions::from_mode(0o700))?;
    let import = treeharbor_git_bridge::Import {
        git: request.git,
        bundle: request.bundle,
        scratch: stage.path(),
        commit: request.commit,
        limits: request.limits,
    };
    let deadline = Instant::now()
        .checked_add(request.limits.timeout)
        .ok_or(Error::Limit)?;
    let imported = if packed {
        let store = frames::PackedStage::new(stage.path(), request.limits)?;
        let imported = import_git_frames(&store, import, scope)?;
        store.seal(stage.path(), &imported.objects, deadline)?;
        imported
    } else {
        let store = StagedStore::open(&stage, &TenantId::new("native-pack")?)?;
        let imported = import_git_frames(&store, import, scope)?;
        store.seal()?;
        imported
    };
    let manifest = FullManifest {
        version: if packed { 4 } else { 2 },
        selection: "full".into(),
        source_revision: treeharbor_core::RevisionRef::Git(request.commit).to_string(),
        commit: imported.commit.to_string(),
        snapshot: imported.snapshot.to_string(),
        objects: imported.objects.iter().map(ToString::to_string).collect(),
        encoded_bytes: imported.encoded_bytes,
        filesystem_entries: imported.filesystem_entries as u64,
    };
    let raw = serde_json::to_vec(&manifest).map_err(|_| Error::Invalid)?;
    if raw.len() > MAX_MANIFEST {
        return Err(Error::Limit);
    }
    files::write_private(&stage.path().join("manifest.json"), &raw).map_err(|_| Error::Output)?;
    if !packed {
        drop(Pack::open(stage.path())?);
        publish_stage(stage.path(), &parent, name)?;
        return Pack::open(&output);
    }

    // The v4 store holds an open descriptor for every frame in the pack.
    // Keep that validated store across the atomic directory rename. Verify
    // both published inputs still name the same unchanged regular files.
    let mut inputs = Vec::with_capacity(2);
    for file_name in ["manifest.json", "frames.bin"] {
        let fd = File::from(unix(unixfs::open(
            stage.path().join(file_name),
            flags(false),
            Mode::empty(),
        ))?);
        let before = unix(unixfs::fstat(&fd))?;
        inputs.push((file_name, fd, before));
    }
    let private = files::private_directory(stage.path()).map_err(|_| Error::Output)?;
    let mut verified = Pack::open_private(
        private,
        Limits {
            objects: request.limits.objects as u64,
            bytes: request.limits.source_bytes,
        },
        Some(deadline),
    )?;
    publish_stage(stage.path(), &parent, name)?;
    for (file_name, fd, before) in inputs {
        confirm_root(&fd, &output.join(file_name), &before)?;
    }
    if Instant::now() >= deadline {
        return Err(Error::Limit);
    }
    verified.directory = output;
    Ok(verified)
}

pub(crate) fn publish_stage(stage: &Path, parent: &Path, name: &OsStr) -> Result<()> {
    File::open(stage)?.sync_all()?;
    let source_parent = stage.parent().ok_or(Error::Output)?;
    let source_fd = File::open(source_parent)?;
    let parent_fd = File::open(parent)?;
    unix(unixfs::renameat_with(
        &source_fd,
        stage.file_name().ok_or(Error::Output)?,
        &parent_fd,
        name,
        unixfs::RenameFlags::NOREPLACE,
    ))?;
    parent_fd.sync_all()?;
    if source_parent != parent {
        source_fd.sync_all()?;
    }
    Ok(())
}

pub(crate) fn native_manifest(
    directory: &Path,
    commit: ObjectId,
    snapshot: ObjectId,
    objects: &[ObjectId],
    encoded_bytes: u64,
    entries: u64,
) -> Result<()> {
    let manifest = FullManifest {
        version: 3,
        selection: "full".into(),
        source_revision: treeharbor_core::RevisionRef::Native(commit).to_string(),
        commit: commit.to_string(),
        snapshot: snapshot.to_string(),
        objects: objects.iter().map(ToString::to_string).collect(),
        encoded_bytes,
        filesystem_entries: entries,
    };
    let raw = serde_json::to_vec(&manifest).map_err(|_| Error::Invalid)?;
    if raw.len() > MAX_MANIFEST {
        return Err(Error::Limit);
    }
    files::write_private(&directory.join("manifest.json"), &raw).map_err(|_| Error::Output)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opened_root_must_still_match_its_name_before_manifest_publication() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("source");
        fs::create_dir(&path).unwrap();
        let fd = File::open(&path).unwrap();
        let before = unixfs::fstat(&fd).unwrap();
        confirm_root(&fd, &path, &before).unwrap();
        fs::rename(&path, dir.path().join("moved")).unwrap();
        fs::create_dir(&path).unwrap();
        assert!(matches!(
            confirm_root(&fd, &path, &before),
            Err(Error::Changed)
        ));
        fs::remove_dir(&path).unwrap();
        std::os::unix::fs::symlink("moved", &path).unwrap();
        assert!(matches!(
            confirm_root(&fd, &path, &before),
            Err(Error::Changed)
        ));
    }
}
