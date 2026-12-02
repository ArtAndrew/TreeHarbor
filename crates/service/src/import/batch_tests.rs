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
    let frames = read_frames(&store, &ids).unwrap();
    assert_eq!(frames.len(), 2);
    for (frame, expected) in frames.iter().zip([small, large]) {
        assert!(frame.is_blob);
        assert_eq!(frame.id, expected.id().unwrap());
        assert_eq!(frame.frame, expected.encode().unwrap());
    }
    assert!(read_frames(&store, &ids[frames.len()..]).is_err());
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
                        let objects = source_batch::decode(&body, false).unwrap();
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
async fn unavailable_graph_route_replays_only_unacknowledged_frames_in_order() {
    use bytes::Bytes;
    use http_body_util::{BodyExt, Full};
    use hyper::{Response, body::Incoming, service::service_fn};
    use std::{convert::Infallible, fs, os::unix::fs::PermissionsExt};
    use treeharbor_core::{Directory, Entry, EntryMode, EntryRef, Name};
    use treeharbor_metadata::{Scope, access::SecretToken};
    use treeharbor_storage::{LocalStore, TenantId};

    let dir = tempfile::tempdir_in("/tmp").unwrap();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let socket = dir.path().join("service.sock");
    let listener = tokio::net::UnixListener::bind(&socket).unwrap();
    fs::set_permissions(&socket, fs::Permissions::from_mode(0o600)).unwrap();
    let store = Arc::new(LocalStore::open(dir.path(), &TenantId::new("demo").unwrap()).unwrap());
    let n = source_batch::MAX_OBJECTS;
    let mut ids: Vec<_> = (0..=n)
        .map(|index| {
            store
                .put(&Object::Blob(index.to_be_bytes().to_vec()))
                .unwrap()
        })
        .collect();
    let directory = Directory::new(vec![Entry {
        name: Name::new(b"file".to_vec()).unwrap(),
        value: EntryRef {
            mode: EntryMode::File,
            target: ids[n],
        },
    }])
    .unwrap();
    ids.push(store.put(&Object::Directory(directory)).unwrap());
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
    let peer = async {
        for request_index in 0..4 {
            let (stream, _) = listener.accept().await.unwrap();
            let expected = &ids;
            let service = service_fn(|request: hyper::Request<Incoming>| async move {
                let path = request.uri().path().to_owned();
                let body = request.into_body().collect().await.unwrap().to_bytes();
                let (status, receipt) = match request_index {
                    0 | 1 => {
                        assert!(path.ends_with("/frames"));
                        let objects = source_batch::decode(&body, true).unwrap();
                        let actual: Vec<_> = objects.iter().map(|object| object.id()).collect();
                        if request_index == 0 {
                            assert_eq!(actual, expected[..n]);
                            let ids: Vec<_> = actual.iter().map(ToString::to_string).collect();
                            (
                                StatusCode::OK,
                                json!({"version":1,"result":{"state":"stored","objects":ids}}),
                            )
                        } else {
                            assert_eq!(actual, expected[n..]);
                            (StatusCode::NOT_FOUND, json!({"error":{"code":"not_found"}}))
                        }
                    }
                    _ => {
                        let id = expected[n + request_index - 2];
                        assert!(path.ends_with(&format!("/objects/{id}")));
                        assert_eq!(ObjectId::hash_frame(&body), id);
                        (
                            StatusCode::OK,
                            json!({"version":1,"result":{"state":"stored","object":id.to_string()}}),
                        )
                    }
                };
                let mut reply = Response::new(Full::new(Bytes::from(receipt.to_string())));
                *reply.status_mut() = status;
                Ok::<_, Infallible>(reply)
            });
            hyper::server::conn::http1::Builder::new()
                .keep_alive(false)
                .serve_connection(hyper_util::rt::TokioIo::new(stream), service)
                .await
                .unwrap();
        }
    };
    let retained = BTreeSet::new();
    let (_, reply) = tokio::time::timeout(Duration::from_secs(10), async {
        tokio::join!(peer, sender.send_graph(ids.clone(), store, &retained))
    })
    .await
    .unwrap();
    assert!(reply.unwrap().is_none());
}
