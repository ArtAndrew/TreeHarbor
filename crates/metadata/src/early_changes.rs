//! Connected ChangeSets can be retained before any native revision exists.
//! A retained pair has bytes and exact Git trees. Only ordinary native
//! admission creates version 1 and its authoritative validation targets.
use crate::{
    Error, Metadata, Result, Scope,
    access::{Authorization, Permission, repository_lock},
    catalog::settings,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use tokio_postgres::Transaction;
use treeharbor_core::{ChangeOperation, Changes, EntryMode, EntryRef, Object, ObjectId, RepoPath};
use treeharbor_git_bridge::early::{GitPathProof, verify_edit};
use uuid::Uuid;

const MAX_FILE: usize = 1024 * 1024;
const MAX_PENDING_CHANGES: i64 = 256;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EarlyTasks {
    a: TaskWire,
    b: TaskWire,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TaskWire {
    workspace: Uuid,
    run: Uuid,
    upload: Uuid,
    changeset: Uuid,
    mode: String,
    edited_hex: String,
}

struct Task {
    ids: TaskWire,
    content: Vec<u8>,
    sha256: String,
    operations: ObjectId,
    result_tree: String,
}

pub struct SavedPair {
    git_revision: String,
    tree: String,
    path: String,
    mode: String,
    original: Vec<u8>,
    original_sha: String,
    tasks: [Task; 2],
    fingerprint: ObjectId,
}

fn decode_file(raw: &str) -> Result<Vec<u8>> {
    if !raw.len().is_multiple_of(2) || raw.len() / 2 > MAX_FILE {
        return Err(Error::Invalid("early file size"));
    }
    fn digit(b: u8) -> Result<u8> {
        match b {
            b'0'..=b'9' => Ok(b - b'0'),
            b'a'..=b'f' => Ok(b - b'a' + 10),
            _ => Err(Error::Invalid("early file hex")),
        }
    }
    raw.as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|p| Ok(digit(p[0])? << 4 | digit(p[1])?))
        .collect()
}
fn entry(mode: &str, bytes: &[u8]) -> Result<EntryRef> {
    let mode = match mode {
        "100644" => EntryMode::File,
        "100755" => EntryMode::Executable,
        _ => return Err(Error::Invalid("early file mode")),
    };
    Ok(EntryRef {
        mode,
        target: Object::Blob(bytes.to_vec()).id()?,
    })
}

impl SavedPair {
    pub fn verify(
        git_revision: String,
        path: String,
        mode: String,
        original_hex: String,
        tasks: EarlyTasks,
        proof: GitPathProof,
    ) -> Result<Self> {
        let original = decode_file(&original_hex)?;
        let original_sha = ObjectId::hash_frame(&original).hex();
        let expected = entry(&mode, &original)?;
        let repo_path = RepoPath::new(path.as_bytes().to_vec())?;
        let mut ids = BTreeSet::new();
        let mut verified = Vec::with_capacity(2);
        let mut tree = String::new();
        for mut task in [tasks.a, tasks.b] {
            for id in [task.workspace, task.run, task.upload, task.changeset] {
                if id.is_nil() || !ids.insert(id) {
                    return Err(Error::Invalid("repeated early identity"));
                }
            }
            let content = decode_file(&task.edited_hex)?;
            task.edited_hex = String::new();
            let replacement = entry(&task.mode, &content)?;
            if replacement == expected {
                return Err(Error::Invalid("unchanged early file"));
            }
            let checked = verify_edit(
                &git_revision,
                &path,
                &mode,
                &original,
                &task.mode,
                &content,
                &proof,
            )
            .map_err(|_| Error::Invalid("early Git path proof"))?;
            tree = checked.base_tree;
            let operations = Object::ChangeOperations(Changes::new(vec![ChangeOperation {
                path: repo_path.clone(),
                expected: Some(expected),
                replacement: Some(replacement),
            }])?)
            .id()?;
            verified.push(Task {
                ids: task,
                sha256: ObjectId::hash_frame(&content).hex(),
                content,
                operations,
                result_tree: checked.result_tree,
            });
        }
        let tasks: [Task; 2] = verified
            .try_into()
            .map_err(|_| Error::Invalid("early task count"))?;
        let identities = tasks.each_ref().map(|t| {
            json!([
                t.ids.workspace,
                t.ids.run,
                t.ids.upload,
                t.ids.changeset,
                t.ids.mode,
                t.sha256,
                t.operations.to_string(),
                t.result_tree
            ])
        });
        let fingerprint = ObjectId::hash_frame(
            &serde_json::to_vec(&json!([
                1,
                git_revision,
                tree,
                path,
                mode,
                original_sha,
                identities
            ]))
            .map_err(|_| Error::Invalid("early fingerprint"))?,
        );
        Ok(Self {
            git_revision,
            tree,
            path,
            mode,
            original,
            original_sha,
            tasks,
            fingerprint,
        })
    }
}

async fn check_auth(
    tx: &Transaction<'_>,
    write: &Authorization,
    workspace: &Authorization,
) -> Result<()> {
    let s = write.scope();
    write
        .check_transaction(tx, s, write.principal(), Permission::ChangeWrite)
        .await?;
    workspace
        .check_transaction(tx, s, write.principal(), Permission::WorkspaceWrite)
        .await
}

async fn active_epoch(tx: &Transaction<'_>, scope: &Scope, epoch: i64) -> Result<()> {
    let row = tx
        .query_opt(
            "SELECT 1 FROM th_repositories WHERE tenant=$1 AND repository=$2
            AND authority='connected' AND state='active' AND epoch=$3 FOR SHARE",
            &[&scope.tenant, &scope.repository, &epoch],
        )
        .await?;
    if row.is_none() {
        return Err(Error::Fenced);
    }
    Ok(())
}

impl Metadata {
    pub async fn save_early_pair(
        &mut self,
        auth: &Authorization,
        workspace: &Authorization,
        epoch: i64,
        pair: &SavedPair,
    ) -> Result<Value> {
        let s = auth.scope();
        let tx = self.client.transaction().await?;
        settings(&tx).await?;
        repository_lock(&tx, s, true).await?;
        check_auth(&tx, auth, workspace).await?;
        active_epoch(&tx, s, epoch).await?;
        if crate::github::restore_reconciliation_required(&tx, s).await? {
            return Err(Error::Fenced);
        }
        let id = pair.tasks[0].ids.changeset;
        let old=tx.query_opt("SELECT principal,epoch,fingerprint FROM th_early_pairs WHERE tenant=$1 AND repository=$2 AND pair=$3",&[&s.tenant,&s.repository,&id]).await?;
        if let Some(row) = old {
            if row.get::<_, &str>(0) != auth.principal()
                || row.get::<_, i64>(1) != epoch
                || row.get::<_, &[u8]>(2) != pair.fingerprint.as_bytes()
            {
                return Err(Error::IdempotencyConflict);
            }
        } else {
            let pending:i64=tx.query_one("SELECT count(*) FROM th_changesets c
                JOIN th_early_changes e USING(tenant,repository,changeset)
                JOIN th_early_pairs p USING(tenant,repository,pair)
                WHERE c.tenant=$1 AND c.repository=$2 AND c.latest_version=0 AND p.principal=$3 AND p.epoch=$4",
                &[&s.tenant,&s.repository,&auth.principal(),&epoch]).await?.get(0);
            if pending + 2 > MAX_PENDING_CHANGES {
                return Err(Error::UploadLimit);
            }
            for task in &pair.tasks {
                let t = &task.ids;
                let taken:bool=tx.query_one("SELECT EXISTS(SELECT 1 FROM th_workspaces WHERE tenant=$1 AND repository=$2 AND workspace=$3)
                    OR EXISTS(SELECT 1 FROM th_agent_runs WHERE tenant=$1 AND repository=$2 AND run=$4)
                    OR EXISTS(SELECT 1 FROM th_change_uploads WHERE tenant=$1 AND repository=$2 AND upload=$5)
                    OR EXISTS(SELECT 1 FROM th_early_changes WHERE tenant=$1 AND repository=$2 AND (workspace=$3 OR run=$4 OR upload=$5))", &[&s.tenant,&s.repository,&t.workspace,&t.run,&t.upload]).await?.get(0);
                if taken {
                    return Err(Error::VersionConflict);
                }
                let inserted=tx.execute("INSERT INTO th_changesets(tenant,repository,changeset,principal,latest_version) VALUES($1,$2,$3,$4,0) ON CONFLICT DO NOTHING",&[&s.tenant,&s.repository,&t.changeset,&auth.principal()]).await?;
                if inserted != 1 {
                    return Err(Error::VersionConflict);
                }
            }
            tx.execute("INSERT INTO th_early_pairs(tenant,repository,pair,principal,epoch,git_revision,tree,path,mode,original,preimage_sha256,fingerprint) VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12)",&[&s.tenant,&s.repository,&id,&auth.principal(),&epoch,&pair.git_revision,&pair.tree,&pair.path,&pair.mode,&pair.original,&pair.original_sha,&pair.fingerprint.as_bytes().as_slice()]).await?;
            for (lane, task) in ["a", "b"].into_iter().zip(&pair.tasks) {
                let t = &task.ids;
                tx.execute("INSERT INTO th_early_changes(tenant,repository,pair,lane,changeset,run,workspace,upload,mode,content,sha256,operations,result_tree) VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13)",&[&s.tenant,&s.repository,&id,&lane,&t.changeset,&t.run,&t.workspace,&t.upload,&t.mode,&task.content,&task.sha256,&task.operations.as_bytes().as_slice(),&task.result_tree]).await?;
            }
        }
        let receipt = pair_receipt(&tx, s, auth.principal(), epoch, id, false).await?;
        check_auth(&tx, auth, workspace).await?;
        tx.commit().await?;
        Ok(receipt)
    }
    pub async fn read_early_pair(
        &mut self,
        auth: &Authorization,
        workspace: &Authorization,
        epoch: i64,
        id: Uuid,
    ) -> Result<Value> {
        let s = auth.scope();
        let tx = self.client.transaction().await?;
        settings(&tx).await?;
        repository_lock(&tx, s, false).await?;
        check_auth(&tx, auth, workspace).await?;
        active_epoch(&tx, s, epoch).await?;
        let receipt = pair_receipt(&tx, s, auth.principal(), epoch, id, true).await?;
        check_auth(&tx, auth, workspace).await?;
        tx.commit().await?;
        Ok(receipt)
    }
}

async fn pair_receipt(
    tx: &Transaction<'_>,
    s: &Scope,
    owner: &str,
    epoch: i64,
    id: Uuid,
    contents: bool,
) -> Result<Value> {
    let pair = tx
        .query_opt(
            "SELECT p.pair,p.git_revision,p.tree,p.path,p.mode,p.preimage_sha256,
            CASE WHEN $6 THEN encode(p.original,'hex') END AS original_hex
        FROM th_early_changes c JOIN th_early_pairs p USING(tenant,repository,pair)
        WHERE c.tenant=$1 AND c.repository=$2 AND c.changeset=$3 AND p.principal=$4 AND p.epoch=$5",
            &[&s.tenant, &s.repository, &id, &owner, &epoch, &contents],
        )
        .await?
        .ok_or(Error::NotFound)?;
    let mut result = json!({"tenant":s.tenant,"repository":s.repository,"epoch":epoch,"git_revision":pair.get::<_,&str>("git_revision"),
        "tree":pair.get::<_,&str>("tree"),"path":pair.get::<_,&str>("path"),"mode":pair.get::<_,&str>("mode"),
        "preimage_sha256":pair.get::<_,&str>("preimage_sha256"),"tasks":{}});
    if contents {
        result["original_hex"] = json!(pair.get::<_, &str>("original_hex"));
    }
    let rows=tx.query("SELECT e.lane,e.workspace,e.run,e.upload,e.changeset,e.mode,e.sha256,e.result_tree,c.latest_version,
            CASE WHEN $4 THEN encode(e.content,'hex') END AS edited_hex
        FROM th_early_changes e JOIN th_changesets c USING(tenant,repository,changeset)
        WHERE e.tenant=$1 AND e.repository=$2 AND e.pair=$3 ORDER BY e.lane",
        &[&s.tenant,&s.repository,&pair.get::<_,Uuid>("pair"),&contents]).await?;
    if rows.len() != 2 {
        return Err(Error::SchemaMismatch);
    }
    let mut admitted = 0;
    for row in rows {
        let accepted = row.get::<_, i64>("latest_version") > 0;
        admitted += usize::from(accepted);
        let mut task = json!({"workspace":row.get::<_,Uuid>("workspace"),"run":row.get::<_,Uuid>("run"),"upload":row.get::<_,Uuid>("upload"),
            "changeset":row.get::<_,Uuid>("changeset"),"mode":row.get::<_,&str>("mode"),"sha256":row.get::<_,&str>("sha256"),
            "result_tree":row.get::<_,&str>("result_tree"),"state":if accepted {"accepted"} else {"awaiting_base"}});
        if contents {
            task["edited_hex"] = json!(row.get::<_, &str>("edited_hex"));
        }
        result["tasks"][row.get::<_, &str>("lane")] = task;
    }
    result["state"] = json!(match admitted {
        0 => "awaiting_base",
        1 => "partially_accepted",
        _ => "accepted",
    });
    Ok(result)
}

impl crate::Mutation<'_> {
    /// Catch accidental re-use of a reserved run or workspace with a different
    /// imported revision before its permanent native execution context exists.
    pub(crate) async fn check_early_api_run(
        &self,
        spec: &crate::api_runs::ApiRunSpec,
    ) -> Result<()> {
        let ctx = &self.request;
        let s = &ctx.scope;
        let rows = self
            .tx
            .query(
                "SELECT e.run,e.workspace,p.principal,p.epoch,p.git_revision
            FROM th_early_changes e JOIN th_early_pairs p USING(tenant,repository,pair)
            WHERE e.tenant=$1 AND e.repository=$2 AND (e.workspace=$3 OR e.run=$4)",
                &[&s.tenant, &s.repository, &spec.workspace, &spec.run],
            )
            .await?;
        if rows.is_empty() {
            return Ok(());
        }
        let [row] = rows.as_slice() else {
            return Err(Error::VersionConflict);
        };
        let treeharbor_core::RevisionRef::Native(commit) = spec.base else {
            return Err(Error::VersionConflict);
        };
        if row.get::<_, Uuid>(0) != spec.run
            || row.get::<_, Uuid>(1) != spec.workspace
            || row.get::<_, &str>(2) != ctx.principal
            || row.get::<_, i64>(3) != ctx.epoch
            || ctx.authority != crate::Authority::Connected
            || spec.profile != *treeharbor_core::SourceProfile::full().id().as_bytes()
        {
            return Err(Error::VersionConflict);
        }
        let completed = self
            .tx
            .query_one(
                "SELECT th_early_completed_import($1,$2,$3,$4,$5,$6)",
                &[
                    &s.tenant,
                    &s.repository,
                    &ctx.epoch,
                    &spec.base.to_string(),
                    &commit.as_bytes().as_slice(),
                    &row.get::<_, &str>(4),
                ],
            )
            .await?;
        if !completed.get::<_, bool>(0) {
            return Err(Error::VersionConflict);
        }
        if crate::github::restore_reconciliation_required(&self.tx, s).await? {
            return Err(Error::Fenced);
        }
        Ok(())
    }

    /// Row, approved input, completed import and version 1 become visible in
    /// the same transaction as the normal ChangeSet's base/operations/result pins.
    pub(crate) async fn promote_early(
        &self,
        change: &crate::intake::ChangeSubmission<'_>,
        early: (Uuid, (&str, &str)),
        revision: treeharbor_core::RevisionRef,
    ) -> Result<()> {
        let (upload, (base_tree, result_tree)) = early;
        let ctx = &self.request;
        let s = &ctx.scope;
        let treeharbor_core::RevisionRef::Native(commit) = revision else {
            return Err(Error::VersionConflict);
        };
        if ctx.authority != crate::Authority::Connected || change.workspace_generation != 1 {
            return Err(Error::VersionConflict);
        }
        if crate::github::restore_reconciliation_required(&self.tx, s).await? {
            return Err(Error::Fenced);
        }
        let count=self.tx.execute("UPDATE th_changesets c SET latest_version=1
            FROM th_early_changes e
            JOIN th_early_pairs p USING(tenant,repository,pair)
            JOIN th_agent_runs r ON (r.tenant,r.repository,r.run,r.workspace)=(e.tenant,e.repository,e.run,e.workspace)
            JOIN th_workspaces w ON (w.tenant,w.repository,w.workspace)=(e.tenant,e.repository,e.workspace)
            WHERE (c.tenant,c.repository,c.changeset)=(e.tenant,e.repository,e.changeset)
              AND c.tenant=$1 AND c.repository=$2 AND c.changeset=$3 AND c.latest_version=0
              AND c.principal=$4 AND p.principal=$4 AND p.epoch=$5
              AND p.tree=$12 AND e.result_tree=$13 AND e.run=$6 AND e.upload=$7 AND e.operations=$8 AND w.base_revision=$9 AND w.profile=$11
              AND th_early_completed_import(c.tenant,c.repository,$5,$9,$10,p.git_revision)",
            &[&s.tenant,&s.repository,&change.id,&ctx.principal,&ctx.epoch,&change.run,&upload,&change.applied.operations().as_bytes().as_slice(),
                &revision.to_string(),&commit.as_bytes().as_slice(),&treeharbor_core::SourceProfile::full().id().as_bytes().as_slice(),&base_tree,&result_tree]).await?;
        if count != 1 {
            return Err(Error::VersionConflict);
        }
        Ok(())
    }
}
