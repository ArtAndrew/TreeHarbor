use crate::{Error, Result};
use std::path::Path;
use treeharbor_core::Error as StoreError;
use treeharbor_storage::{DurableObject, ManagedStore, PreparedObject};

pub(super) struct BatchVolume {
    #[cfg(target_os = "linux")]
    guard: treeharbor_runtime::Volume,
    #[cfg(target_os = "linux")]
    failed: std::sync::Mutex<bool>,
}

impl BatchVolume {
    #[cfg(target_os = "linux")]
    pub(super) fn open(mount: &Path, root: &Path) -> Result<Self> {
        use std::{fs, os::unix::fs::MetadataExt};
        if !mount.is_absolute() || mount.canonicalize()? != mount || root.parent() != Some(mount) {
            return Err(Error::SourceVolume);
        }
        let guard = treeharbor_runtime::Volume::open(mount, root, u64::MAX)
            .map_err(|_| Error::SourceVolume)?;
        guard
            .dedicated_source_sync_fd()
            .map_err(|_| Error::SourceVolume)?;
        for item in fs::read_dir(mount)? {
            let item = item?;
            if item.path() != root
                && !(item.file_name() == "lost+found"
                    && item.file_type()?.is_dir()
                    && item.metadata()?.uid() == 0)
            {
                return Err(Error::SourceVolume);
            }
        }
        Ok(Self {
            guard,
            failed: std::sync::Mutex::new(false),
        })
    }

    #[cfg(not(target_os = "linux"))]
    pub(super) fn open(_: &Path, _: &Path) -> Result<Self> {
        Err(Error::SourceVolume)
    }

    pub(super) fn put_one(
        &self,
        store: &ManagedStore,
        generation: i64,
        object: &PreparedObject,
    ) -> treeharbor_core::Result<DurableObject> {
        self.checked(|_| store.put(generation, object))
    }

    #[cfg(target_os = "linux")]
    pub(super) fn put_batch(
        &self,
        store: &ManagedStore,
        items: &[(i64, &PreparedObject)],
    ) -> treeharbor_core::Result<Vec<DurableObject>> {
        self.checked(|fd| store.put_batch_on_volume(items, fd))
    }

    #[cfg(not(target_os = "linux"))]
    pub(super) fn put_batch(
        &self,
        _: &ManagedStore,
        _: &[(i64, &PreparedObject)],
    ) -> treeharbor_core::Result<Vec<DurableObject>> {
        Err(StoreError::Storage(
            "dedicated source volume requires Linux".into(),
        ))
    }

    #[cfg(target_os = "linux")]
    fn checked<T>(
        &self,
        write: impl FnOnce(&std::fs::File) -> treeharbor_core::Result<T>,
    ) -> treeharbor_core::Result<T> {
        // Duplicated mount descriptors share their errseq cursor. Keep both
        // barriers and the final identity check inside this critical section.
        let unavailable =
            || StoreError::Storage("source volume requires operator inspection".into());
        let mut failed = self.failed.lock().map_err(|_| unavailable())?;
        if *failed {
            return Err(unavailable());
        }
        let result = (|| {
            let fd = self
                .guard
                .dedicated_source_sync_fd()
                .map_err(|_| unavailable())?;
            let receipt = write(&fd)?;
            self.guard
                .dedicated_source_sync_fd()
                .map_err(|_| unavailable())?;
            Ok(receipt)
        })();
        if result.is_err() {
            // A later syncfs on the same descriptor may no longer report an
            // earlier writeback failure. Do not retry on this running backend.
            *failed = true;
        }
        result
    }

    #[cfg(not(target_os = "linux"))]
    fn checked<T>(
        &self,
        _: impl FnOnce(&std::fs::File) -> treeharbor_core::Result<T>,
    ) -> treeharbor_core::Result<T> {
        Err(StoreError::Storage(
            "dedicated source volume requires Linux".into(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normal_directory_cannot_enable_volume_writeback() {
        let parent = tempfile::tempdir().unwrap();
        let mount = parent.path().canonicalize().unwrap();
        let root = mount.join("objects");
        std::fs::create_dir(&root).unwrap();
        assert!(BatchVolume::open(&mount, &root).is_err());
    }
}
