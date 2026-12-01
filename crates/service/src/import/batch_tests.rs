use super::*;
use hyper::StatusCode;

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
