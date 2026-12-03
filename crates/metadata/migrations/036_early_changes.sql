-- A ChangeSet awaiting its native base owns an identity and zero admitted versions.
ALTER TABLE th_changesets DROP CONSTRAINT th_changesets_latest_version_check;
ALTER TABLE th_changesets ADD CHECK (latest_version >= 0);

CREATE TABLE th_early_pairs (
    tenant text NOT NULL,
    repository uuid NOT NULL,
    pair uuid NOT NULL,
    principal text NOT NULL,
    epoch bigint NOT NULL CHECK (epoch > 0),
    git_revision text NOT NULL,
    tree text NOT NULL,
    path text NOT NULL,
    mode text NOT NULL CHECK (mode IN ('100644','100755')),
    original bytea NOT NULL CHECK (octet_length(original) <= 1048576),
    preimage_sha256 text NOT NULL CHECK (preimage_sha256 ~ '^[0-9a-f]{64}$'),
    fingerprint bytea NOT NULL CHECK (octet_length(fingerprint) = 32),
    PRIMARY KEY (tenant,repository,pair),
    FOREIGN KEY (tenant,repository,pair) REFERENCES th_changesets(tenant,repository,changeset)
);

CREATE TABLE th_early_changes (
    tenant text NOT NULL,
    repository uuid NOT NULL,
    pair uuid NOT NULL,
    lane text NOT NULL CHECK (lane IN ('a','b')),
    changeset uuid NOT NULL,
    run uuid NOT NULL,
    workspace uuid NOT NULL,
    upload uuid NOT NULL,
    mode text NOT NULL CHECK (mode IN ('100644','100755')),
    content bytea NOT NULL CHECK (octet_length(content) <= 1048576),
    sha256 text NOT NULL CHECK (sha256 ~ '^[0-9a-f]{64}$'),
    operations bytea NOT NULL CHECK (octet_length(operations) = 32),
    result_tree text NOT NULL,
    PRIMARY KEY (tenant,repository,changeset),
    UNIQUE (tenant,repository,pair,lane),
    UNIQUE (tenant,repository,run),
    UNIQUE (tenant,repository,workspace),
    UNIQUE (tenant,repository,upload),
    FOREIGN KEY (tenant,repository,changeset) REFERENCES th_changesets(tenant,repository,changeset),
    FOREIGN KEY (tenant,repository,pair) REFERENCES th_early_pairs(tenant,repository,pair)
);

CREATE TRIGGER th_early_pair_immutable BEFORE UPDATE OR DELETE ON th_early_pairs
    FOR EACH ROW EXECUTE FUNCTION th_reject_immutable_update();
CREATE TRIGGER th_early_change_immutable BEFORE UPDATE OR DELETE ON th_early_changes
    FOR EACH ROW EXECUTE FUNCTION th_reject_immutable_update();
CREATE INDEX th_awaiting_native_base ON th_changesets(tenant,repository) WHERE latest_version=0;

-- Reuse the exact completed importer receipt when binding a reserved run and
-- when admitting its native version. An origin without a completed import
-- is insufficient. Only the requested root revision qualifies.
CREATE INDEX th_early_source_finish ON th_operations(tenant,repository,(result->>'revision')) WHERE kind='source.finish.v1';
CREATE FUNCTION th_early_completed_import(q_tenant text,q_repo uuid,q_epoch bigint,q_native text,q_digest bytea,q_git text)
RETURNS boolean LANGUAGE sql STABLE AS $$
    SELECT EXISTS (
        SELECT 1 FROM th_operations o
        JOIN th_source_uploads u ON (u.tenant,u.repository)=(o.tenant,o.repository)
             AND u.upload::text=(o.result->>'upload')
        JOIN th_source_upload_items i ON (i.tenant,i.repository,i.upload)=(u.tenant,u.repository,u.upload)
        WHERE o.tenant=q_tenant AND o.repository=q_repo AND o.kind='source.finish.v1'
          AND o.result->>'revision'=q_native AND u.authority='connected' AND u.epoch=q_epoch
          AND u.state='completed' AND i.digest=q_digest AND i.kind=5 AND i.complete AND i.git_origin=q_git
    )
$$;

-- The scope lock serializes these insertions with creation of the early pair.
-- Other authenticated writers cannot consume a reserved execution or upload ID.
CREATE FUNCTION th_respect_early_identity() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE valid boolean;
BEGIN
    IF TG_TABLE_NAME='th_workspaces' THEN
        SELECT p.principal=NEW.principal AND p.epoch=NEW.epoch AND NEW.delivery='api'
          INTO valid FROM th_early_changes c JOIN th_early_pairs p USING(tenant,repository,pair)
          WHERE c.tenant=NEW.tenant AND c.repository=NEW.repository AND c.workspace=NEW.workspace;
    ELSIF TG_TABLE_NAME='th_agent_runs' THEN
        SELECT p.principal=NEW.principal AND p.epoch=NEW.epoch AND c.workspace=NEW.workspace
               AND c.run=NEW.run AND NEW.origin='external_api' AND NEW.workspace_generation=1
          INTO valid FROM th_early_changes c JOIN th_early_pairs p USING(tenant,repository,pair)
          WHERE c.tenant=NEW.tenant AND c.repository=NEW.repository AND (c.run=NEW.run OR c.workspace=NEW.workspace)
          ORDER BY (c.run=NEW.run AND c.workspace=NEW.workspace) LIMIT 1;
    ELSE
        SELECT p.principal=NEW.principal AND p.epoch=NEW.epoch AND c.run=NEW.run
               AND NEW.authority='connected' AND NEW.workspace_generation=1
          INTO valid FROM th_early_changes c JOIN th_early_pairs p USING(tenant,repository,pair)
          WHERE c.tenant=NEW.tenant AND c.repository=NEW.repository AND c.upload=NEW.upload;
    END IF;
    IF valid IS FALSE THEN
        RAISE EXCEPTION 'identity reserved by an early change' USING ERRCODE='23514';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER th_early_workspace_id BEFORE INSERT ON th_workspaces FOR EACH ROW EXECUTE FUNCTION th_respect_early_identity();
CREATE TRIGGER th_early_run_id BEFORE INSERT ON th_agent_runs FOR EACH ROW EXECUTE FUNCTION th_respect_early_identity();
CREATE TRIGGER th_early_upload_id BEFORE INSERT ON th_change_uploads FOR EACH ROW EXECUTE FUNCTION th_respect_early_identity();
