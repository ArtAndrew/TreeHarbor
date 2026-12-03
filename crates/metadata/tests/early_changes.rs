mod common;

use serde_json::json;
use treeharbor_git_bridge::early::GitPathProof;
use treeharbor_metadata::access::{Authorization, Permission, PrincipalKind};
use treeharbor_metadata::early_changes::{EarlyTasks, SavedPair};
use treeharbor_metadata::{Authority, Error, Metadata, Scope};
use uuid::Uuid;

const BASE: &str = "git:sha1:01c1da9c80a0f3bf9ed134927619fab75c2f1ff4";
const ORIGINAL: &str = "626173650a";
const ROOT: &str = "c06ce72265709ac9db008315e43a80480b2c4eae";
const COMMIT: &str = "7472656520633036636537323236353730396163396462303038333135653433613830343830623263346561650a617574686f722054203c74406578616d706c652e6f72673e2031202b303030300a636f6d6d69747465722054203c74406578616d706c652e6f72673e2031202b303030300a0a626173650a";
const DIR: &str = "313030363434206e6f746500df967b96a579e45a18b8251732d16804b2e56a55";

fn ids() -> [Uuid; 8] {
    std::array::from_fn(|_| Uuid::new_v4())
}
fn pair(ids: &[Uuid; 8], first: &str, second: &str) -> treeharbor_metadata::Result<SavedPair> {
    let task = |i: usize, bytes: &str| {
        json!({
            "workspace":ids[i],"run":ids[i+1],"upload":ids[i+2],"changeset":ids[i+3],
            "mode":"100644","edited_hex":bytes
        })
    };
    let tasks: EarlyTasks =
        serde_json::from_value(json!({"a":task(0,first),"b":task(4,second)})).unwrap();
    SavedPair::verify(
        BASE.into(),
        "note".into(),
        "100644".into(),
        ORIGINAL.into(),
        tasks,
        GitPathProof {
            commit_hex: COMMIT.into(),
            trees_hex: vec![DIR.into()],
        },
    )
}

#[test]
fn both_proofs_edits_and_disjoint_identities_are_required() {
    let mut identities = ids();
    pair(&identities, "410a", "420a").unwrap();
    assert!(pair(&identities, "410a", ORIGINAL).is_err());
    assert!(pair(&identities, "410a", "x0").is_err());
    identities[7] = identities[1];
    assert!(pair(&identities, "410a", "420a").is_err());
}

async fn writer(db: &mut Metadata, scope: &Scope, user: &str) -> (Authorization, Authorization) {
    let permissions = [Permission::WorkspaceWrite, Permission::ChangeWrite];
    db.provision_principal(scope.tenant(), user, PrincipalKind::Agent, "operator")
        .await
        .unwrap();
    db.set_repository_access(scope, user, &permissions, "operator")
        .await
        .unwrap();
    let token = db
        .issue_repository_token(scope, user, &permissions, 3600, "operator")
        .await
        .unwrap();
    let ch = db
        .authorize(&token.secret, scope, Permission::ChangeWrite)
        .await
        .unwrap();
    let ws = db
        .authorize(&token.secret, scope, Permission::WorkspaceWrite)
        .await
        .unwrap();
    (ch, ws)
}

#[tokio::test]
#[ignore = "requires disposable PostgreSQL; runs in database CI"]
async fn committed_pair_recovers_without_native_history_and_preserves_permissions_and_epoch() {
    let (schema, old, mut db) = common::setup().await;
    let s = Scope::new(old.tenant(), Uuid::new_v4()).unwrap();
    db.create_repository(&s, Authority::Connected)
        .await
        .unwrap();
    let (ch, ws) = writer(&mut db, &s, "alice").await;
    let (other_change, other_ws) = writer(&mut db, &s, "bob").await;
    let identities = ids();
    let saved = pair(&identities, "410a", "420a").unwrap();
    assert!(matches!(
        db.save_early_pair(&ch, &ws, 2, &saved).await,
        Err(Error::Fenced)
    ));
    let receipt = db.save_early_pair(&ch, &ws, 1, &saved).await.unwrap();
    assert_eq!(receipt["state"], "awaiting_base");
    assert_eq!(receipt["tree"], ROOT);
    assert!(receipt.get("original_hex").is_none());
    assert_ne!(
        receipt["tasks"]["a"]["result_tree"],
        receipt["tasks"]["b"]["result_tree"]
    );
    assert!(matches!(
        db.change_version(&s, identities[3], 1).await,
        Err(Error::NotFound)
    ));
    assert!(matches!(
        db.change_version(&s, identities[3], 0).await,
        Err(Error::NotFound)
    ));

    let queue_cmd = treeharbor_metadata::integration::Command {
        key: "early-queue".into(),
        epoch: 1,
    };
    assert!(matches!(
        db.enqueue_native_change(&ch, &queue_cmd, Uuid::new_v4(), "main", identities[3], 0)
            .await,
        Err(Error::Invalid("change version"))
    ));
    let preview = treeharbor_metadata::github::ProjectionSpec {
        changeset: identities[3].to_string(),
        version: 0,
        title: "Early change".into(),
        ttl_seconds: 60,
    };
    assert!(preview.validate().is_err());

    let spec = treeharbor_metadata::api_runs::ApiRunSpec {
        workspace: identities[0],
        run: identities[1],
        base: treeharbor_core::RevisionRef::Native(treeharbor_core::ObjectId::from_bytes([7; 32])),
        profile: *treeharbor_core::SourceProfile::full().id().as_bytes(),
        agent: "agent".into(),
        task: "example".into(),
    };
    assert!(matches!(
        db.create_api_run(
            &ws.context("wrong-import".into(), Authority::Connected, 1),
            &spec
        )
        .await,
        Err(Error::VersionConflict)
    ));
    assert!(matches!(
        db.create_api_run(
            &other_ws.context("wrong-owner".into(), Authority::Connected, 1),
            &spec
        )
        .await,
        Err(Error::VersionConflict)
    ));

    // Drop the writer and reconnect with fresh database connections.
    drop(db);
    let mut db = Metadata::new(common::connection(&schema).await)
        .await
        .unwrap();
    let recovered = db
        .read_early_pair(&ch, &ws, 1, identities[7])
        .await
        .unwrap();
    assert_eq!(recovered["original_hex"], ORIGINAL);
    assert_eq!(recovered["tasks"]["a"]["edited_hex"], "410a");
    assert_eq!(recovered["tasks"]["b"]["edited_hex"], "420a");
    assert_eq!(
        db.save_early_pair(&ch, &ws, 1, &saved).await.unwrap(),
        receipt
    );
    assert!(matches!(
        db.save_early_pair(&ch, &ws, 1, &pair(&identities, "430a", "420a").unwrap())
            .await,
        Err(Error::IdempotencyConflict)
    ));
    assert!(matches!(
        db.read_early_pair(&other_change, &other_ws, 1, identities[3])
            .await,
        Err(Error::NotFound)
    ));
    assert!(
        db.read_early_pair(&ch, &other_ws, 1, identities[3])
            .await
            .is_err()
    );
    assert!(matches!(
        db.save_early_pair(&other_change, &other_ws, 1, &saved)
            .await,
        Err(Error::IdempotencyConflict)
    ));

    // Lane B collides after attempting a fresh lane A. The entire pair rolls back.
    let mut collision = ids();
    collision[7] = identities[7];
    assert!(matches!(
        db.save_early_pair(&ch, &ws, 1, &pair(&collision, "410a", "420a").unwrap())
            .await,
        Err(Error::VersionConflict)
    ));
    let raw = common::connection(&schema).await;
    let totals = raw
        .query_one(
            "SELECT (SELECT count(*) FROM th_changesets),
        (SELECT count(*) FROM th_change_versions),(SELECT count(*) FROM th_bases)",
            &[],
        )
        .await
        .unwrap();
    assert_eq!(
        (
            totals.get::<_, i64>(0),
            totals.get::<_, i64>(1),
            totals.get::<_, i64>(2)
        ),
        (2, 0, 0)
    );

    // Fill the bounded outstanding allowance using the same public admission path.
    for _ in 1..128 {
        db.save_early_pair(&ch, &ws, 1, &pair(&ids(), "41", "42").unwrap())
            .await
            .unwrap();
    }
    let next = pair(&ids(), "61", "62").unwrap();
    assert!(matches!(
        db.save_early_pair(&ch, &ws, 1, &next).await,
        Err(Error::UploadLimit)
    ));
    assert_eq!(
        db.save_early_pair(&ch, &ws, 1, &saved).await.unwrap(),
        receipt
    );
    db.save_early_pair(&other_change, &other_ws, 1, &next)
        .await
        .unwrap();

    raw.execute(
        "UPDATE th_repositories SET epoch=2 WHERE tenant=$1 AND repository=$2",
        &[&s.tenant(), &s.repository()],
    )
    .await
    .unwrap();
    assert!(matches!(
        db.read_early_pair(&ch, &ws, 1, identities[3]).await,
        Err(Error::Fenced)
    ));
    assert!(matches!(
        db.read_early_pair(&ch, &ws, 2, identities[3]).await,
        Err(Error::NotFound)
    ));
    db.save_early_pair(&ch, &ws, 2, &pair(&ids(), "61", "62").unwrap())
        .await
        .unwrap();

    raw.execute(
        "INSERT INTO th_operations(tenant,repository,key,request_digest,principal,kind,result)
        VALUES($1,$2,'test-restore',$3,'restore-quarantine','restore.quarantine.v1','{}')",
        &[&s.tenant(), &s.repository(), &vec![0u8; 32]],
    )
    .await
    .unwrap();
    assert!(matches!(
        db.save_early_pair(&ch, &ws, 2, &pair(&ids(), "61", "62").unwrap())
            .await,
        Err(Error::Fenced)
    ));
    db.set_repository_access(&s, "alice", &[Permission::ChangeWrite], "operator")
        .await
        .unwrap();
    assert!(
        db.read_early_pair(&ch, &ws, 2, identities[3])
            .await
            .is_err()
    );
    common::cleanup(&schema).await;
}
