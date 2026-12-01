//! Authenticated complete-source reads with a repository-scoped retention root.
use crate::{
    Authority, Error, Metadata, Result, Scope,
    access::{Authorization, Permission, repository_lock},
    catalog::{lease_pin_in, settings},
    preparations::Preparation,
    reads::{ReadBatch, ReadNode, ReadSession},
};
use tokio_postgres::Transaction;
use treeharbor_core::{ObjectId, RevisionRef};
use treeharbor_storage::ManagedStore;
use uuid::Uuid;

#[derive(Clone, Copy, Debug)]
pub struct ExportFence {
    pub authority: Authority,
    pub epoch: i64,
    pub revision: ObjectId,
}
pub struct SourceExport {
    auth: Authorization,
    fence: Fence,
    snapshot: ObjectId,
    session: ReadSession,
}
#[derive(Clone)]
enum Fence {
    RestoreDecision {
        epoch: i64,
        key: String,
    },
    Source {
        fence: ExportFence,
        retained_pull: Option<Uuid>,
    },
    GithubProjection {
        epoch: i64,
        projection: Uuid,
    },
    FrozenHandoff {
        epoch: i64,
        key: String,
        revision: ObjectId,
    },
    Preparation(Box<Preparation>),
}
async fn input(
    tx: &Transaction<'_>,
    auth: &Authorization,
    fence: &Fence,
) -> Result<(ObjectId, ObjectId, String)> {
    match fence {
        Fence::RestoreDecision { epoch, key } => {
            let source =
                crate::github::restore_mappings::source_context(tx, auth, *epoch, key).await?;
            Ok((source.root, source.snapshot, source.holder))
        }
        Fence::Source {
            fence,
            retained_pull,
        } => {
            let (snapshot, pin) = context(tx, auth, *fence, *retained_pull).await?;
            Ok((fence.revision, snapshot, pin))
        }
        Fence::GithubProjection { epoch, projection } => {
            crate::github::projections::export_context(tx, auth, *epoch, *projection).await
        }
        Fence::FrozenHandoff {
            epoch,
            key,
            revision,
        } => crate::integration::handoff::export_context(tx, auth, *epoch, key, *revision).await,
        Fence::Preparation(plan) => crate::preparations::git_source_context(tx, auth, plan).await,
    }
}
impl SourceExport {
    pub fn root(&self) -> ReadNode {
        self.session.root()
    }
    pub fn snapshot(&self) -> ObjectId {
        self.snapshot
    }
    pub(crate) fn scope(&self) -> &Scope {
        self.auth.scope()
    }

    pub(crate) fn session(&self) -> &ReadSession {
        &self.session
    }

    pub(crate) fn is_preparation(&self) -> bool {
        matches!(self.fence, Fence::Preparation(_))
    }

    pub(crate) async fn validate_in(&self, tx: &Transaction<'_>) -> Result<()> {
        let (revision, snapshot, _) = input(tx, &self.auth, &self.fence).await?;
        if snapshot != self.snapshot || revision != self.root().id() {
            return Err(Error::ReadScope);
        }
        Ok(())
    }
}
async fn context(
    tx: &Transaction<'_>,
    auth: &Authorization,
    fence: ExportFence,
    retained_pull: Option<Uuid>,
) -> Result<(ObjectId, String)> {
    if fence.epoch <= 0 {
        return Err(Error::Invalid("export epoch"));
    }
    let s = auth.scope();
    auth.check_transaction(tx, s, auth.principal(), Permission::Read)
        .await?;
    let repo = tx
        .query_one(
            "SELECT authority,epoch,state FROM th_repositories WHERE tenant=$1 AND repository=$2",
            &[&s.tenant(), &s.repository()],
        )
        .await?;
    if repo.get::<_, String>(0) != fence.authority.as_str()
        || repo.get::<_, i64>(1) != fence.epoch
        || repo.get::<_, String>(2) != "active"
    {
        return Err(Error::Fenced);
    }
    let row = if let Some(pull) = retained_pull {
        if fence.authority != Authority::Connected || pull.is_nil() {
            return Err(Error::Invalid("retained pull export"));
        }
        tx.query_opt(
            "SELECT v.result_snapshot, p.pin_holder FROM th_github_pulls p
             JOIN th_github_projections g USING (tenant, repository, binding, epoch, projection, native_commit)
             JOIN th_change_versions v USING (tenant, repository, changeset, version)
             JOIN th_object_pins pin ON pin.tenant=p.tenant AND pin.repository=p.repository
                 AND pin.holder=p.pin_holder AND pin.digest=p.native_commit
             WHERE p.tenant=$1 AND p.repository=$2 AND p.pull=$3 AND p.epoch=$4
                 AND p.native_commit=$5 AND p.state='observed' AND p.pull_number IS NOT NULL",
            &[&s.tenant(), &s.repository(), &pull, &fence.epoch, &fence.revision.as_bytes().as_slice()],
        ).await?
    } else {
        let revision = RevisionRef::Native(fence.revision).to_string();
        tx.query_opt("SELECT snapshot,pin_holder FROM th_bases WHERE tenant=$1 AND repository=$2 AND revision=$3", &[&s.tenant(), &s.repository(), &revision]).await?
    }.ok_or(Error::NotFound)?;
    let snapshot = ObjectId::from_bytes(
        row.get::<_, Vec<u8>>(0)
            .try_into()
            .map_err(|_| Error::SchemaMismatch)?,
    );
    auth.check_transaction(tx, s, auth.principal(), Permission::Read)
        .await?;
    Ok((snapshot, row.get(1)))
}
impl Metadata {
    pub async fn open_restore_source_export(
        &mut self,
        auth: &Authorization,
        epoch: i64,
        key: &str,
        ttl: i32,
    ) -> Result<SourceExport> {
        self.open_export(
            auth,
            Fence::RestoreDecision {
                epoch,
                key: key.into(),
            },
            ttl,
        )
        .await
    }
    pub async fn open_source_export(
        &mut self,
        auth: &Authorization,
        fence: ExportFence,
        ttl: i32,
    ) -> Result<SourceExport> {
        self.open_selected_source_export(auth, fence, None, ttl)
            .await
    }
    /// With a pull ID, read only the exact immutable proposal observed by the host.
    pub async fn open_selected_source_export(
        &mut self,
        auth: &Authorization,
        fence: ExportFence,
        retained_pull: Option<Uuid>,
        ttl: i32,
    ) -> Result<SourceExport> {
        self.open_export(
            auth,
            Fence::Source {
                fence,
                retained_pull,
            },
            ttl,
        )
        .await
    }
    pub async fn open_github_projection_export(
        &mut self,
        auth: &Authorization,
        epoch: i64,
        projection: Uuid,
        ttl: i32,
    ) -> Result<SourceExport> {
        self.open_export(auth, Fence::GithubProjection { epoch, projection }, ttl)
            .await
    }
    pub async fn open_frozen_handoff_export(
        &mut self,
        auth: &Authorization,
        epoch: i64,
        key: &str,
        revision: ObjectId,
        ttl: i32,
    ) -> Result<SourceExport> {
        self.open_export(
            auth,
            Fence::FrozenHandoff {
                epoch,
                key: key.into(),
                revision,
            },
            ttl,
        )
        .await
    }
    /// Read only the complete source of this exact live Git preparation.
    pub async fn open_git_preparation_source(
        &mut self,
        auth: &Authorization,
        plan: &Preparation,
        ttl: i32,
    ) -> Result<SourceExport> {
        self.open_export(auth, Fence::Preparation(Box::new(plan.clone())), ttl)
            .await
    }

    async fn open_export(
        &mut self,
        auth: &Authorization,
        fence: Fence,
        ttl: i32,
    ) -> Result<SourceExport> {
        let tx = self.client.transaction().await?;
        settings(&tx).await?;
        repository_lock(&tx, auth.scope(), true).await?;
        let (revision, snapshot, holder) = input(&tx, auth, &fence).await?;
        let lease = lease_pin_in(&tx, auth.scope(), &holder, Uuid::new_v4(), ttl).await?;
        if lease.key().id() != revision {
            return Err(Error::ReadScope);
        }
        input(&tx, auth, &fence).await?;
        tx.commit().await?;
        Ok(SourceExport {
            auth: auth.clone(),
            fence,
            snapshot,
            session: ReadSession::from_lease(lease),
        })
    }
    async fn check_source_export(&mut self, read: &SourceExport) -> Result<()> {
        let tx = self.client.transaction().await?;
        settings(&tx).await?;
        repository_lock(&tx, read.auth.scope(), false).await?;
        read.validate_in(&tx).await?;
        tx.commit().await?;
        Ok(())
    }
    pub async fn read_source_export(
        &mut self,
        read: &SourceExport,
        store: &ManagedStore,
        nodes: &[ReadNode],
        byte_limit: u64,
    ) -> Result<ReadBatch> {
        if read.is_preparation() {
            return self
                .open_preparation_read(read, store, nodes, byte_limit)
                .await;
        }
        self.check_source_export(read).await?;
        self.open_read_prefix(&read.session, store, nodes, byte_limit)
            .await
    }
    /// Close even when revoked/fenced. A cancellation instead leaves an expiring hold.
    pub async fn finish_source_export(&mut self, read: SourceExport) -> Result<()> {
        let check = self.check_source_export(&read).await;
        let close = self.close_read_session(read.session).await;
        check?;
        close
    }
}
