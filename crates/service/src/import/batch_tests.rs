use super::*;
use hyper::StatusCode;

#[test]
fn frame_reader_leaves_the_next_object_for_the_next_window() {
    use std::{fs, os::unix::fs::PermissionsExt};
    use treeharbor_storage::{LocalStore, TenantId};

    let dir = tempfile::tempdir().unwrap();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let store = LocalStore::open(dir.path(), &TenantId::new("batch-reader").unwrap()).unwrap();
    let small = Object::Blob(vec![7]);
    let large = Object::Blob(vec![8; source_batch::MAX_BYTES]);
    let first = store.put(&small).unwrap();
    let second = store.put(&large).unwrap();
    let missing = Object::Blob(vec![9]).id().unwrap();
    let ids = [first, second, missing];
    let frames = read_frames(&store, &ids, false).unwrap();
    assert_eq!(frames.len(), 2);
    for (frame, expected) in frames.iter().zip([small, large]) {
        assert!(frame.is_blob);
        assert_eq!(frame.id, expected.id().unwrap());
        assert_eq!(frame.frame, expected.encode().unwrap());
    }
    assert!(read_frames(&store, &ids[frames.len()..], false).is_err());
}

#[tokio::test]
async fn batch_hints_and_legacy_fallback_roundtrip_over_the_local_socket() {
    use bytes::Bytes;
    use http_body_util::{BodyExt, Full};
    use hyper::{Response, body::Incoming, header::HeaderValue, service::service_fn};
    use std::{convert::Infallible, fs, os::unix::fs::PermissionsExt};
    use treeharbor_metadata::{Scope, access::SecretToken};

    let dir = tempfile::tempdir_in("/tmp").unwrap();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let socket = dir.path().join("service.sock");
    let listener = tokio::net::UnixListener::bind(&socket).unwrap();
    fs::set_permissions(&socket, fs::Permissions::from_mode(0o600)).unwrap();
    let credential = Credential {
        scope: Scope::new("demo", Uuid::new_v4()).unwrap(),
        token: SecretToken::parse(&format!("thv1_{}", "12".repeat(32))).unwrap(),
    };
    let sender = UploadFrames {
        socket: &socket,
        credential: &credential,
        timeout: Duration::from_secs(5),
        upload: Uuid::new_v4(),
        purpose: Purpose::Human,
    };
    let cases: &[(&[&str], bool, usize)] = &[
        (&[], true, 32),
        (&["128"], true, 128),
        (&["128", "128"], true, 32),
        (&["128, 128"], true, 32),
        (&[], false, 1),
    ];
    for &(headers, has_route, expected) in cases {
        let mut frames: Vec<_> = (0..2)
            .map(|n| Object::Blob(vec![n]))
            .map(|obj| (obj.id().unwrap(), obj.encode().unwrap()))
            .collect();
        let mut limit = source_batch::LEGACY_MAX_OBJECTS;
        let peer = async {
            for _ in 0..if has_route { 1 } else { 3 } {
                let (stream, _) = listener.accept().await.unwrap();
                let service = service_fn(|request: hyper::Request<Incoming>| async move {
                    let path = request.uri().path().to_owned();
                    let body = request.into_body().collect().await.unwrap().to_bytes();
                    let (status, receipt) = if path.ends_with("/blobs") {
                        let objects = source_batch::decode(&body).unwrap();
                        assert_eq!(objects.len(), 2);
                        if has_route {
                            let ids: Vec<_> = objects.iter().map(|o| o.id().to_string()).collect();
                            (
                                StatusCode::OK,
                                json!({"version":1,"result":{"state":"stored","objects":ids}}),
                            )
                        } else {
                            (StatusCode::NOT_FOUND, json!({"error":{"code":"not_found"}}))
                        }
                    } else {
                        let id = ObjectId::hash_frame(&body).to_string();
                        assert!(!has_route && path.ends_with(&format!("/objects/{id}")));
                        (
                            StatusCode::OK,
                            json!({"version":1,"result":{"state":"stored","object":id}}),
                        )
                    };
                    let mut reply = Response::new(Full::new(Bytes::from(receipt.to_string())));
                    *reply.status_mut() = status;
                    for hint in headers {
                        reply.headers_mut().append(
                            source_batch::LIMIT_HEADER,
                            HeaderValue::from_str(hint).unwrap(),
                        );
                    }
                    Ok::<_, Infallible>(reply)
                });
                hyper::server::conn::http1::Builder::new()
                    .keep_alive(false)
                    .serve_connection(hyper_util::rt::TokioIo::new(stream), service)
                    .await
                    .unwrap();
            }
        };
        let ((), result) = tokio::time::timeout(Duration::from_secs(10), async {
            tokio::join!(peer, sender.flush(&mut frames, &mut limit))
        })
        .await
        .unwrap();
        assert!(result.unwrap().is_none() && frames.is_empty());
        assert_eq!(limit, expected);
    }
}

#[test]
fn batch_hints_are_bounded_and_cannot_override_a_bad_receipt() {
    let object = Object::Blob(vec![1]);
    let id = object.id().unwrap();
    let frames = vec![(id, object.encode().unwrap())];
    let mut headers = hyper::HeaderMap::new();
    let mut reply = Reply {
        status: StatusCode::OK,
        body: json!({"version":1,"result":{"state":"stored","objects":[id.to_string()]}}),
    };
    for (hint, expected) in [
        ("64", 64),
        ("256", 128),
        ("+128", 32),
        ("0", 32),
        ("-1", 32),
        ("", 32),
    ] {
        headers.insert(
            source_batch::LIMIT_HEADER,
            hyper::header::HeaderValue::from_static(hint),
        );
        assert!(
            matches!(batch_receipt(&reply, &headers, &frames), Ok(BatchReceipt::Stored { next_limit }) if next_limit == expected)
        );
    }
    headers.insert(source_batch::LIMIT_HEADER, 128_u16.into());
    reply.body["result"]["objects"] = json!([]);
    assert!(matches!(
        batch_receipt(&reply, &headers, &frames),
        Err(Error::Http)
    ));
    reply.body = json!({"error":{"code":"not_found"}});
    reply.status = StatusCode::SERVICE_UNAVAILABLE;
    assert!(matches!(
        batch_receipt(&reply, &headers, &frames),
        Ok(BatchReceipt::Rejected)
    ));
}

#[tokio::test]
async fn parallel_frame_pair_obeys_dependencies_and_stops_after_a_rejection() {
    use bytes::Bytes;
    use http_body_util::{BodyExt, Full};
    use hyper::{Response, body::Incoming, service::service_fn};
    use std::{convert::Infallible, fs, os::unix::fs::PermissionsExt};
    use treeharbor_core::Directory;
    use treeharbor_metadata::{Scope, access::SecretToken};
    use treeharbor_storage::{LocalStore, TenantId};

    let dir = tempfile::tempdir_in("/tmp").unwrap();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let store =
        Arc::new(LocalStore::open(dir.path(), &TenantId::new("parallel").unwrap()).unwrap());
    let root = store
        .put(&Object::Directory(Directory::new(vec![]).unwrap()))
        .unwrap();
    let left = store.put(&Object::Snapshot { root }).unwrap();
    let right = store
        .put(&Object::Snapshot {
            root: ObjectId::hash_frame(b"previously-enrolled-directory"),
        })
        .unwrap();
    let frames = read_frames(store.as_ref(), &[root, left, right], true).unwrap();
    assert!(!frames[0].independent_of(&frames[1]));
    assert!(!frames[1].independent_of(&frames[0]));
    assert!(frames[1].independent_of(&frames[2]));

    let socket = dir.path().join("service.sock");
    let listener = tokio::net::UnixListener::bind(&socket).unwrap();
    fs::set_permissions(&socket, fs::Permissions::from_mode(0o600)).unwrap();
    let credential = Credential {
        scope: Scope::new("demo", Uuid::new_v4()).unwrap(),
        token: SecretToken::parse(&format!("thv1_{}", "12".repeat(32))).unwrap(),
    };
    let sender = UploadFrames {
        socket: &socket,
        credential: &credential,
        upload: Uuid::new_v4(),
        timeout: Duration::from_secs(5),
        purpose: Purpose::Human,
    };
    let peer = async {
        // Hold the first receipt until the independent second PUT has arrived.
        let (one, _) = listener.accept().await.unwrap();
        let (two, _) = listener.accept().await.unwrap();
        let serve = |stream| async move {
            let handler = service_fn(|req: hyper::Request<Incoming>| async {
                let body = req.into_body().collect().await.unwrap().to_bytes();
                let id = ObjectId::hash_frame(&body);
                assert!(id == left || id == right);
                let (code, body) = if id == left {
                    (
                        StatusCode::CONFLICT,
                        json!({"error":{"code":"upload_state_changed"}}),
                    )
                } else {
                    (StatusCode::FORBIDDEN, json!({"error":{"code":"forbidden"}}))
                };
                let mut reply = Response::new(Full::new(Bytes::from(body.to_string())));
                *reply.status_mut() = code;
                Ok::<_, Infallible>(reply)
            });
            hyper::server::conn::http1::Builder::new()
                .keep_alive(false)
                .serve_connection(hyper_util::rt::TokioIo::new(stream), handler)
                .await
                .unwrap();
        };
        tokio::join!(serve(one), serve(two));
    };
    let retained = BTreeSet::new();
    let ((), result) = tokio::time::timeout(Duration::from_secs(5), async {
        tokio::join!(
            peer,
            sender.send_frames(vec![left, right, root], store, &retained, true)
        )
    })
    .await
    .unwrap();
    assert_eq!(result.unwrap().unwrap().status, StatusCode::FORBIDDEN);
}
