//! Retain provider facts and compare with the independently authenticated inbox.
use super::*;
use serde::{Deserialize, Serialize};
use treeharbor_github_contract::{
    deliveries::{DeliveryAttempt, DeliveryDetails},
    restore_delivery::RestoreDeliveryReport,
};
const KIND: &str = "github.restore.delivery.v1";

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restore_delivery_wire_rejects_asserted_receipt_and_preserves_exact_attempt() {
        let v: Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/restore-delivery-v1.json"
        ))
        .unwrap();
        let wire: WireCommand = serde_json::from_value(v["request"].clone()).unwrap();
        assert_eq!(wire.permission(), Permission::HostRead);
        let WireCommand::RestoreDeliveryRecord { specification, .. } = wire else {
            panic!()
        };
        specification.validate().unwrap();
        specification
            .report
            .validate(&specification.report.before.attempt)
            .unwrap();
        assert!(specification.report.capture_consistent());
        assert_eq!(json!(specification), v["request"]["specification"]);
        assert_eq!(
            restore_digest(&specification).unwrap(),
            v["specification_sha256"]
        );
        for field in [
            "inbox",
            "prior_dispatch_settled",
            "event_processing_verified",
            "publication_authorized",
        ] {
            let mut bad = v["request"].clone();
            bad["specification"][field] = json!(true);
            assert!(serde_json::from_value::<WireCommand>(bad).is_err());
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct RestoreDeliveryContext {
    pub version: u8,
    pub context: RestoreContext,
    pub context_sha256: String,
    pub recovery: Uuid,
    pub provider_id: i64,
    pub channel: Uuid,
    pub callback_url: String,
    pub expected: DeliveryAttempt,
    pub retained_details: Option<DeliveryDetails>,
    pub publication_authorized: bool,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RestoreDeliveryEvidence {
    pub version: u8,
    pub binding: Uuid,
    pub manifest_sha256: String,
    pub context_sha256: String,
    pub recovery: Uuid,
    pub provider_id: i64,
    pub report: RestoreDeliveryReport,
}
fn identity(recovery: Uuid, provider_id: i64) -> Result<()> {
    uuid(recovery)?;
    if provider_id <= 0 {
        return Err(Error::Invalid("restore delivery identity"));
    }
    Ok(())
}
impl RestoreDeliveryEvidence {
    fn validate(&self) -> Result<()> {
        uuid(self.binding)?;
        identity(self.recovery, self.provider_id)?;
        restore::digest_valid(&self.manifest_sha256)?;
        restore::digest_valid(&self.context_sha256)?;
        if self.version != 1 {
            return Err(Error::Invalid("restore delivery evidence"));
        }
        Ok(())
    }
}
async fn retained(
    tx: &Transaction<'_>,
    auth: &Authorization,
    epoch: i64,
    binding: Uuid,
    manifest: &str,
    recovery: Uuid,
    provider_id: i64,
) -> Result<RestoreDeliveryContext> {
    identity(recovery, provider_id)?;
    let ctx =
        restore::retained_context(tx, auth, epoch, binding, manifest, Permission::HostRead).await?;
    let saved = ctx
        .redeliveries
        .iter()
        .find(|a| a.recovery == recovery && a.provider_id == provider_id)
        .ok_or(Error::NotFound)?;
    let r = recovery::load(tx, auth.scope(), recovery).await?;
    let a = recovery::attempt(tx, auth.scope(), recovery, provider_id).await?;
    let channel: Uuid = r.get("channel");
    let binding_epoch = ctx.recorded_epoch()?;
    if r.get::<_, Uuid>("binding") != binding
        || r.get::<_, i64>("epoch") != binding_epoch
        || !ctx
            .recoveries
            .iter()
            .any(|r| r.recovery == recovery && r.channel == channel)
    {
        return Err(Error::Fenced);
    }
    let s = auth.scope();
    let ch = tx.query_one("SELECT state,epoch,binding FROM th_github_event_channels WHERE tenant=$1 AND repository=$2 AND channel=$3", &[&s.tenant(), &s.repository(), &channel]).await?;
    if ch.get::<_, String>("state") != "revoked"
        || ch.get::<_, i64>("epoch") != binding_epoch
        || ch.get::<_, Uuid>("binding") != binding
    {
        return Err(Error::HostEventState);
    }
    let expected = recovery::observed(&a)?;
    if expected.id != provider_id as u64 || expected.guid != saved.delivery {
        return Err(Error::SchemaMismatch);
    }
    expected
        .validate(
            ctx.specification.upstream.installation_id,
            ctx.specification.upstream.repository_id,
            r.get("now_ms"),
        )
        .map_err(|_| Error::SchemaMismatch)?;
    let callback_url: String = r.get("callback_url");
    treeharbor_github_contract::deliveries::callback_url(&callback_url)
        .map_err(|_| Error::SchemaMismatch)?;
    let retained_details = recovery::details(&a)?;
    if let Some(d) = &retained_details {
        d.validate(
            ctx.specification.upstream.installation_id,
            ctx.specification.upstream.repository_id,
        )
        .map_err(|_| Error::SchemaMismatch)?;
        if !d.attempt.same_attempt(&expected) {
            return Err(Error::SchemaMismatch);
        }
    }
    Ok(RestoreDeliveryContext {
        version: 1,
        context_sha256: restore_digest(&ctx)?,
        context: ctx,
        recovery,
        provider_id,
        channel,
        callback_url,
        expected,
        retained_details,
        publication_authorized: false,
    })
}
impl Metadata {
    pub async fn github_restore_delivery_context(
        &mut self,
        auth: &Authorization,
        epoch: i64,
        binding: Uuid,
        manifest: &str,
        recovery: Uuid,
        provider_id: i64,
    ) -> Result<Value> {
        let tx = self.client.transaction().await?;
        settings(&tx).await?;
        repository_lock(&tx, auth.scope(), false).await?;
        let result = retained(&tx, auth, epoch, binding, manifest, recovery, provider_id).await?;
        context(&tx, auth, epoch, Permission::HostRead).await?;
        tx.commit().await?;
        Ok(json!(result))
    }
    pub async fn record_github_restore_delivery(
        &mut self,
        auth: &Authorization,
        cmd: &Command,
        spec: &RestoreDeliveryEvidence,
    ) -> Result<Value> {
        spec.validate()?;
        let m = match self
            .begin(request(auth, cmd, KIND, json!([1, spec]))?)
            .await?
        {
            Begin::Replay(v) => return Ok(v),
            Begin::Fresh(m) => m,
        };
        let ctx = retained(
            &m.tx,
            auth,
            cmd.epoch,
            spec.binding,
            &spec.manifest_sha256,
            spec.recovery,
            spec.provider_id,
        )
        .await?;
        if ctx.context_sha256 != spec.context_sha256 {
            return Err(Error::RestoreContextChanged);
        }
        let r = &spec.report;
        r.validate(&ctx.expected)
            .map_err(|_| Error::Invalid("restore delivery report"))?;
        if r.app_id != ctx.context.specification.app_id
            || r.installation_id != ctx.context.specification.upstream.installation_id
            || r.repository_id != ctx.context.specification.upstream.repository_id
            || r.callback_url != ctx.callback_url
        {
            return Err(Error::HostEventState);
        }
        let now: i64 =
            m.tx.query_one(
                "SELECT (extract(epoch FROM clock_timestamp())*1000)::bigint",
                &[],
            )
            .await?
            .get(0);
        if r.finished_at_unix_ms > now.saturating_add(5000)
            || r.finished_at_unix_ms < now.saturating_sub(120_000)
        {
            return Err(Error::Invalid("restore delivery capture time"));
        }
        let consistent = r.capture_consistent();
        let classification = if !consistent {
            "changed_during_capture"
        } else if let Some(d) = &ctx.retained_details {
            if d.payload_sha256 == r.after.payload_sha256 {
                "matches_retained_payload"
            } else {
                "differs_from_retained_payload"
            }
        } else {
            "no_retained_payload"
        };
        let inbox = if consistent {
            recovery::inbox_against(
                &m.tx,
                auth.scope(),
                ctx.channel,
                ctx.expected.guid,
                Some(&r.after.payload_sha256),
            )
            .await?
        } else {
            json!({"state":"capture_inconsistent"})
        };
        let receipt = json!({"version":1,"key":cmd.key,"tenant":auth.scope().tenant(),"repository":auth.scope().repository(),"epoch":cmd.epoch,
            "recorded_by":auth.principal(),"specification":spec,"capture_consistent":consistent,"classification":classification,"inbox":inbox,
            "prior_dispatch_settled":false,"event_processing_verified":false,"reconciliation_complete":false,"publication_authorized":false});
        m.complete(receipt, vec![]).await
    }
    pub async fn github_restore_delivery(
        &mut self,
        auth: &Authorization,
        key: &str,
    ) -> Result<Value> {
        crate::identifier(key, 128)?;
        let tx = self.client.transaction().await?;
        settings(&tx).await?;
        let s = auth.scope();
        repository_lock(&tx, s, false).await?;
        auth.check_transaction(&tx, s, auth.principal(), Permission::Read)
            .await?;
        let value: Value = tx.query_opt("SELECT result FROM th_operations WHERE tenant=$1 AND repository=$2 AND key=$3 AND kind=$4", &[&s.tenant(), &s.repository(), &key, &KIND]).await?.ok_or(Error::NotFound)?.get(0);
        auth.check_transaction(&tx, s, auth.principal(), Permission::Read)
            .await?;
        tx.commit().await?;
        Ok(value)
    }
}
