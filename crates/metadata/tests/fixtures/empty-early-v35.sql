-- Test fixture only. The product supports forward migrations.
DROP TRIGGER th_early_workspace_id ON th_workspaces;
DROP TRIGGER th_early_run_id ON th_agent_runs;
DROP TRIGGER th_early_upload_id ON th_change_uploads;
DROP FUNCTION th_respect_early_identity();
DROP FUNCTION th_early_completed_import(text,uuid,bigint,text,bytea,text);
DROP INDEX th_early_source_finish,th_awaiting_native_base;
DROP TABLE th_early_changes,th_early_pairs;
ALTER TABLE th_changesets DROP CONSTRAINT th_changesets_latest_version_check;
ALTER TABLE th_changesets ADD CHECK(latest_version>0);
