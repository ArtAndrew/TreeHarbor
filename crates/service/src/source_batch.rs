//! Length-delimited v1 local upload envelopes for leaves and dependency-ordered frames.
use crate::{Error, Result};
use treeharbor_core::{FRAME_HEADER, ObjectId};
use treeharbor_metadata::uploads::SOURCE_BLOB_BATCH_OBJECTS;
use treeharbor_storage::PreparedObject;

const MAGIC: &[u8] = b"THSB\x01";
const FRAME_MAGIC: &[u8] = b"THSF\x01";
pub(crate) const HEADER_BYTES: usize = MAGIC.len() + 2;
pub(crate) const LENGTH_BYTES: usize = 4;
pub(crate) const LIMIT_HEADER: &str = "x-treeharbor-max-batch-objects";
pub(crate) const MAX_BYTES: usize = treeharbor_metadata::uploads::SOURCE_FRAME_BATCH_BYTES;
pub(crate) const LEGACY_MAX_OBJECTS: usize = 32;
pub(crate) const MAX_OBJECTS: usize = SOURCE_BLOB_BATCH_OBJECTS;

pub(crate) fn encode(frames: &[(ObjectId, Vec<u8>)], graph: bool) -> Result<Vec<u8>> {
    if !(1..=MAX_OBJECTS).contains(&frames.len())
        || (!graph && frames.windows(2).any(|pair| pair[0].0 >= pair[1].0))
    {
        return Err(Error::ImportState);
    }
    let size = frames
        .iter()
        .try_fold(HEADER_BYTES, |size, (_, frame)| {
            size.checked_add(LENGTH_BYTES)?.checked_add(frame.len())
        })
        .filter(|&size| size <= MAX_BYTES)
        .ok_or(Error::Size)?;
    let mut raw = Vec::with_capacity(size);
    raw.extend_from_slice(if graph { FRAME_MAGIC } else { MAGIC });
    raw.extend_from_slice(&(frames.len() as u16).to_be_bytes());
    for (_, frame) in frames {
        raw.extend_from_slice(&(frame.len() as u32).to_be_bytes());
        raw.extend_from_slice(frame);
    }
    Ok(raw)
}

pub(crate) fn decode(raw: &[u8], graph: bool) -> Option<Vec<PreparedObject>> {
    if raw.len() > MAX_BYTES {
        return None;
    }
    let (count, mut rest) = raw
        .strip_prefix(if graph { FRAME_MAGIC } else { MAGIC })?
        .split_at_checked(2)?;
    let count = usize::from(u16::from_be_bytes(count.try_into().ok()?));
    if !(1..=MAX_OBJECTS).contains(&count) {
        return None;
    }
    let mut blobs = Vec::with_capacity(count);
    let mut previous = None;
    for _ in 0..count {
        let (length, tail) = rest.split_at_checked(LENGTH_BYTES)?;
        let length = u32::from_be_bytes(length.try_into().ok()?) as usize;
        if length < FRAME_HEADER {
            return None;
        }
        let (frame, tail) = tail.split_at_checked(length)?;
        let id = ObjectId::hash_frame(frame);
        if !graph && previous.is_some_and(|value| value >= id) {
            return None;
        }
        let object = PreparedObject::from_frame(id, frame.to_vec()).ok()?;
        if !graph && object.kind() != 1 {
            return None;
        }
        blobs.push(object);
        previous = Some(id);
        rest = tail;
    }
    rest.is_empty().then_some(blobs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use treeharbor_core::Object;

    #[test]
    fn expanded_count_keeps_the_same_byte_limit() {
        let mut frames: Vec<_> = (0..=MAX_OBJECTS)
            .map(|n| {
                let object = Object::Blob(n.to_be_bytes().to_vec());
                (object.id().unwrap(), object.encode().unwrap())
            })
            .collect();
        frames.sort_unstable_by_key(|frame| frame.0);
        for count in [LEGACY_MAX_OBJECTS, MAX_OBJECTS] {
            let raw = encode(&frames[..count], false).unwrap();
            assert_eq!(decode(&raw, false).unwrap().len(), count);
        }
        assert!(encode(&frames, false).is_err());
        let mut oversized_count = encode(&frames[..MAX_OBJECTS], false).unwrap();
        oversized_count[MAGIC.len()..HEADER_BYTES]
            .copy_from_slice(&((MAX_OBJECTS + 1) as u16).to_be_bytes());
        assert!(decode(&oversized_count, false).is_none());

        let object = Object::Blob(vec![
            0;
            MAX_BYTES - HEADER_BYTES - LENGTH_BYTES - FRAME_HEADER
        ]);
        let raw = encode(&[(object.id().unwrap(), object.encode().unwrap())], false).unwrap();
        assert_eq!(raw.len(), MAX_BYTES);
        assert!(decode(&raw, false).is_some());
        let mut too_large = raw;
        too_large.push(0);
        assert!(decode(&too_large, false).is_none());
    }

    #[test]
    fn golden_empty_blob_and_strict_boundaries() {
        // THSB v1, one frame, frame length 22, treeharbor v1 empty blob.
        let golden = b"THSB\x01\x00\x01\x00\x00\x00\x16treeharbor\0\x00\x01\x01\x00\x00\x00\x00\x00\x00\x00\x00";
        let blob = Object::Blob(Vec::new());
        let frames = [(blob.id().unwrap(), blob.encode().unwrap())];
        assert_eq!(encode(&frames, false).unwrap(), golden);
        let decoded = decode(golden, false).unwrap();
        assert_eq!(decoded.len(), 1);
        assert_eq!(decoded[0].id(), frames[0].0);
        assert!(decode(&golden[..golden.len() - 1], false).is_none());
        assert!(decode(&[golden.as_slice(), &[0]].concat(), false).is_none());
        let mut wrong_kind = golden.to_owned();
        wrong_kind[HEADER_BYTES + LENGTH_BYTES + 13] = 2;
        assert!(decode(&wrong_kind, false).is_none());
        let mut duplicate = golden.to_vec();
        duplicate[HEADER_BYTES - 1] = 2;
        duplicate.extend_from_slice(&golden[HEADER_BYTES..]);
        assert!(decode(&duplicate, false).is_none());
    }

    #[test]
    fn graph_envelope_has_a_distinct_versioned_magic_and_exact_length() {
        let golden = b"THSF\x01\x00\x01\x00\x00\x00\x16treeharbor\0\x00\x01\x01\x00\x00\x00\x00\x00\x00\x00\x00";
        let blob = Object::Blob(Vec::new());
        let frames = [(blob.id().unwrap(), blob.encode().unwrap())];
        assert_eq!(encode(&frames, true).unwrap(), golden);
        assert_eq!(decode(golden, true).unwrap()[0].id(), frames[0].0);
        assert!(decode(golden, false).is_none());
        assert!(decode(&encode(&frames, false).unwrap(), true).is_none());
        assert!(decode(&golden[..golden.len() - 1], true).is_none());
        assert!(decode(&[golden.as_slice(), &[0]].concat(), true).is_none());
    }
}
