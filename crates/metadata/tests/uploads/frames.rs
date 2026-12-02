use super::*;
use std::collections::{BTreeMap, BTreeSet};
use treeharbor_core::{GitOid, GitOrigin};

fn prepare(objects: &[Object]) -> Vec<PreparedObject> {
    objects
        .iter()
        .map(|o| PreparedObject::new(o).unwrap())
        .collect()
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL; runs in database CI"]
async fn mixed_frames_preserve_native_edges_git_origin_and_replay_after_restart() {
    let (schema, scope, mut db) = setup().await;
    let (_, auth) = actor(&mut db, &scope, "human").await;
    let (_dir, store) = store(&scope);
    let upload = start(&mut db, &auth).await;
    let mut objects = graph();
    let raw_commit = Object::Blob(b"original Git commit body".to_vec());
    let git = GitOid::Sha1([0x42; 20]);
    let Object::NativeCommit(commit) = objects.last_mut().unwrap() else {
        panic!()
    };
    commit.git_origin = Some(Box::new(GitOrigin {
        oid: git,
        raw: raw_commit.id().unwrap(),
    }));
    objects.insert(0, raw_commit);
    let frames = prepare(&objects);
    let parent = frames.last().unwrap();
    let tickets = db
        .reserve_source_frame_batch(&auth, upload, &store, &frames)
        .await
        .unwrap();
    let writes: Vec<_> = tickets
        .iter()
        .zip(&frames)
        .map(|(ticket, obj)| (ticket.generation(), obj))
        .collect();
    let mut receipts = store.put_batch(&writes).unwrap();
    // Interchange two independent blobs so the received graph is still topologically ordered.
    receipts.swap(0, 1);
    assert!(matches!(
        db.publish_source_frame_batch(&auth, &tickets, &receipts)
            .await,
        Err(Error::ReceiptMismatch)
    ));
    let raw = connection(&schema).await;
    let counts = raw.query_one(
        "SELECT (SELECT count(*) FROM th_source_upload_items WHERE complete), (SELECT count(*) FROM th_object_edges), (SELECT count(*) FROM th_objects WHERE state='live')", &[]
    ).await.unwrap();
    assert_eq!(
        (
            counts.get::<_, i64>(0),
            counts.get::<_, i64>(1),
            counts.get::<_, i64>(2)
        ),
        (0, 0, 0)
    );

    receipts.swap(0, 1);
    db.publish_source_frame_batch(&auth, &tickets, &receipts)
        .await
        .unwrap();
    drop(db);
    let mut db = Metadata::new(connection(&schema).await).await.unwrap();
    let replay = db
        .reserve_source_frame_batch(&auth, upload, &store, &frames)
        .await
        .unwrap();
    db.publish_source_frame_batch(&auth, &replay, &receipts)
        .await
        .unwrap();

    let status = db.source_upload_status(&auth, upload).await.unwrap();
    assert_eq!(status["reserved_objects"], frames.len());
    assert_eq!(
        status["reserved_bytes"],
        frames.iter().map(PreparedObject::length).sum::<usize>()
    );
    let generations: BTreeMap<_, _> = writes
        .iter()
        .map(|(gen_id, obj)| (obj.id(), *gen_id))
        .collect();
    let mut expected = BTreeSet::new();
    for frame in &frames {
        for (child, _) in frame.references() {
            expected.insert((
                frame.id().as_bytes().to_vec(),
                generations[&frame.id()],
                child.as_bytes().to_vec(),
                generations[child],
            ));
        }
    }
    let edges: BTreeSet<_> = raw
        .query(
            "SELECT parent,parent_generation,child,child_generation FROM th_object_edges",
            &[],
        )
        .await
        .unwrap()
        .into_iter()
        .map(|row| {
            (
                row.get::<_, Vec<u8>>(0),
                row.get::<_, i64>(1),
                row.get::<_, Vec<u8>>(2),
                row.get::<_, i64>(3),
            )
        })
        .collect();
    assert_eq!(edges, expected);
    let item = raw.query_one(
        "SELECT snapshot,git_origin FROM th_source_upload_items WHERE upload=$1 AND digest=$2 AND complete",
        &[&upload, &parent.id().as_bytes().as_slice()],
    ).await.unwrap();
    assert_eq!(
        item.get::<_, Vec<u8>>(0),
        parent.commit_snapshot().unwrap().as_bytes().as_slice()
    );
    assert_eq!(item.get::<_, String>(1), RevisionRef::Git(git).to_string());
    let ctx = auth.context("mixed-batch-finish".into(), Authority::Standalone, 1);
    let receipt = db
        .finish_source_upload(&ctx, upload, parent.id())
        .await
        .unwrap();
    assert_eq!(
        receipt,
        db.finish_source_upload(&ctx, upload, parent.id())
            .await
            .unwrap()
    );
    cleanup(&schema).await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL; runs in database CI"]
async fn mixed_frames_enforce_session_membership_dependency_order_kind_and_budget() {
    let (schema, scope, mut db) = setup().await;
    let (_, auth) = actor(&mut db, &scope, "human").await;
    let (_dir, store) = store(&scope);
    let graph = graph();
    let frames = prepare(&graph);
    let foreign = start(&mut db, &auth).await;
    put(&mut db, &auth, foreign, &store, &graph[0]).await;
    let upload = start(&mut db, &auth).await;
    // The dependency already exists in the tenant's catalog under the other session.
    assert!(matches!(
        db.reserve_source_frame_batch(&auth, upload, &store, &frames[1..])
            .await,
        Err(Error::UploadMembership)
    ));
    let mut reverse = prepare(&graph[..2]);
    reverse.swap(0, 1);
    assert!(
        db.reserve_source_frame_batch(&auth, upload, &store, &reverse)
            .await
            .is_err()
    );
    let typed = Object::Directory(
        Directory::new(vec![Entry {
            name: Name::new(b"subdir".to_vec()).unwrap(),
            value: EntryRef {
                mode: EntryMode::Directory,
                target: frames[0].id(),
            },
        }])
        .unwrap(),
    );
    let wrong = vec![
        PreparedObject::new(&graph[0]).unwrap(),
        PreparedObject::new(&typed).unwrap(),
    ];
    assert!(matches!(
        db.reserve_source_frame_batch(&auth, upload, &store, &wrong)
            .await,
        Err(Error::UploadMembership)
    ));
    let quota = Uuid::new_v4();
    db.begin_source_upload(
        &auth.context("frame-budget".into(), Authority::Standalone, 1),
        "local-1",
        quota,
        &UploadLimits {
            objects: (frames.len() - 1) as i64,
            ..limits()
        },
    )
    .await
    .unwrap();
    assert!(matches!(
        db.reserve_source_frame_batch(&auth, quota, &store, &frames)
            .await,
        Err(Error::UploadLimit)
    ));
    for id in [upload, quota] {
        let status = db.source_upload_status(&auth, id).await.unwrap();
        assert_eq!(status["reserved_objects"], 0);
        assert_eq!(status["reserved_bytes"], 0);
    }
    let raw = connection(&schema).await;
    let counts = raw.query_one("SELECT (SELECT count(*) FROM th_source_upload_items), (SELECT count(*) FROM th_object_holds), (SELECT count(*) FROM th_objects)", &[]).await.unwrap();
    assert_eq!(
        (
            counts.get::<_, i64>(0),
            counts.get::<_, i64>(1),
            counts.get::<_, i64>(2)
        ),
        (1, 1, 1)
    );
    // Enrolling the existing blob in this batch supplies the missing membership.
    let tickets = db
        .reserve_source_frame_batch(&auth, upload, &store, &frames)
        .await
        .unwrap();
    let writes: Vec<_> = tickets
        .iter()
        .zip(&frames)
        .map(|(t, o)| (t.generation(), o))
        .collect();
    db.publish_source_frame_batch(&auth, &tickets, &store.put_batch(&writes).unwrap())
        .await
        .unwrap();
    db.finish_source_upload(
        &auth.context("shared-frame-finish".into(), Authority::Standalone, 1),
        upload,
        frames.last().unwrap().id(),
    )
    .await
    .unwrap();
    cleanup(&schema).await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL; runs in database CI"]
async fn mixed_frames_cannot_publish_against_a_replaced_child_generation() {
    let (schema, scope, mut db) = setup().await;
    let (_, auth) = actor(&mut db, &scope, "human").await;
    let (_dir, store) = store(&scope);
    let graph = graph();
    let frames = prepare(&graph);
    let upload = start(&mut db, &auth).await;
    put(&mut db, &auth, upload, &store, &graph[0]).await;
    let parents = &frames[1..];
    let tickets = db
        .reserve_source_frame_batch(&auth, upload, &store, parents)
        .await
        .unwrap();
    let writes: Vec<_> = tickets
        .iter()
        .zip(parents)
        .map(|(t, o)| (t.generation(), o))
        .collect();
    let receipts = store.put_batch(&writes).unwrap();
    let child = db
        .reserve_object(&store, &frames[0], Uuid::new_v4(), 60)
        .await
        .unwrap();
    db.release_object_hold(&child).await.unwrap();
    let raw = connection(&schema).await;
    raw.execute("UPDATE th_object_holds SET expires_at=clock_timestamp()-interval '1 second' WHERE digest=$1", &[&frames[0].id().as_bytes().as_slice()]).await.unwrap();
    let retired = db.try_retire_object(child.key(), 0).await.unwrap().unwrap();
    db.finish_retirement(&store, &retired).await.unwrap();
    let other = start(&mut db, &auth).await;
    put(&mut db, &auth, other, &store, &graph[0]).await;
    assert!(
        db.publish_source_frame_batch(&auth, &tickets, &receipts)
            .await
            .is_err()
    );
    let counts = raw.query_one("SELECT (SELECT count(*) FROM th_object_edges), (SELECT count(*) FROM th_source_upload_items WHERE upload=$1 AND complete)", &[&upload]).await.unwrap();
    assert_eq!((counts.get::<_, i64>(0), counts.get::<_, i64>(1)), (0, 1));
    cleanup(&schema).await;
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL; runs in database CI"]
async fn mixed_frames_recheck_external_generation_after_waiting_for_catalog_lock() {
    use std::time::Duration;

    let (schema, scope, mut db) = setup().await;
    let (_, auth) = actor(&mut db, &scope, "human").await;
    let (_dir, store) = store(&scope);
    let graph = graph();
    let frames = prepare(&graph[..2]);
    let upload = start(&mut db, &auth).await;
    put(&mut db, &auth, upload, &store, &graph[0]).await;
    let tickets = db
        .reserve_source_frame_batch(&auth, upload, &store, &frames[1..])
        .await
        .unwrap();
    let receipts = store
        .put_batch(&[(tickets[0].generation(), &frames[1])])
        .unwrap();
    let child = frames[0].id().as_bytes().to_vec();
    let mut blocker = connection(&schema).await;
    let gate = blocker.transaction().await.unwrap();
    let generation: i64 = gate
        .query_one(
            "SELECT generation FROM th_objects WHERE tenant=$1 AND digest=$2 FOR UPDATE",
            &[&scope.tenant(), &child],
        )
        .await
        .unwrap()
        .get(0);

    let client = connection(&schema).await;
    let pid: i32 = client
        .query_one("SELECT pg_backend_pid()", &[])
        .await
        .unwrap()
        .get(0);
    let mut publisher = Metadata::new(client).await.unwrap();
    let task = tokio::spawn(async move {
        publisher
            .publish_source_frame_batch(&auth, &tickets, &receipts)
            .await
    });
    let reader = connection(&schema).await;
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let blocked: bool = reader
                .query_one("SELECT cardinality(pg_blocking_pids($1)) > 0", &[&pid])
                .await
                .unwrap()
                .get(0);
            if blocked {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("publisher must wait for the child's catalogue row");

    // Install a replacement generation while the publisher is waiting. The
    // old upload still owns only the old generation, even for identical bytes.
    store.put(generation + 1, &frames[0]).unwrap();
    gate.execute(
        "DELETE FROM th_object_holds WHERE tenant=$1 AND digest=$2",
        &[&scope.tenant(), &child],
    )
    .await
    .unwrap();
    gate.execute(
        "UPDATE th_objects SET generation=generation+1 WHERE tenant=$1 AND digest=$2",
        &[&scope.tenant(), &child],
    )
    .await
    .unwrap();
    gate.commit().await.unwrap();
    assert!(matches!(task.await.unwrap(), Err(Error::UploadMembership)));
    let counts = reader.query_one(
        "SELECT (SELECT count(*) FROM th_object_edges), (SELECT count(*) FROM th_source_upload_items WHERE upload=$1 AND complete)",
        &[&upload],
    ).await.unwrap();
    assert_eq!((counts.get::<_, i64>(0), counts.get::<_, i64>(1)), (0, 1));
    cleanup(&schema).await;
}
