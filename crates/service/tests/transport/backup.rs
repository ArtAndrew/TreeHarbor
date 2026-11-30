use super::*;
use std::{collections::BTreeMap, path::Path, process::Stdio};

fn create_backup(f: &Fixture, output: &Path, dump: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_treeharbor"));
    cmd.args(["backup", "create", "--writers-stopped", "--config"])
        .arg(&f.config_path)
        .arg("--output")
        .arg(output)
        .arg("--pg-dump")
        .arg(dump)
        .arg("--state")
        .arg(&f.credential_path)
        .args(["--timeout-seconds", "30"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if f.dir.path().join("task.json").exists() {
        cmd.arg("--state").arg(f.dir.path().join("task.json"));
    }
    cmd
}
fn ok(output: Output) -> Value {
    successful_json(output)["result"].clone()
}
fn successful_json(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}
fn save_proposal(f: &mut Fixture, base: RevisionRef) -> Value {
    f.admin_ok(&[
        "access-set",
        "--tenant",
        f.scope.tenant(),
        "--repository",
        &f.scope.repository().to_string(),
        "--principal",
        "agent-a",
        "--permission",
        "read",
        "--permission",
        "workspace.write",
        "--permission",
        "change.write",
    ]);
    f.credential_path = f.dir.path().join("writer.json");
    f.admin_ok(&[
        "token-issue",
        "--tenant",
        f.scope.tenant(),
        "--repository",
        &f.scope.repository().to_string(),
        "--principal",
        "agent-a",
        "--permission",
        "read",
        "--permission",
        "workspace.write",
        "--permission",
        "change.write",
        "--output",
        f.credential_path.to_str().unwrap(),
    ]);
    let profile = ok(f.cli(&[
        "profile-put",
        "--key",
        "backup-profile",
        "--authority",
        "standalone",
        "--epoch",
        "1",
        "--full",
    ]));
    ok(f.cli(&[
        "workspace-create",
        "--key",
        "unassigned-at-backup",
        "--authority",
        "standalone",
        "--epoch",
        "1",
        "--workspace",
        &Uuid::new_v4().to_string(),
        "--base",
        &base.to_string(),
        "--profile-digest",
        profile["profile_digest"].as_str().unwrap(),
    ]));
    let task = ok(f.cli(&[
        "api-run-new",
        "--state",
        f.dir.path().join("task.json").to_str().unwrap(),
        "--base",
        &base.to_string(),
        "--authority",
        "standalone",
        "--epoch",
        "1",
        "--profile-digest",
        profile["profile_digest"].as_str().unwrap(),
        "--agent",
        "backup-test",
        "--task",
        "preserve-proposal",
    ]));
    let upload = Uuid::new_v4().to_string();
    ok(f.cli(&[
        "change-begin",
        "--key",
        "backup-upload",
        "--authority",
        "standalone",
        "--epoch",
        "1",
        "--upload",
        &upload,
        "--run",
        task["run"].as_str().unwrap(),
        "--generation",
        "1",
    ]));
    let file = f.dir.path().join("proposal-bytes");
    files::write_private(&file, b"accepted source survives restore\n").unwrap();
    let blob = ok(f.cli(&[
        "change-put",
        "--upload",
        &upload,
        "--file",
        file.to_str().unwrap(),
    ]));
    let operations = json!([{"path_hex":"66696c652e747874","expected":null,"replacement":{"mode":33188,"object":blob["object"]}}]);
    let manifest = f.dir.path().join("operations.json");
    files::write_private(&manifest, operations.to_string().as_bytes()).unwrap();
    let accepted = ok(f.cli(&[
        "change-submit",
        "--key",
        "backup-submit",
        "--authority",
        "standalone",
        "--epoch",
        "1",
        "--upload",
        &upload,
        "--changeset",
        &Uuid::new_v4().to_string(),
        "--operations",
        manifest.to_str().unwrap(),
    ]));
    assert_eq!(accepted["state"], "accepted");
    accepted
}
fn verify(backup: &Path, digest: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_treeharbor"))
        .args(["backup", "verify", "--backup"])
        .arg(backup)
        .args(["--manifest-sha256", digest])
        .output()
        .unwrap()
}
async fn snapshot(
    client: &tokio_postgres::Client,
    schema: &str,
) -> (BTreeMap<String, Value>, Value) {
    let tables = client
        .query(
            "SELECT tablename::text FROM pg_tables WHERE schemaname::text=$1 ORDER BY tablename",
            &[&schema],
        )
        .await
        .unwrap();
    let mut data = BTreeMap::new();
    for table in tables {
        let name: String = table.get(0);
        assert!(
            name.bytes()
                .all(|c| c.is_ascii_lowercase() || c == b'_' || c.is_ascii_digit())
        );
        let value:Value=client.query_one(&format!("SELECT coalesce(jsonb_agg(to_jsonb(r) ORDER BY to_jsonb(r)::text),'[]') FROM {schema}.{name} r"),&[]).await.unwrap().get(0);
        data.insert(name, value);
    }
    let sequences:Value=client.query_one("SELECT coalesce(jsonb_agg(jsonb_build_array(sequencename,last_value) ORDER BY sequencename),'[]') FROM pg_sequences WHERE schemaname::text=$1",&[&schema]).await.unwrap().get(0);
    (data, sequences)
}
async fn connected_quarantine_fixture(f: &Fixture) -> (Scope, Uuid) {
    use treeharbor_metadata::access::{Permission as P, PrincipalKind as K};
    use treeharbor_metadata::github::{BindingSpec, Command as GitHubCommand, Observation};
    let mut session = Database::new(f.config.clone())
        .unwrap()
        .connect(true)
        .await
        .unwrap();
    let db = &mut session.metadata;
    let scope = Scope::new(f.scope.tenant(), Uuid::new_v4()).unwrap();
    db.create_repository(&scope, Authority::Connected)
        .await
        .unwrap();
    db.provision_principal(scope.tenant(), "backup-node", K::Node, "test")
        .await
        .unwrap();
    let mut identities = Vec::new();
    for (name, kind, permission) in [
        ("backup-owner", K::Human, P::RepositoryWrite),
        ("bridge", K::Bridge, P::HostRead),
    ] {
        db.provision_principal(scope.tenant(), name, kind, "test")
            .await
            .unwrap();
        db.set_repository_access(&scope, name, &[permission], "test")
            .await
            .unwrap();
        let token = db
            .issue_repository_token(&scope, name, &[permission], 3600, "test")
            .await
            .unwrap();
        identities.push(
            db.authorize(&token.secret, &scope, permission)
                .await
                .unwrap(),
        );
    }
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../metadata/tests/fixtures/github-bind-v1.json"
    ))
    .unwrap();
    let spec: BindingSpec = serde_json::from_value(fixture["specification"].clone()).unwrap();
    let binding = Uuid::new_v4();
    let probe = Uuid::new_v4();
    let cmd = |key: &str| GitHubCommand {
        key: key.into(),
        epoch: 1,
    };
    db.bind_github(&identities[0], &cmd("backup-bind"), binding, &spec)
        .await
        .unwrap();
    db.begin_github_probe(&identities[1], &cmd("backup-probe"), binding, probe)
        .await
        .unwrap();
    // A declared metadata fixture, not a live provider reconciliation result.
    let observed: Observation = serde_json::from_str(include_str!(
        "../../../integrations-github/tests/fixtures/probe-v1.json"
    ))
    .unwrap();
    db.finish_github_probe(
        &identities[1],
        &cmd("backup-observe"),
        binding,
        probe,
        &observed,
    )
    .await
    .unwrap();
    let channel = serde_json::from_value(
        json!({"binding":binding,"max_events":8,"max_bytes":8192,"max_aliases":2}),
    )
    .unwrap();
    db.create_github_event_channel(
        &identities[0],
        &cmd("backup-channel"),
        Uuid::new_v4(),
        &channel,
    )
    .await
    .unwrap();
    (scope, binding)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires disposable PostgreSQL and actual matching pg_dump/pg_restore executables"]
async fn cold_backup_restores_metadata_and_native_source_and_refuses_unsafe_inputs() {
    let dump = PathBuf::from(
        std::env::var_os("TH_TEST_PG_DUMP").expect("set TH_TEST_PG_DUMP to actual pg_dump"),
    );
    let restore = PathBuf::from(
        std::env::var_os("TH_TEST_PG_RESTORE")
            .expect("set TH_TEST_PG_RESTORE to actual pg_restore"),
    );
    let mut f = Fixture::new().await;
    // Bind the empty backend BEFORE seeding objects. Production deliberately
    // refuses adoption of a pre-existing unbound catalog under a new identity.
    let identity = Uuid::new_v4();
    Database::new(f.config.clone())
        .unwrap()
        .connect(true)
        .await
        .unwrap()
        .metadata
        .bind_storage_backend("test-local", identity)
        .await
        .unwrap();
    let base = f.seed().await;
    let objects = f.dir.path().join("objects");
    let marker = identity.to_string();
    files::write_private(&objects.join("backend-id"), marker.as_bytes()).unwrap();
    f.config.storage = Some(treeharbor_service::config::StorageConfig {
        root: objects.clone(),
        backend: "test-local".into(),
    });
    f.save_config();
    let (connected_scope, old_binding) = connected_quarantine_fixture(&f).await;
    let mut service = f.start().await;
    let accepted = save_proposal(&mut f, base);
    let output = f.dir.path().join("backup");
    let active = create_backup(&f, &output, &dump).output().unwrap();
    assert!(!active.status.success());
    assert!(!output.exists());
    assert!(f.cli(&["repository-info"]).status.success());
    service.0.kill().unwrap();
    service.0.wait().unwrap();

    // Existing metadata writes cannot race a dump, even with the acknowledgement.
    f.sql
        .batch_execute("BEGIN; UPDATE th_repositories SET epoch=epoch")
        .await
        .unwrap();
    let busy = create_backup(&f, &output, &dump).output().unwrap();
    assert!(!busy.status.success());
    assert!(!output.exists());
    f.sql.batch_execute("ROLLBACK").await.unwrap();
    let before = snapshot(&f.sql, &f.config.schema).await;
    let exhausted = f.dir.path().join("exhausted");
    assert!(
        !create_backup(&f, &exhausted, &dump)
            .args(["--max-bytes", "1"])
            .output()
            .unwrap()
            .status
            .success()
    );
    assert!(!exhausted.join("manifest.json").exists());
    assert!(!verify(&exhausted, &"0".repeat(64)).status.success());
    let created = create_backup(&f, &output, &dump).output().unwrap();
    if !created.status.success() {
        panic!(
            "backup failed: {}; dump: {}",
            String::from_utf8_lossy(&created.stderr),
            fs::read_to_string(output.join("pg-dump.stderr")).unwrap_or_default()
        );
    }
    let receipt: Value = serde_json::from_slice(&created.stdout).unwrap();
    assert_eq!(receipt["complete"], true);
    assert_eq!(receipt["restore_authorized"], false);
    let digest = receipt["manifest_sha256"].as_str().unwrap();
    assert!(verify(&output, digest).status.success());
    let exact_budget = Command::new(env!("CARGO_BIN_EXE_treeharbor"))
        .args(["backup", "verify", "--backup"])
        .arg(&output)
        .args([
            "--manifest-sha256",
            digest,
            "--max-bytes",
            &receipt["bytes"].as_u64().unwrap().to_string(),
            "--max-entries",
            &receipt["entries"].as_u64().unwrap().to_string(),
        ])
        .output()
        .unwrap();
    assert!(
        exact_budget.status.success(),
        "{}",
        String::from_utf8_lossy(&exact_budget.stderr)
    );
    assert_eq!(snapshot(&f.sql, &f.config.schema).await, before);
    let original_manifest = fs::read(output.join("manifest.json")).unwrap();
    assert!(
        !create_backup(&f, &output, &dump)
            .output()
            .unwrap()
            .status
            .success()
    );
    assert_eq!(
        fs::read(output.join("manifest.json")).unwrap(),
        original_manifest
    );
    assert_eq!(
        fs::read(output.join("private-state/00")).unwrap(),
        fs::read(&f.credential_path).unwrap()
    );
    assert!(!String::from_utf8_lossy(&created.stdout).contains("thv1_"));

    // A missing or corrupt live object must prevent completion even though a
    // PostgreSQL dump alone would succeed.
    let inventory: Value = serde_json::from_slice(&original_manifest).unwrap();
    let object_path = inventory["inventory"]
        .as_object()
        .unwrap()
        .keys()
        .find(|name| {
            name.contains("/objects/") && inventory["inventory"][*name]["sha256"].is_string()
        })
        .unwrap();
    let original_object = objects.join(object_path.strip_prefix("objects/").unwrap());
    let object_bytes = fs::read(&original_object).unwrap();
    for missing in [false, true] {
        if missing {
            fs::remove_file(&original_object).unwrap();
        } else {
            fs::write(&original_object, b"corrupt frame").unwrap();
        }
        let rejected = f.dir.path().join(if missing {
            "missing-object"
        } else {
            "corrupt-object"
        });
        assert!(
            !create_backup(&f, &rejected, &dump)
                .output()
                .unwrap()
                .status
                .success()
        );
        assert!(!rejected.join("manifest.json").exists());
        if missing {
            files::write_private(&original_object, &object_bytes).unwrap();
        } else {
            fs::write(&original_object, &object_bytes).unwrap();
        }
    }

    // Corruption, a different manifest identity and extra/missing files are not
    // a valid backup. Restore the original fixture before the real restore.
    let private = output.join("private-state/00");
    let saved = fs::read(&private).unwrap();
    fs::write(&private, b"broken").unwrap();
    assert!(!verify(&output, digest).status.success());
    fs::write(&private, &saved).unwrap();
    assert!(!verify(&output, &"0".repeat(64)).status.success());
    files::write_private(&output.join("extra"), b"unexpected").unwrap();
    assert!(!verify(&output, digest).status.success());
    fs::remove_file(output.join("extra")).unwrap();
    fs::remove_file(&private).unwrap();
    assert!(!verify(&output, digest).status.success());
    files::write_private(&private, &saved).unwrap();
    assert!(verify(&output, digest).status.success());

    let stage = f.dir.path().join("staged");
    let input = f.dir.path().join("restore-database.url");
    files::write_private(&input, f.config.database_url.as_bytes()).unwrap();
    let stage_command = |backup: &Path, path: &Path, hash: &str| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_treeharbor"));
        command
            .args(["backup", "restore-stage", "--isolated-target", "--backup"])
            .arg(backup)
            .arg("--directory")
            .arg(path)
            .args(["--manifest-sha256", hash])
            .arg("--database-url-file")
            .arg(&input)
            .arg("--pg-restore")
            .arg(&restore)
            .args(["--timeout-seconds", "30"]);
        command
    };
    // A bad independently retained identity refuses before any output/SQL.
    assert!(
        !stage_command(&output, &stage, &"0".repeat(64))
            .output()
            .unwrap()
            .status
            .success()
    );
    assert!(!stage.exists());
    // A failed executable after database creation must retain an identifiable
    // partial target and never report staged/activated success or overwrite it.
    let failed_stage = f.dir.path().join("failed-stage");
    let failed = Command::new(env!("CARGO_BIN_EXE_treeharbor"))
        .args(["backup", "restore-stage", "--isolated-target", "--backup"])
        .arg(&output)
        .arg("--directory")
        .arg(&failed_stage)
        .args(["--manifest-sha256", digest])
        .arg("--database-url-file")
        .arg(&input)
        .arg("--pg-restore")
        .arg(f.dir.path().join("missing-pg-restore"))
        .output()
        .unwrap();
    assert!(!failed.status.success());
    assert!(!failed_stage.join("staged.json").exists());
    assert!(failed_stage.join("backup/metadata.dump").exists());
    let partial: Value =
        serde_json::from_slice(&fs::read(failed_stage.join("target.json")).unwrap()).unwrap();
    let partial_db = partial["database"].as_str().unwrap();
    assert!(partial_db.starts_with("th_restore_") && partial_db.len() == 43);
    assert!(
        !stage_command(&output, &failed_stage, digest)
            .output()
            .unwrap()
            .status
            .success()
    );
    f.sql
        .batch_execute(&format!("DROP DATABASE {partial_db} WITH (FORCE)"))
        .await
        .unwrap();
    let restored = stage_command(&output, &stage, digest).output().unwrap();
    assert!(
        restored.status.success(),
        "{}; {}",
        String::from_utf8_lossy(&restored.stderr),
        fs::read_to_string(stage.join("pg-restore.stderr")).unwrap_or_default()
    );
    let staged: Value = serde_json::from_slice(&restored.stdout).unwrap();
    assert_eq!(staged["status"], "staged");
    assert_eq!(staged["activation_authorized"], false);
    assert_eq!(staged["service_started"], false);
    assert_eq!(staged["old_infrastructure_fenced"], false);
    assert!(!stage.join("service.json").exists());
    assert!(!stage.join("service.sock").exists());
    assert!(!String::from_utf8_lossy(&restored.stdout).contains("thv1_"));
    assert!(!String::from_utf8_lossy(&restored.stdout).contains(&f.config.database_url));
    let marker = fs::read(stage.join("staged.json")).unwrap();
    assert!(
        !stage_command(&output, &stage, digest)
            .output()
            .unwrap()
            .status
            .success()
    );
    assert_eq!(fs::read(stage.join("staged.json")).unwrap(), marker);
    let target = staged["database"].as_str().unwrap().to_owned();
    let pg = f.config.database_config().unwrap();
    let mut restored_pg = pg;
    restored_pg.dbname(&target);
    let (restored_sql, connection) = restored_pg.connect(tokio_postgres::NoTls).await.unwrap();
    let driver = tokio::spawn(async move {
        let _ = connection.await;
    });
    let (mut rows, sequences) = snapshot(&restored_sql, &f.config.schema).await;
    let expected_tokens = before.0["th_access_tokens"].as_array().unwrap();
    let actual_tokens = rows["th_access_tokens"].as_array().unwrap();
    assert_eq!(expected_tokens.len(), actual_tokens.len());
    assert!(
        actual_tokens
            .iter()
            .all(|token| !token["revoked_at"].is_null())
    );
    let new_revocations = expected_tokens
        .iter()
        .filter(|token| token["revoked_at"].is_null())
        .count();
    assert_eq!(staged["revoked_tokens"], new_revocations);
    for token in actual_tokens {
        let expected = expected_tokens
            .iter()
            .find(|old| old["token"] == token["token"])
            .unwrap();
        let mut copy = token.clone();
        if expected["revoked_at"].is_null() {
            copy["revoked_at"] = Value::Null;
        }
        assert_eq!(&copy, expected);
    }
    let audit = rows["th_security_audit"].as_array().unwrap();
    let appended: Vec<_> = audit
        .iter()
        .filter(|row| row["action"] == "restore.token.revoke")
        .collect();
    assert_eq!(appended.len(), new_revocations);
    for row in appended {
        assert_eq!(row["operator"], "restore-stage");
        let token = actual_tokens
            .iter()
            .find(|token| token["token"] == row["token"])
            .unwrap();
        for key in ["tenant", "repository", "principal", "permissions"] {
            assert_eq!(row[key], token[key]);
        }
    }
    rows.insert(
        "th_access_tokens".into(),
        before.0["th_access_tokens"].clone(),
    );
    rows.get_mut("th_security_audit")
        .unwrap()
        .as_array_mut()
        .unwrap()
        .retain(|row| row["action"] != "restore.token.revoke");
    assert_eq!(
        rows, before.0,
        "restore changed data outside explicit token revocation/audit"
    );
    let without_audit = |value: &Value| -> Vec<Value> {
        value
            .as_array()
            .unwrap()
            .iter()
            .filter(|row| row[0] != "th_security_audit_id_seq")
            .cloned()
            .collect()
    };
    assert_eq!(without_audit(&sequences), without_audit(&before.1));
    assert_eq!(
        snapshot(&f.sql, &f.config.schema).await,
        before,
        "source was modified"
    );
    let quarantine = |hash: &str| {
        Command::new(env!("CARGO_BIN_EXE_treeharbor"))
            .args([
                "backup",
                "restore-quarantine",
                "--writers-stopped",
                "--stage",
            ])
            .arg(&stage)
            .args(["--manifest-sha256", hash])
            .output()
            .unwrap()
    };
    let before_quarantine = snapshot(&restored_sql, &f.config.schema).await;
    let configure = |acknowledge: bool| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_treeharbor"));
        command
            .args([
                "backup",
                "restore-configure",
                "--writers-stopped",
                "--stage",
            ])
            .arg(&stage)
            .args(["--manifest-sha256", digest]);
        if acknowledge {
            command.arg("--old-infrastructure-fenced");
        }
        command.output().unwrap()
    };
    assert!(
        !configure(true).status.success(),
        "configuration must require prior quarantine"
    );
    assert!(!stage.join("active").exists());
    assert!(!quarantine(&"0".repeat(64)).status.success());
    assert_eq!(
        snapshot(&restored_sql, &f.config.schema).await,
        before_quarantine
    );
    // A target writer holding a conflicting lock must cause a refusal before any effect.
    restored_sql
        .batch_execute(&format!(
            "BEGIN; LOCK TABLE {}.th_workspaces IN ROW EXCLUSIVE MODE",
            f.config.schema
        ))
        .await
        .unwrap();
    assert!(!quarantine(digest).status.success());
    restored_sql.batch_execute("ROLLBACK").await.unwrap();
    assert_eq!(
        snapshot(&restored_sql, &f.config.schema).await,
        before_quarantine
    );
    // A binding transaction may hold the repository row before writing any
    // binding/operation table. Table locks alone must not let it resume past the
    // newly committed quarantine with an earlier eligibility observation.
    restored_sql
        .batch_execute(&format!(
            "BEGIN; SELECT repository FROM {}.th_repositories FOR UPDATE",
            f.config.schema
        ))
        .await
        .unwrap();
    assert!(!quarantine(digest).status.success());
    restored_sql.batch_execute("ROLLBACK").await.unwrap();
    assert_eq!(
        snapshot(&restored_sql, &f.config.schema).await,
        before_quarantine
    );
    restored_sql
        .query_one(
            "SELECT set_config('search_path',$1,false)",
            &[&f.config.schema],
        )
        .await
        .unwrap();
    // Fault fixture: an operator issued/restored a usable token before quarantine.
    // Refuse it even if all other source and schema identities still match.
    let old_token = &before_quarantine.0["th_access_tokens"][0];
    let token = Uuid::parse_str(old_token["token"].as_str().unwrap()).unwrap();
    restored_sql
        .execute(
            "UPDATE th_access_tokens SET revoked_at=NULL WHERE token=$1",
            &[&token],
        )
        .await
        .unwrap();
    let with_live_token = snapshot(&restored_sql, &f.config.schema).await;
    assert!(!quarantine(digest).status.success());
    assert_eq!(
        snapshot(&restored_sql, &f.config.schema).await,
        with_live_token
    );
    restored_sql
        .execute(
            "UPDATE th_access_tokens SET revoked_at=$1::text::timestamptz WHERE token=$2",
            &[&old_token["revoked_at"].as_str().unwrap(), &token],
        )
        .await
        .unwrap();
    // Force a late transaction error after the workspace updates; no partial
    // quarantine may survive a failure to persist its replay record.
    restored_sql.batch_execute("CREATE FUNCTION th_test_reject_quarantine() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'injected quarantine journal failure'; END; $$; CREATE TRIGGER th_test_reject_quarantine BEFORE INSERT ON th_operations FOR EACH ROW EXECUTE FUNCTION th_test_reject_quarantine()").await.unwrap();
    assert!(!quarantine(digest).status.success());
    restored_sql.batch_execute("DROP TRIGGER th_test_reject_quarantine ON th_operations; DROP FUNCTION th_test_reject_quarantine()").await.unwrap();
    // PostgreSQL sequences may advance across rollback; table effects may not.
    assert_eq!(
        snapshot(&restored_sql, &f.config.schema).await.0,
        before_quarantine.0
    );
    let result = quarantine(digest);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let quarantined: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(quarantined["status"], "quarantined");
    assert_eq!(quarantined["activation_authorized"], false);
    assert_eq!(quarantined["changes"]["workspaces_draining"], 1);
    assert_eq!(quarantined["repositories"], 2);
    for key in ["nodes_disabled", "bindings_revoked", "channels_revoked"] {
        assert_eq!(quarantined["changes"][key], 1);
    }
    let after_quarantine = snapshot(&restored_sql, &f.config.schema).await;
    for (table, rows) in &before_quarantine.0 {
        if ![
            "th_workspaces",
            "th_operations",
            "th_security_audit",
            "th_principals",
            "th_github_bindings",
            "th_github_event_channels",
        ]
        .contains(&table.as_str())
        {
            assert_eq!(
                &after_quarantine.0[table], rows,
                "unexpected modification of {table}"
            );
        }
    }
    for table in ["th_github_bindings", "th_github_event_channels"] {
        let row = &after_quarantine.0[table][0];
        let mut expected = before_quarantine.0[table][0].clone();
        assert!(!row["revoked_at"].is_null());
        expected["revoked_at"] = row["revoked_at"].clone();
        expected["state"] = json!("revoked");
        assert_eq!(row, &expected);
    }
    for row in after_quarantine.0["th_principals"].as_array().unwrap() {
        let mut expected = before_quarantine.0["th_principals"]
            .as_array()
            .unwrap()
            .iter()
            .find(|old| old["tenant"] == row["tenant"] && old["principal"] == row["principal"])
            .unwrap()
            .clone();
        if expected["kind"] == "node" {
            expected["enabled"] = json!(false);
        }
        assert_eq!(&expected, row);
    }
    for workspace in after_quarantine.0["th_workspaces"].as_array().unwrap() {
        let old = before_quarantine.0["th_workspaces"]
            .as_array()
            .unwrap()
            .iter()
            .find(|old| old["workspace"] == workspace["workspace"])
            .unwrap();
        if workspace["delivery"] == "files" {
            assert_eq!(workspace["state"], "draining");
            assert_eq!(
                workspace["generation"].as_i64().unwrap(),
                old["generation"].as_i64().unwrap() + 1
            );
            let mut expected = old.clone();
            expected["state"] = json!("draining");
            expected["generation"] = workspace["generation"].clone();
            assert_eq!(&expected, workspace);
        } else {
            assert_eq!(old, workspace);
        }
    }
    // Simulate losing only the local receipt after DB commit. Retry must neither
    // increment generations again nor append duplicate operation/audit records.
    fs::remove_file(stage.join("quarantined.json")).unwrap();
    let replay = quarantine(digest);
    assert!(
        replay.status.success(),
        "{}",
        String::from_utf8_lossy(&replay.stderr)
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&replay.stdout).unwrap(),
        quarantined
    );
    assert_eq!(
        snapshot(&restored_sql, &f.config.schema).await,
        after_quarantine
    );
    assert_eq!(
        snapshot(&f.sql, &f.config.schema).await,
        before,
        "quarantine touched source DB"
    );
    assert!(!configure(false).status.success());
    // A valid historical receipt must not bypass current-state checks.
    restored_sql
        .execute(
            "UPDATE th_principals SET enabled=true WHERE principal='backup-node'",
            &[],
        )
        .await
        .unwrap();
    assert!(!configure(true).status.success());
    assert!(!stage.join("active").exists());
    restored_sql
        .execute(
            "UPDATE th_principals SET enabled=false WHERE principal='backup-node'",
            &[],
        )
        .await
        .unwrap();
    let configured = configure(true);
    assert!(
        configured.status.success(),
        "{}",
        String::from_utf8_lossy(&configured.stderr)
    );
    let configured: Value = serde_json::from_slice(&configured.stdout).unwrap();
    assert_eq!(configured["status"], "configured");
    assert_eq!(configured["service_started"], false);
    assert_eq!(configured["credentials_issued"], false);
    assert_eq!(configured["external_fencing_verified"], false);
    let config_path = PathBuf::from(configured["config"].as_str().unwrap());
    let config_bytes = fs::read(&config_path).unwrap();
    assert!(
        !configure(true).status.success(),
        "existing output must not be overwritten"
    );
    assert_eq!(fs::read(&config_path).unwrap(), config_bytes);
    assert_eq!(
        snapshot(&restored_sql, &f.config.schema).await,
        after_quarantine
    );
    assert!(verify(&stage.join("backup"), digest).status.success());
    let recovered = stage.join("active/objects");
    fs::rename(&objects, f.dir.path().join("old-objects-unavailable")).unwrap();
    let original_url = f.config.database_url.clone();
    f.config_path = config_path;
    f.config = Config::load(&f.config_path).unwrap();
    assert_eq!(
        f.config.database_config().unwrap().get_dbname(),
        Some(target.as_str())
    );
    assert_eq!(
        f.config.storage.as_ref().unwrap().root,
        recovered.canonicalize().unwrap()
    );
    // Use the actual generated configuration. All original writers stay off;
    // credentials are explicitly issued below, not inferred from backup files.
    let mut recovered_service = f.start().await;
    let refused = f.cli(&["repository-info"]);
    assert!(
        !refused.status.success(),
        "restored bearer token became active"
    );
    f.credential_path = f.dir.path().join("restored-reader.json");
    f.admin_ok(&[
        "token-issue",
        "--tenant",
        f.scope.tenant(),
        "--repository",
        &f.scope.repository().to_string(),
        "--principal",
        "agent-a",
        "--permission",
        "read",
        "--output",
        f.credential_path.to_str().unwrap(),
    ]);
    let recovered_proposal = ok(f.cli(&[
        "diff",
        "--authority",
        "standalone",
        "--epoch",
        "1",
        "change",
        "--changeset",
        accepted["changeset"].as_str().unwrap(),
        "--version",
        "1",
    ]));
    assert_eq!(
        recovered_proposal["after_snapshot"],
        accepted["result_snapshot"]
    );
    let exported = f.dir.path().join("recovered-pack");
    let result = f.cli(&[
        "source-export",
        "--authority",
        "standalone",
        "--epoch",
        "1",
        "--revision",
        &base.to_string(),
        "--output",
        exported.to_str().unwrap(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(!objects.exists());
    restored_binding_fence(
        &f,
        &mut recovered_service,
        &restored_sql,
        &connected_scope,
        old_binding,
        &stage,
        digest,
    )
    .await;
    assert!(
        verify(&stage.join("backup"), digest).status.success(),
        "live writes changed the retained backup"
    );
    recovered_service.0.kill().unwrap();
    recovered_service.0.wait().unwrap();
    // Exercise a public schema originally created by the operator. Its dump
    // contains CREATE SCHEMA public, unlike some initdb-provided namespaces.
    // Use only the disposable restored database, preserving the source fixture.
    let current: String = restored_sql
        .query_one("SELECT current_database()::text", &[])
        .await
        .unwrap()
        .get(0);
    assert_eq!(current, target);
    restored_sql
        .batch_execute(&format!(
            "ALTER SCHEMA public RENAME TO empty_template_schema; ALTER SCHEMA {} RENAME TO public",
            f.config.schema
        ))
        .await
        .unwrap();
    let mut public_config: Value = serde_json::from_slice(&config_bytes).unwrap();
    public_config.as_object_mut().unwrap().remove("schema");
    f.config_path = f.dir.path().join("default-schema-config.json");
    files::write_private(&f.config_path, &serde_json::to_vec(&public_config).unwrap()).unwrap();
    let public_backup = f.dir.path().join("public-backup");
    let captured = successful_json(create_backup(&f, &public_backup, &dump).output().unwrap());
    let public_stage = f.dir.path().join("public-stage");
    let staged = successful_json(
        stage_command(
            &public_backup,
            &public_stage,
            captured["manifest_sha256"].as_str().unwrap(),
        )
        .output()
        .unwrap(),
    );
    assert_eq!(staged["schema"], "public");
    assert_eq!(staged["activation_authorized"], false);
    let second_target = staged["database"].as_str().unwrap();
    let suffix = second_target.strip_prefix("th_restore_").unwrap();
    assert_eq!(
        second_target,
        format!("th_restore_{}", Uuid::parse_str(suffix).unwrap().simple())
    );
    assert_ne!(second_target, target);
    let mut second_pg = f.config.database_config().unwrap();
    second_pg.dbname(second_target);
    let (second_sql, connection) = second_pg.connect(tokio_postgres::NoTls).await.unwrap();
    let second_driver = tokio::spawn(connection);
    let changeset = Uuid::parse_str(accepted["changeset"].as_str().unwrap()).unwrap();
    let result: String = second_sql.query_one(
        "SELECT 'sha256:' || encode(result_snapshot,'hex') FROM public.th_change_versions WHERE changeset=$1 AND version=1",
        &[&changeset],
    ).await.unwrap().get(0);
    assert_eq!(result, accepted["result_snapshot"].as_str().unwrap());
    drop(second_sql);
    second_driver.await.unwrap().unwrap();
    f.sql
        .batch_execute(&format!("DROP DATABASE {second_target}"))
        .await
        .unwrap();
    driver.abort();
    drop(restored_sql);
    f.config.database_url = original_url;
    f.sql
        .batch_execute(&format!("DROP DATABASE {target} WITH (FORCE)"))
        .await
        .unwrap();
    f.cleanup().await;
}

async fn restored_binding_fence(
    f: &Fixture,
    server: &mut Process,
    sql: &tokio_postgres::Client,
    restored_scope: &Scope,
    old_binding: Uuid,
    stage: &Path,
    manifest: &str,
) {
    use treeharbor_metadata::access::Permission as P;
    let mut session = Database::new(f.config.clone())
        .unwrap()
        .connect(true)
        .await
        .unwrap();
    let db = &mut session.metadata;
    let control = Scope::new(restored_scope.tenant(), Uuid::new_v4()).unwrap();
    db.create_repository(&control, Authority::Connected)
        .await
        .unwrap();
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../metadata/tests/fixtures/github-bind-v1.json"
    ))
    .unwrap();
    for (scope, blocked) in [(restored_scope, true), (&control, false)] {
        db.set_repository_access(
            scope,
            "backup-owner",
            &[P::Read, P::RepositoryWrite],
            "test",
        )
        .await
        .unwrap();
        db.set_repository_access(scope, "bridge", &[P::HostRead], "test")
            .await
            .unwrap();
        let token = db
            .issue_repository_token(
                scope,
                "backup-owner",
                &[P::Read, P::RepositoryWrite],
                3600,
                "test",
            )
            .await
            .unwrap();
        let credential = Credential {
            scope: scope.clone(),
            token: token.secret,
        };
        let mut decision_receipt = None;
        if blocked {
            let token = db
                .issue_repository_token(scope, "bridge", &[P::HostRead], 3600, "test")
                .await
                .unwrap();
            let bridge = Credential {
                scope: scope.clone(),
                token: token.secret,
            };
            let before = snapshot(sql, &f.config.schema).await;
            let mut retained_context = Value::Null;
            for (actor, hash, status) in [
                (&bridge, manifest, 200),
                (&credential, manifest, 403),
                (
                    &bridge,
                    "0000000000000000000000000000000000000000000000000000000000000000",
                    409,
                ),
            ] {
                let response=client::send(&f.config.socket,&actor.token,actor.request(json!({"method":"github","request":{
                    "action":"restore_context","epoch":1,"binding":old_binding,"manifest_sha256":hash}})).to_string().into_bytes(),Duration::from_secs(10)).await.unwrap();
                assert_eq!(response.status.as_u16(), status, "{}", response.body);
                if status == 200 {
                    retained_context = response.body["result"].clone();
                    assert_eq!(response.body["result"]["manifest_sha256"], manifest);
                    assert_eq!(response.body["result"]["binding"], json!(old_binding));
                    assert_eq!(response.body["result"]["reconciliation_complete"], false);
                    assert_eq!(response.body["result"]["effects"], json!([]));
                }
            }
            assert_eq!(snapshot(sql, &f.config.schema).await, before);
            let decision = json!({"method":"github","request":{
                "action":"restore_decision_record","key":"restored-owner-decision","epoch":1,
                "specification":{"version":1,"binding":old_binding,"manifest_sha256":manifest,
                    "context_sha256":treeharbor_metadata::github::restore_digest(&retained_context).unwrap(),
                    "evidence_sha256":"77".repeat(32),
                    "subject":{"kind":"external_branch","name":"treeharbor/inspection-fixture"},
                    "disposition":{"action":"await_evidence"},"previous_key":null,
                    "note":"Synthetic fixture decision; no live host state asserted."}}});
            for (actor, expected) in [(&bridge, 403), (&credential, 200), (&credential, 200)] {
                let reply = client::send(
                    &f.config.socket,
                    &actor.token,
                    actor.request(decision.clone()).to_string().into_bytes(),
                    Duration::from_secs(10),
                )
                .await
                .unwrap();
                assert_eq!(reply.status.as_u16(), expected, "{}", reply.body);
                if expected == 200 {
                    assert_eq!(reply.body["result"]["publication_authorized"], false);
                    if let Some(old) = &decision_receipt {
                        assert_eq!(old, &reply.body["result"]);
                    }
                    decision_receipt = Some(reply.body["result"].clone());
                }
            }
        }
        let binding = Uuid::new_v4();
        let request = json!({"method":"github","request":{"action":"bind","key":"rebind-after-restore","epoch":1,
            "binding":binding,"specification":fixture["specification"]}});
        for restart in [false, true] {
            if restart {
                if !blocked {
                    break;
                }
                // The durable DB record, not a local completion file or process
                // cache, must keep publication disabled with fresh credentials.
                fs::remove_file(stage.join("quarantined.json")).unwrap();
                server.0.kill().unwrap();
                server.0.wait().unwrap();
                *server = f.start().await;
            }
            let before = snapshot(sql, &f.config.schema).await;
            if let Some(receipt) = &decision_receipt {
                let reply = client::send(
                    &f.config.socket,
                    &credential.token,
                    credential
                        .request(json!({"method":"github","request":{
                    "action":"restore_decision_status","key":"restored-owner-decision"}}))
                        .to_string()
                        .into_bytes(),
                    Duration::from_secs(10),
                )
                .await
                .unwrap();
                assert_eq!(reply.status.as_u16(), 200, "{}", reply.body);
                assert_eq!(&reply.body["result"], receipt);
            }
            let info = client::send(
                &f.config.socket,
                &credential.token,
                credential
                    .request(json!({"method":"repository_info"}))
                    .to_string()
                    .into_bytes(),
                Duration::from_secs(10),
            )
            .await
            .unwrap();
            assert_eq!(info.status.as_u16(), 200);
            assert_eq!(
                info.body["result"]["github_reconciliation_required"],
                blocked
            );
            let result = client::send(
                &f.config.socket,
                &credential.token,
                credential.request(request.clone()).to_string().into_bytes(),
                Duration::from_secs(10),
            )
            .await
            .unwrap();
            if blocked {
                assert_eq!(result.status.as_u16(), 409);
                assert_eq!(
                    result.body,
                    json!({"error":{"code":"host_recovery_required"}})
                );
                assert_eq!(
                    snapshot(sql, &f.config.schema).await,
                    before,
                    "refused rebind changed restored metadata"
                );
                let historical = client::send(&f.config.socket, &credential.token,
                    credential.request(json!({"method":"github","request":{"action":"status","epoch":1,"binding":old_binding}})).to_string().into_bytes(),
                    Duration::from_secs(10)).await.unwrap();
                assert_eq!(historical.status.as_u16(), 200);
                assert_eq!(historical.body["result"]["state"], "revoked");
            } else {
                assert_eq!(result.status.as_u16(), 200);
                assert_eq!(result.body["result"]["outcome"], "configured");
            }
        }
    }
}
