//! Local controller transport. Agent HTTPS omits this path. A bounded, hash-verified
//! Git-object chain is checked without granting the change any merge authority.
use crate::{database::Database, source::Failure, source_read::metadata};
use deadpool::managed::Pool;
use serde::Deserialize;
use serde_json::{Value, json};
use treeharbor_git_bridge::early::GitPathProof;
use treeharbor_metadata::{
    Scope,
    access::{Permission, SecretToken},
    early_changes::{EarlyTasks, SavedPair},
};
use uuid::Uuid;

pub(crate) const PATH: &str = "/v1/changes/early";

#[derive(Deserialize)]
#[serde(tag = "method", rename_all = "snake_case", deny_unknown_fields)]
enum Wire {
    Save {
        version: u8,
        tenant: String,
        repository: Uuid,
        epoch: i64,
        git_revision: String,
        path: String,
        mode: String,
        original_hex: String,
        proof: GitPathProof,
        tasks: Box<EarlyTasks>,
    },
    Get {
        version: u8,
        tenant: String,
        repository: Uuid,
        epoch: i64,
        changeset: Uuid,
    },
}
fn invalid() -> Failure {
    Failure {
        status: 400,
        code: "invalid_early_change",
    }
}

pub(crate) async fn handle(
    bytes: &[u8],
    credential: &SecretToken,
    pool: Pool<Database>,
) -> Result<Value, Failure> {
    let wire: Wire = serde_json::from_slice(bytes).map_err(|_| invalid())?;
    let (version, tenant, repository, epoch) = match &wire {
        Wire::Save {
            version,
            tenant,
            repository,
            epoch,
            ..
        }
        | Wire::Get {
            version,
            tenant,
            repository,
            epoch,
            ..
        } => (*version, tenant, *repository, *epoch),
    };
    if version != 1 || epoch <= 0 || repository.is_nil() {
        return Err(invalid());
    }
    let scope = Scope::new(tenant, repository).map_err(metadata)?;
    let mut session = pool.get().await.map_err(|_| Failure {
        status: 503,
        code: "database_unavailable",
    })?;
    let db = &mut session.metadata;
    let owner = db
        .authorize(credential, &scope, Permission::ChangeWrite)
        .await
        .map_err(metadata)?;
    let workspace = db
        .authorize(credential, &scope, Permission::WorkspaceWrite)
        .await
        .map_err(metadata)?;
    let result = match wire {
        Wire::Save {
            git_revision,
            path,
            mode,
            original_hex,
            proof,
            tasks,
            ..
        } => {
            let pair = tokio::task::spawn_blocking(move || {
                SavedPair::verify(git_revision, path, mode, original_hex, *tasks, proof)
            })
            .await
            .map_err(|_| Failure {
                status: 500,
                code: "early_change_verifier_failed",
            })?
            .map_err(|_| invalid())?;
            db.save_early_pair(&owner, &workspace, epoch, &pair).await
        }
        Wire::Get { changeset, .. } => {
            db.read_early_pair(&owner, &workspace, epoch, changeset)
                .await
        }
    }
    .map_err(metadata)?;
    Ok(json!({"version":1,"result":result}))
}
