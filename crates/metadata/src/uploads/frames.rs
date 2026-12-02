//! A batch is supplied in dependency order. A reference outside the batch
//! must identify a complete, live member of this very upload.
use super::*;
use std::collections::BTreeMap;

pub const SOURCE_FRAME_BATCH_BYTES: usize = 2 * 1024 * 1024;

fn check_size(mut lengths: impl Iterator<Item = usize>) -> Result<()> {
    // Five magic bytes, u16 count, and a u32 length per canonical frame.
    let bytes = lengths.try_fold(7usize, |n, len| n.checked_add(4)?.checked_add(len));
    if bytes.is_some_and(|total| total <= SOURCE_FRAME_BATCH_BYTES) {
        Ok(())
    } else {
        Err(Error::UploadLimit)
    }
}

fn external_refs<'a>(
    objects: impl Iterator<Item = (ObjectId, u8, &'a [(ObjectId, u8)])>,
) -> Result<Vec<(ObjectId, u8)>> {
    let mut previous = BTreeMap::new();
    let mut external = BTreeMap::new();
    let mut references = 0;
    for (id, kind, edges) in objects {
        references += edges.len();
        if references > 65_536 {
            return Err(Error::Invalid("frame batch reference limit"));
        }
        // A previously unresolved reference to this frame was a forward reference.
        if previous.contains_key(&id) || external.contains_key(&id) {
            return Err(Error::UploadMembership);
        }
        for &(child, expected) in edges {
            if child == id {
                return Err(Error::UploadMembership);
            }
            if let Some(actual) = previous.get(&child) {
                if *actual != expected {
                    return Err(Error::UploadMembership);
                }
            } else if external
                .insert(child, expected)
                .is_some_and(|old| old != expected)
            {
                return Err(Error::UploadMembership);
            }
        }
        previous.insert(id, kind);
    }
    Ok(external.into_iter().collect())
}

impl Metadata {
    pub async fn reserve_source_frame_batch(
        &mut self,
        auth: &Authorization,
        upload: Uuid,
        store: &ManagedStore,
        objects: &[PreparedObject],
    ) -> Result<Vec<UploadTicket>> {
        if !(1..=SOURCE_BLOB_BATCH_OBJECTS).contains(&objects.len()) {
            return Err(Error::Invalid("source frame batch"));
        }
        check_size(objects.iter().map(PreparedObject::length))?;
        let external = external_refs(objects.iter().map(|o| (o.id(), o.kind(), o.references())))?;
        let mut order: Vec<_> = (0..objects.len()).collect();
        order.sort_unstable_by_key(|&i| objects[i].id());
        let sorted: Vec<_> = order.iter().map(|&i| &objects[i]).collect();
        let tickets = self
            .reserve_source_objects(
                auth,
                upload,
                store,
                &sorted,
                Purpose::Human,
                Some(&external),
            )
            .await?;
        let mut indexed: Vec<_> = order.into_iter().zip(tickets).collect();
        indexed.sort_unstable_by_key(|(index, _)| *index);
        Ok(indexed.into_iter().map(|(_, ticket)| ticket).collect())
    }

    pub async fn publish_source_frame_batch(
        &mut self,
        auth: &Authorization,
        tickets: &[UploadTicket],
        receipts: &[DurableObject],
    ) -> Result<()> {
        if !(1..=SOURCE_BLOB_BATCH_OBJECTS).contains(&tickets.len())
            || tickets.len() != receipts.len()
        {
            return Err(Error::ReceiptMismatch);
        }
        check_size(receipts.iter().map(|r| r.length() as usize))?;
        let external = external_refs(receipts.iter().map(|r| (r.id(), r.kind(), r.references())))?;
        let mut pairs: Vec<_> = tickets.iter().zip(receipts).collect();
        pairs.sort_unstable_by_key(|(ticket, _)| ticket.lease.key().id());
        let (tickets, receipts): (Vec<_>, Vec<_>) = pairs.into_iter().unzip();
        self.publish_source_objects(auth, &tickets, &receipts, Purpose::Human, Some(&external))
            .await
    }
}
