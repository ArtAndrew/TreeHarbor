//! Verify a single-file edit and calculate its Git result tree without reading ancestors.
use crate::{Error, HashAlgorithm, Result, ingest, origin};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, io::Write};
use treeharbor_core::{EntryMode, GitOid, RepoPath, RevisionRef};

/// The raw commit followed by one raw tree per path component, starting at the root.
/// The API encodes object bodies as lowercase hexadecimal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GitPathProof {
    pub commit_hex: String,
    pub trees_hex: Vec<String>,
}

pub struct VerifiedEdit {
    pub base_tree: String,
    pub result_tree: String,
}

pub const MAX_PROOF_BYTES: usize = 512 * 1024;

fn hex_bytes(text: &str) -> Result<Vec<u8>> {
    let (pairs, tail) = text.as_bytes().as_chunks::<2>();
    if !tail.is_empty() {
        return Err(Error::InvalidProjection);
    }
    fn nibble(byte: u8) -> Result<u8> {
        match byte {
            b'0'..=b'9' => Ok(byte - b'0'),
            b'a'..=b'f' => Ok(byte - b'a' + 10),
            _ => Err(Error::InvalidProjection),
        }
    }
    pairs
        .iter()
        .map(|&[a, b]| Ok(nibble(a)? << 4 | nibble(b)?))
        .collect()
}

fn regular_mode(mode: &str) -> Result<EntryMode> {
    match mode {
        "100644" => Ok(EntryMode::File),
        "100755" => Ok(EntryMode::Executable),
        _ => Err(Error::Unsupported("early edit file mode")),
    }
}

/// Hash a raw Git commit against its pinned identity and read its unique root.
pub fn commit_tree(revision: &str, commit: &[u8]) -> Result<(HashAlgorithm, String)> {
    if commit.len() > MAX_PROOF_BYTES {
        return Err(Error::Limit);
    }
    let (algo, commit_oid) = match revision.parse::<RevisionRef>()? {
        RevisionRef::Git(GitOid::Sha1(id)) => (HashAlgorithm::Sha1, id.to_vec()),
        RevisionRef::Git(GitOid::Sha256(id)) => (HashAlgorithm::Sha256, id.to_vec()),
        _ => return Err(Error::InvalidProjection),
    };
    if origin::hash("commit", commit, algo)? != commit_oid || commit.contains(&0) {
        return Err(Error::InvalidProjection);
    }
    let header_end = commit
        .windows(2)
        .position(|w| w == b"\n\n")
        .ok_or(Error::InvalidProjection)?;
    let mut headers = commit[..header_end].split(|&c| c == b'\n');
    let root = headers
        .next()
        .and_then(|line| line.strip_prefix(b"tree "))
        .ok_or(Error::InvalidProjection)?;
    let root = origin::parse_oid(root, algo)?;
    if headers.any(|line| line.starts_with(b"tree ")) {
        return Err(Error::InvalidProjection);
    }
    Ok((algo, origin::hex(&root)))
}

/// Binds the preimage and replacement to the exact Git path and commits to the
/// unchanged siblings by their original IDs. History, ref ownership and queue
/// authorization are checked separately during native admission and publication.
pub fn verify_edit(
    revision: &str,
    path: &str,
    mode: &str,
    original: &[u8],
    replacement_mode: &str,
    replacement: &[u8],
    proof: &GitPathProof,
) -> Result<VerifiedEdit> {
    let path = RepoPath::new(path.as_bytes().to_vec())?;
    let parts: Vec<_> = path.components().collect();
    if parts.len() != proof.trees_hex.len()
        || proof
            .trees_hex
            .iter()
            .try_fold(proof.commit_hex.len(), |n, t| n.checked_add(t.len()))
            .is_none_or(|n| n > MAX_PROOF_BYTES * 2)
    {
        return Err(Error::Limit);
    }
    let commit = hex_bytes(&proof.commit_hex)?;
    let (algo, root) = commit_tree(revision, &commit)?;
    let mut from_mode = regular_mode(mode)?;
    let mut to_mode = regular_mode(replacement_mode)?;
    let mut from = origin::hash("blob", original, algo)?;
    let mut to = origin::hash("blob", replacement, algo)?;
    for (&name, encoded) in parts.iter().zip(&proof.trees_hex).rev() {
        let raw = hex_bytes(encoded)?;
        let entries = ingest::tree(&raw, algo)?;
        let mut modified = Vec::with_capacity(raw.len());
        let mut names = BTreeSet::new();
        let mut found = false;
        for entry in &entries {
            if !names.insert(entry.name.as_bytes()) {
                return Err(Error::InvalidProjection);
            }
            let (mode, oid) = if entry.name.as_bytes() == name {
                if entry.mode != from_mode || entry.oid != from {
                    return Err(Error::InvalidProjection);
                }
                found = true;
                (to_mode, to.as_slice())
            } else {
                (entry.mode, entry.oid.as_slice())
            };
            write!(modified, "{:o} ", mode as u32)?;
            modified.extend_from_slice(entry.name.as_bytes());
            modified.push(0);
            modified.extend_from_slice(oid);
        }
        if !found {
            return Err(Error::InvalidProjection);
        }
        from = origin::hash("tree", &raw, algo)?;
        to = origin::hash("tree", &modified, algo)?;
        from_mode = EntryMode::Directory;
        to_mode = EntryMode::Directory;
    }
    if origin::hex(&from) != root {
        return Err(Error::InvalidProjection);
    }
    Ok(VerifiedEdit {
        base_tree: root,
        result_tree: origin::hex(&to),
    })
}
