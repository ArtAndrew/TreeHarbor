use treeharbor_core::{Directory, Entry, EntryMode, EntryRef, Error, Name, Object};
use treeharbor_storage::{ManagedStore, PreparedObject, TenantId};

fn root() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(root.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    root
}
#[test]
fn old_generation_cleanup_cannot_remove_a_new_generation() {
    let root = root();
    let store = ManagedStore::open(root.path(), TenantId::new("one").unwrap(), "local-1").unwrap();
    let object = Object::Blob(b"same bytes".to_vec());
    let prepared = PreparedObject::new(&object).unwrap();
    let old = store.put(1, &prepared).unwrap();
    let new = store.put(2, &prepared).unwrap();
    assert_eq!(old.id(), new.id());
    store.remove_retired_generation(1, old.id()).unwrap();
    store.remove_retired_generation(1, old.id()).unwrap();
    assert!(store.get(1, old.id()).is_err());
    assert_eq!(store.get(2, new.id()).unwrap(), object);
    let extra = Object::Blob(b"another object".to_vec());
    let extra = store.put(1, &PreparedObject::new(&extra).unwrap()).unwrap();
    let batch = store
        .open_objects([(2, new.id()), (1, extra.id()), (2, new.id())])
        .unwrap();
    assert_eq!(batch[0].length(), batch[2].length());
    let actual: Vec<_> = batch.into_iter().map(|file| file.read().unwrap()).collect();
    assert_eq!(
        actual,
        [object.clone(), store.get(1, extra.id()).unwrap(), object]
    );
    assert!(matches!(
        store.open_objects([(2, new.id()), (1, old.id())]),
        Err(Error::MissingObject(id)) if id == old.id()
    ));
}
#[test]
fn receipts_bind_durable_bytes_type_edges_tenant_and_backend() {
    let root = root();
    let store = ManagedStore::open(root.path(), TenantId::new("one").unwrap(), "local-1").unwrap();
    let blob = PreparedObject::new(&Object::Blob(b"data".to_vec())).unwrap();
    let child = store.put(1, &blob).unwrap();
    let dir = Object::Directory(
        Directory::new(vec![Entry {
            name: Name::new(b"file".to_vec()).unwrap(),
            value: EntryRef {
                mode: EntryMode::File,
                target: child.id(),
            },
        }])
        .unwrap(),
    );
    let prepared = PreparedObject::new(&dir).unwrap();
    let receipt = store.put(4, &prepared).unwrap();
    assert_eq!(receipt.tenant(), "one");
    assert_eq!(receipt.backend(), "local-1");
    assert_eq!(receipt.generation(), 4);
    assert_eq!(receipt.kind(), 2);
    assert_eq!(receipt.length(), dir.encode().unwrap().len() as i64);
    assert_eq!(receipt.references(), &[(child.id(), 1)]);
    let other = ManagedStore::open(root.path(), TenantId::new("two").unwrap(), "local-1").unwrap();
    assert!(other.get(4, receipt.id()).is_err());
    assert!(store.put(0, &prepared).is_err());
}

#[test]
fn failed_batch_keeps_prior_names_and_replays_in_reservation_order() {
    let root = root();
    let store = ManagedStore::open(root.path(), TenantId::new("one").unwrap(), "local-1").unwrap();
    let first = PreparedObject::new(&Object::Blob(b"first".to_vec())).unwrap();
    let last = PreparedObject::new(&Object::Blob(b"last".to_vec())).unwrap();
    store.put(2, &last).unwrap();
    let hex = last.id().hex();
    let target = root
        .path()
        .join("managed-v1/2/objects/one")
        .join(&hex[..2])
        .join(&hex[2..]);
    std::fs::write(&target, b"damaged fixture").unwrap();
    let extra: Vec<_> = (0..32)
        .map(|byte| PreparedObject::new(&Object::Blob(vec![byte])).unwrap())
        .collect();
    let mut items = vec![(1, &first), (2, &first)];
    items.extend(extra.iter().map(|object| (1, object)));
    items.push((2, &last));
    assert!(store.put_batch(&items).is_err());
    assert_eq!(std::fs::read(&target).unwrap(), b"damaged fixture");
    assert_eq!(store.get(1, first.id()).unwrap().id().unwrap(), first.id());
    std::fs::remove_file(target).unwrap();
    let workers = std::sync::Barrier::new(2);
    let replay = || {
        workers.wait();
        let receipts = store.put_batch(&items).unwrap();
        for (receipt, &(generation, object)) in receipts.iter().zip(&items) {
            assert_eq!(
                (receipt.generation(), receipt.id()),
                (generation, object.id())
            );
            assert_eq!(
                store.get(generation, object.id()).unwrap().id().unwrap(),
                object.id()
            );
        }
        assert_eq!(receipts.len(), items.len());
    };
    std::thread::scope(|scope| {
        scope.spawn(replay);
        replay();
    });
    for generation in [1, 2] {
        let staging = root
            .path()
            .join(format!("managed-v1/{generation}/staging/one"));
        assert_eq!(std::fs::read_dir(staging).unwrap().count(), 0);
    }
}
