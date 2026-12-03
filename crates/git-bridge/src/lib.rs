//! Optional Git interop. Does not own native refs, validation or publication rights.
//! Pinned complete Git history import and native-to-Git export.
//! Callers must retain every source object for the entire export (a live server
//! needs a read lease/pin; a local immutable pack has a separate lifetime).
#![cfg(unix)]
mod archive;
mod bundle;
mod ingest;
mod origin;
pub use archive::{
    ArchiveBundle, ArchiveBundleInfo, ArchiveRef, GitObjectKind, verify_archive_bundle,
};
pub use ingest::{
    BundleInput, Import, Imported, ImportedBranches, ImportedTip, import, import_branches,
    import_with_workspace_pack,
};
pub mod download;
pub mod early;
mod pack;
mod process;
pub mod publish;
mod reattach;
pub use reattach::{ReattachedBranches, ReattachedTip, reattach_branches};
mod retained;
pub use retained::{WorkspacePack, WorkspacePackIdentity, WorkspacePackScope};
mod snapshot_projection;
pub use snapshot_projection::SnapshotProjection;
mod stream;
mod verify;
pub use verify::{
    VerifiedBranchMappings, VerifiedMapping, verify_archive_commit_mappings,
    verify_branch_mappings, verify_mapping,
};
mod workspace;
pub use workspace::{
    WorkspaceSeed, install_workspace_seed, seed_workspace, seed_workspace_from_pack,
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{Read, Write},
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use treeharbor_core::{ObjectId, ObjectStore};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(
        "Git branch mutation outcome may be unknown; reconcile the exact remote ref before retry"
    )]
    PublicationUnknown,
    #[error("Git interop filesystem operation failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid source object: {0}")]
    Source(#[from] treeharbor_core::Error),
    #[error("Git interop resource limit or deadline exceeded")]
    Limit,
    #[error("unsupported Git interoperability: {0}")]
    Unsupported(&'static str),
    #[error("invalid Git interop configuration or unsafe path")]
    Configuration,
    #[error("Git subprocess failed during {0}; verify the operation outcome")]
    Git(&'static str),
    #[error("Git returned an invalid projection")]
    InvalidProjection,
    #[error("Git bundle branch inventory does not match the expected refs and tips")]
    RefInventoryMismatch,
    #[error("archived branch no longer contains its previously exported history: {0}")]
    RefHistoryDiverged(String),
    #[error("Git bundle does not contain exactly the expected archived refs and their objects")]
    ArchiveInventoryMismatch,
    #[error("invalid export manifest: {0}")]
    Json(#[from] serde_json::Error),
}
pub type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum HashAlgorithm {
    Sha1,
    Sha256,
}
impl HashAlgorithm {
    pub fn name(self) -> &'static str {
        match self {
            Self::Sha1 => "sha1",
            Self::Sha256 => "sha256",
        }
    }
    fn hex_len(self) -> usize {
        match self {
            Self::Sha1 => 40,
            Self::Sha256 => 64,
        }
    }
}
#[derive(Clone, Copy)]
pub struct Limits {
    pub objects: usize,
    pub edges: usize,
    pub source_bytes: u64,
    pub stream_bytes: u64,
    /// Counts expanded paths across all snapshots, including reused trees.
    pub path_visits: usize,
    pub timeout: Duration,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            objects: 100_000,
            edges: 2_000_000,
            source_bytes: 4 << 30,
            stream_bytes: 8 << 30,
            path_visits: 2_000_000,
            timeout: Duration::from_secs(300),
        }
    }
}
/// Maximum number of branch refs in one Git bundle export or complete branch import.
pub const MAX_EXPORT_REFS: usize = 128;

pub struct Export<'a> {
    /// Trusted operator-selected installed executable, never supplied by an agent.
    pub git: &'a Path,
    /// New directory under an existing owner-only parent; never overwritten.
    pub output: &'a Path,
    /// Nonempty, bounded mapping of full refs/heads/... names to native commits.
    pub refs: BTreeMap<String, ObjectId>,
    pub algorithm: HashAlgorithm,
    pub limits: Limits,
}
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ProjectedRef {
    pub native: String,
    pub git: String,
}
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub version: u8,
    pub projection: String,
    pub git_object_format: HashAlgorithm,
    pub bundle_sha256: String,
    pub bundle_bytes: u64,
    pub refs: BTreeMap<String, ProjectedRef>,
    pub commits: BTreeMap<String, String>,
    pub source_objects: usize,
    pub source_bytes: u64,
}
fn check_deadline(deadline: Instant) -> Result<()> {
    if Instant::now() >= deadline {
        Err(Error::Limit)
    } else {
        Ok(())
    }
}
fn private_parent(path: &Path) -> Result<PathBuf> {
    let parent = path.parent().ok_or(Error::Configuration)?;
    let meta = fs::symlink_metadata(parent)?;
    if !meta.is_dir()
        || meta.uid() != rustix::process::geteuid().as_raw()
        || meta.mode() & 0o077 != 0
    {
        return Err(Error::Configuration);
    }
    let name = path.file_name().ok_or(Error::Configuration)?;
    if name == "." || name == ".." {
        return Err(Error::Configuration);
    }
    Ok(parent.canonicalize()?)
}
fn valid_ref(name: &str) -> bool {
    name.starts_with("refs/heads/")
        && name.len() <= 255
        && !name.contains("..")
        && !name.contains("@{")
        && !name.ends_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/-_.".contains(&b))
        && name
            .split('/')
            .all(|p| !p.is_empty() && !p.starts_with('.') && !p.ends_with(".lock"))
}

fn check_branch_refs<T>(refs: &BTreeMap<String, T>) -> Result<()> {
    if refs.is_empty() || refs.len() > MAX_EXPORT_REFS || refs.keys().any(|r| !valid_ref(r)) {
        return Err(Error::Configuration);
    }
    Ok(())
}

/// Revalidate the complete typed native object set for a captured branch map.
/// The list is deterministic and child-before-parent, including all merge parents.
pub fn verified_branch_objects(
    store: &impl ObjectStore,
    refs: &BTreeMap<String, ObjectId>,
    limits: Limits,
) -> Result<(Vec<ObjectId>, u64)> {
    check_branch_refs(refs)?;
    check_source_limits(limits)?;
    stream::ordered(store, refs, limits, Instant::now() + limits.timeout)
}

pub(crate) fn check_limits(limits: Limits, git: &Path) -> Result<()> {
    check_source_limits(limits)?;
    if !git.is_absolute() || !git.is_file() {
        return Err(Error::Configuration);
    }
    Ok(())
}

fn check_source_limits(limits: Limits) -> Result<()> {
    if limits.objects == 0
        || limits.objects > 1_000_000
        || limits.edges == 0
        || limits.edges > 4_000_000
        || limits.source_bytes == 0
        || limits.source_bytes > 64 << 30
        || limits.stream_bytes == 0
        || limits.stream_bytes > 128 << 30
        || limits.path_visits == 0
        || limits.path_visits > 10_000_000
        || limits.timeout.is_zero()
        || limits.timeout > Duration::from_secs(3600)
    {
        return Err(Error::Configuration);
    }
    Ok(())
}

/// Full, self-contained projection of every reachable parent. Native source
/// bytes are never checked out, filtered, interpreted as commands, or mutated.
/// Successful return means bundle + mapping have been synced and published
/// together. An IO error after rename can mean publication is uncertain: inspect
/// the output, never overwrite it. CPU/RAM/disk isolation is an external duty.
pub fn export(store: &impl ObjectStore, request: Export<'_>) -> Result<Manifest> {
    let limits = request.limits;
    check_branch_refs(&request.refs)?;
    check_limits(limits, request.git)?;
    let deadline = Instant::now() + limits.timeout;
    let parent = private_parent(request.output)?;
    let name = request.output.file_name().ok_or(Error::Configuration)?;
    let output = parent.join(name);
    // This is only an early check; final rename is also atomic no-replace.
    if output.symlink_metadata().is_ok() {
        return Err(Error::Configuration);
    }
    let scratch = tempfile::Builder::new()
        .prefix(".treeharbor-export-work-")
        .tempdir_in(&parent)?;
    let stage = tempfile::Builder::new()
        .prefix(".treeharbor-export-ready-")
        .tempdir_in(&parent)?;
    fs::set_permissions(scratch.path(), fs::Permissions::from_mode(0o700))?;
    fs::set_permissions(stage.path(), fs::Permissions::from_mode(0o700))?;
    let stream_path = scratch.path().join("projection.pack");
    let graph = stream::write(
        store,
        &request.refs,
        &stream_path,
        request.algorithm,
        limits,
        deadline,
    )?;
    let git = process::Git::new(request.git.canonicalize()?, scratch.path(), deadline);
    let repo = scratch.path().join("projection.git");
    let template = scratch.path().join("empty-template");
    fs::create_dir(&template)?;
    fs::create_dir(&repo)?;
    let mut template_arg = std::ffi::OsString::from("--template=");
    template_arg.push(&template);
    let init_args = [
        "init".into(),
        "--bare".into(),
        "--quiet".into(),
        format!("--object-format={}", request.algorithm.name()).into(),
        template_arg,
        repo.as_os_str().to_owned(),
    ];
    git.run(Some(&repo), "init", &init_args, None, 4096)?;
    git.run(
        Some(&repo),
        "index-pack",
        &["index-pack".into(), "--stdin".into(), "--strict".into()],
        Some(&stream_path),
        4096,
    )?;
    let commits: BTreeMap<_, _> = graph
        .commits
        .iter()
        .map(|(id, oid)| (id.to_string(), oid.clone()))
        .collect();
    let ref_input = scratch.path().join("refs.input");
    let mut updates = File::create(&ref_input)?;
    updates.write_all(b"start\n")?;
    for (name, id) in &request.refs {
        let oid = graph.commits.get(id).ok_or(Error::InvalidProjection)?;
        writeln!(updates, "create {name} {oid}")?;
    }
    updates.write_all(b"prepare\ncommit\n")?;
    drop(updates);
    git.run(
        Some(&repo),
        "update-ref",
        &["update-ref".into(), "--stdin".into()],
        Some(&ref_input),
        4096,
    )?;
    let refs: BTreeMap<_, _> = request
        .refs
        .iter()
        .map(|(name, id)| {
            Ok((
                name.clone(),
                ProjectedRef {
                    native: id.to_string(),
                    git: commits
                        .get(&id.to_string())
                        .cloned()
                        .ok_or(Error::InvalidProjection)?,
                },
            ))
        })
        .collect::<Result<_>>()?;
    git.run(
        Some(&repo),
        "fsck",
        &[
            "fsck".into(),
            "--strict".into(),
            "--no-reflogs".into(),
            "--no-dangling".into(),
        ],
        None,
        1 << 20,
    )?;
    let bundle = stage.path().join("history.bundle");
    let mut args = vec![
        "bundle".into(),
        "create".into(),
        "--quiet".into(),
        bundle.as_os_str().to_owned(),
    ];
    args.extend(request.refs.keys().map(Into::into));
    git.run(Some(&repo), "bundle", &args, None, 4096)?;
    // Verify prerequisites in a NEW empty repository, not the exporting repo.
    let empty = scratch.path().join("verify.git");
    fs::create_dir(&empty)?;
    let mut init = init_args;
    *init.last_mut().ok_or(Error::Configuration)? = empty.as_os_str().to_owned();
    git.run(Some(&empty), "init verifier", &init, None, 4096)?;
    git.run(
        Some(&empty),
        "bundle verify",
        &[
            "bundle".into(),
            "verify".into(),
            "--quiet".into(),
            bundle.as_os_str().to_owned(),
        ],
        None,
        1 << 20,
    )?;
    let mut restored = String::new();
    git.capture(
        Some(&empty),
        "bundle unbundle",
        &[
            "bundle".into(),
            "unbundle".into(),
            bundle.as_os_str().to_owned(),
        ],
        None,
        (MAX_EXPORT_REFS * 400) as u64,
    )?
    .read_to_string(&mut restored)?;
    let mut restored_heads: Vec<_> = restored.lines().collect();
    restored_heads.sort_unstable();
    let mut expected_heads: Vec<_> = refs
        .iter()
        .map(|(name, tip)| format!("{} {name}", tip.git))
        .collect();
    expected_heads.sort_unstable();
    if restored_heads != expected_heads {
        return Err(Error::InvalidProjection);
    }
    let mut verify = vec![
        "fsck".into(),
        "--strict".into(),
        "--no-reflogs".into(),
        "--no-dangling".into(),
    ];
    verify.extend(refs.values().map(|r| r.git.clone().into()));
    git.run(Some(&empty), "restored fsck", &verify, None, 1 << 20)?;
    let mut file = File::open(&bundle)?;
    if file.metadata()?.len() > limits.stream_bytes {
        return Err(Error::Limit);
    }
    fs::set_permissions(&bundle, fs::Permissions::from_mode(0o600))?;
    let mut hasher = Sha256::new();
    let mut bytes = 0u64;
    let mut buffer = [0u8; 65536];
    loop {
        check_deadline(deadline)?;
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        bytes += n as u64;
        if bytes > limits.stream_bytes {
            return Err(Error::Limit);
        }
        hasher.update(&buffer[..n]);
    }
    file.sync_all()?;
    let manifest = Manifest {
        version: 1,
        projection: if graph.has_origins {
            "native-with-git-origin-v1"
        } else {
            "native-v1"
        }
        .into(),
        git_object_format: request.algorithm,
        bundle_sha256: ObjectId::from_bytes(hasher.finalize().into()).hex(),
        bundle_bytes: bytes,
        refs,
        commits,
        source_objects: graph.objects,
        source_bytes: graph.bytes,
    };
    let mut json = File::create(stage.path().join("manifest.json"))?;
    fs::set_permissions(
        stage.path().join("manifest.json"),
        fs::Permissions::from_mode(0o600),
    )?;
    serde_json::to_writer_pretty(&mut json, &manifest)?;
    json.write_all(b"\n")?;
    json.sync_all()?;
    File::open(stage.path())?.sync_all()?;
    check_deadline(deadline)?;
    let parent_fd = File::open(&parent)?;
    rustix::fs::renameat_with(
        &parent_fd,
        stage.path().file_name().ok_or(Error::Configuration)?,
        &parent_fd,
        name,
        rustix::fs::RenameFlags::NOREPLACE,
    )
    .map_err(std::io::Error::from)?;
    parent_fd.sync_all()?;
    Ok(manifest)
}
