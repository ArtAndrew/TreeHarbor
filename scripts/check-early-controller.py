#!/usr/bin/env python3
"""Measure two real local edits and verify both accepted changes from a fresh Connected service."""

import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
from time import monotonic_ns

from ci.recovery_host import FENCE, TENANT, Service, git, graph, run, uid

SCRIPTS = Path(__file__).resolve().parent
CONTROLLER = SCRIPTS.parent / 'examples/early-checkout/controller.py'
PATH = 'shared.txt'
BASE = b'limit=10\n'
EDITS = {'a': b'limit=20\n', 'b': b'limit=30\n'}
EXTRA_FILES = 1536


def fixture(repo):
    repo.mkdir()
    git(repo, 'init', '--quiet', '--template=', '-b', 'main')
    (repo / PATH).write_bytes(BASE)
    files = repo / 'parts'
    files.mkdir()
    for i in range(EXTRA_FILES):
        (files / f'{i:04d}').write_bytes(hashlib.shake_256(str(i).encode()).digest(1024))
    git(repo, 'add', '--all')
    git(repo, 'commit', '--quiet', '-m', 'Set the shared limit and retain unrelated source')
    return git(repo, 'rev-parse', 'HEAD').decode().strip()


def edit(directory, wanted):
    # This trusted synthetic process only gets a directory and the two public
    # fixture values. It cannot inherit service or package-download credentials.
    script = ('from pathlib import Path; import sys; p=Path(sys.argv[1]); '
              'assert p.read_bytes()==bytes.fromhex(sys.argv[2]); '
              'p.write_bytes(bytes.fromhex(sys.argv[3])); '
              'assert p.read_bytes()==bytes.fromhex(sys.argv[3])')
    subprocess.run([sys.executable, '-I', '-c', script, PATH, BASE.hex(), wanted.hex()],
                   cwd=directory, env={'PATH': os.defpath, 'LANG': 'C'}, check=True, timeout=30)
    return monotonic_ns()


def export(s, owner, bridge, binding, change, original, label):
    projection = uid()
    spec = {'changeset': change['changeset'], 'version': 1, 'title': 'Edit shared limit ' + label, 'ttl_seconds': 600}
    s.request(owner, 'projection_request', binding=binding, projection=projection, specification=spec)
    prepared = s.projection_command(owner, 'prepare', projection, '--key', uid())['result']
    assert prepared['snapshot'] == change['result_snapshot'] and prepared['changeset'] == change['changeset']
    pack, dest, bare = [s.root / uid() for _ in range(3)]
    s.projection_command(bridge, 'export', projection, '--output', pack)
    run(s.binary, 'git-export', '--git', '/usr/bin/git', '--pack', pack, '--output', dest)
    git(s.root, 'clone', '--quiet', '--bare', dest / 'history.bundle', bare)
    result = graph(bare, path=PATH)  # includes git fsck --full --strict
    assert result['parent'] == original and result['commits'] == 2
    assert git(bare, 'diff', '--name-only', '-z', original, result['head']) == PATH.encode() + b'\0'
    assert git(bare, 'show', result['head'] + ':' + PATH) == EDITS[label]
    return {'lane': label, 'changeset': change['changeset'], 'projected_git': result['head'],
            'original_git': original, 'files_and_history_git_fsck': True}


def verify(binary, dsn, container, root):
    repo, pack, bundle, state = (root / n for n in ('source', 'pack', 'source.bundle', 'tasks'))
    commit = fixture(repo)
    s = Service(binary, root, uid())
    s.value('init', '--directory', root / 'state', '--database-url-file', dsn)
    s.admin('migrate')
    s.admin('repository-create', *s.scope, '--authority', 'connected')
    owner, owner_id = s.credential('owner', 'human', ['read', 'workspace.write', 'repository.write'], ttl=600)
    bridge, bridge_id = s.credential('bridge', 'bridge', ['host.read', 'host.publish'], ttl=600)
    agent, agent_id = s.credential('controller', 'agent', ['read', 'workspace.write', 'change.write'], ttl=600)
    setup = {'version': 1, 'app_id': 7, 'client_id': 'Iv1_public_test', 'bridge': 'bridge', 'upstream':
             {'installation_id': 9, 'repository_id': 11, 'owner_id': 13, 'owner': 'example-org', 'name': 'demo'}}
    binding = uid()

    def controller(*args, directory=state, check=True):
        proc = run(sys.executable, '-I', CONTROLLER, *args, '--state', directory, check=check,
                   env={'PATH': os.defpath, 'LANG': 'C'}, timeout=150)
        return json.loads(proc.stdout) if check else proc

    def row_count(table):
        assert table in ('th_bases', 'th_agent_runs', 'th_changesets', 'th_change_versions')
        count = run('docker', 'exec', container, 'psql', '-XAtq', '-v', 'ON_ERROR_STOP=1',
                    '-U', 'treeharbor_test', '-d', 'treeharbor_test', '-c', f'SELECT count(*) FROM {table}')
        return int(count.stdout)

    def admit():
        git(repo, 'bundle', 'create', bundle, 'refs/heads/main')
        run(binary, 'git-import', '--packed', '--bundle', bundle, '--commit', 'git:sha1:' + commit, '--output', pack)
        conversion = monotonic_ns()
        base = s.client(owner, 'source-import', *FENCE, '--pack', pack, '--state', root / 'import.json')['result']
        return base['revision'], conversion, monotonic_ns()

    with s.serving(owner):
        profile = s.client(owner, 'profile-put', '--key', uid(), *FENCE, '--full')['result']['profile_digest']
        s.request(owner, 'bind', binding=binding, specification=setup)
        assert row_count('th_bases') == 0
        with ThreadPoolExecutor(max_workers=3) as pool:
            started = monotonic_ns()
            admission = pool.submit(admit)
            controller('prepare', '--source', repo, '--git-commit', commit, '--path', PATH,
                       '--tenant', TENANT, '--repository', s.repository, '--epoch', '1')
            prepared = monotonic_ns()
            files = state / 'workspaces'
            writers = {name: pool.submit(edit, files / name, wanted) for name, wanted in EDITS.items()}
            writes = {name: job.result() for name, job in writers.items()}
            # Observe the database after both processes exit: a delayed reply
            # cannot make an already registered base appear to be overlapped.
            after_writes = row_count('th_bases')
            controller('capture')
            captured = monotonic_ns()
            if files.exists():
                shutil.rmtree(files)
            base, converted, admitted = admission.result()
        assert row_count('th_bases') == 1
        saved = controller('submit', '--treeharbor', binary, '--socket', s.socket,
                           '--credential-file', agent, '--profile-digest', profile, '--pack', pack)
        accepted = monotonic_ns()
        assert saved['git_revision'] == 'git:sha1:' + commit and saved['base'] == base and len(saved['changes']) == 2
        for key in ('changeset', 'run', 'workspace', 'result_snapshot'):
            assert len({c[key] for c in saved['changes']}) == 2
        for change in saved['changes']:
            assert change['base_revision'] == base and change['version'] == 1
            assert change['run_origin'] == 'external_api' and change['execution_observed'] is False
            assert s.client(agent, 'api-run-status', '--run', change['run'])['result']['state'] == 'closed'
        replay = controller('submit', '--treeharbor', binary, '--socket', s.socket,
                            '--credential-file', agent, '--profile-digest', profile, '--pack', pack)
        assert replay['changes'] == saved['changes']
        assert row_count('th_changesets') == row_count('th_change_versions') == 2
        # A fresh pair selects the identical file bytes; a separately converted
        # commit changes ONLY a different file. No run may be recorded for it.
        negative, wrong_pack, wrong_bundle = [root / n for n in ('negative', 'other-pack', 'other.bundle')]
        controller('prepare', '--source', repo, '--git-commit', commit, '--path', PATH,
                   '--tenant', TENANT, '--repository', s.repository, '--epoch', '1', directory=negative)
        for name, data in EDITS.items():
            edit(negative / 'workspaces' / name, data)
        controller('capture', directory=negative)
        (repo / 'parts/0000').write_bytes(b'different adjacent file\n')
        git(repo, 'commit', '-am', 'Change only the adjacent file')
        other = git(repo, 'rev-parse', 'HEAD').decode().strip()
        assert other != commit and git(repo, 'show', other + ':' + PATH) == BASE
        git(repo, 'bundle', 'create', wrong_bundle, 'refs/heads/main')
        run(binary, 'git-import', '--packed', '--bundle', wrong_bundle, '--commit', 'git:sha1:' + other, '--output', wrong_pack)
        assert row_count('th_agent_runs') == 2
        rejected = controller('submit', '--treeharbor', binary, '--socket', s.socket,
                              '--credential-file', agent, '--profile-digest', profile, '--pack', wrong_pack,
                              directory=negative, check=False)
        assert rejected.returncode != 0 and row_count('th_agent_runs') == 2
        negative_done = monotonic_ns()
        # Projections must reproduce both independent edits solely from the
        # service after all source/capture material has been removed.
        for path in (repo, state, pack, wrong_pack, negative):
            shutil.rmtree(path)
        bundle.unlink()
        wrong_bundle.unlink()
        proof = []
        for name, change in zip(EDITS, saved['changes'], strict=True):
            proof.append(export(s, owner, bridge, binding, change, commit, name))
        assert proof[0]['projected_git'] != proof[1]['projected_git']
        done = monotonic_ns()
    for token in (owner_id, bridge_id, agent_id):
        s.admin('token-revoke', *s.scope, '--token-id', token)

    def seconds(mark):
        return round((mark - started) / 1e9, 6)

    return {'version': 1, 'binary': run(binary, '--version').stdout.decode().strip(),
            'fixture_files': EXTRA_FILES + 1, 'selected_path': PATH, 'pinned_git_head': commit,
            'both_edits_before_native_base_registered': after_writes == 0,
            'native_bases_observed_after_both_writes': after_writes,
            'elapsed_seconds': {'checkout_ready': seconds(prepared), 'write_a': seconds(writes['a']),
                                'write_b': seconds(writes['b']), 'both_edits_captured': seconds(captured),
                                'bundle_and_conversion_done': seconds(converted), 'source_import_receipt': seconds(admitted),
                                'both_changes_saved_and_closed': seconds(accepted),
                                'retry_and_negative_check_done': seconds(negative_done)},
            'projection_export_and_verification_duration_seconds': round((done - negative_done) / 1e9, 6),
            'elapsed_including_negative_check_seconds': seconds(done),
            'other_commit_with_same_selected_bytes_rejected': True, 'changes': proof}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, required=True)
    parser.add_argument('--database-url-file', type=Path, required=True)
    parser.add_argument('--pg-container', required=True)
    args = parser.parse_args()
    os.umask(0o077)
    assert os.getuid() != 0
    with tempfile.TemporaryDirectory(prefix='th-early-', dir='/tmp') as tmp:
        result = verify(args.binary.resolve(strict=True), args.database_url_file.resolve(strict=True), args.pg_container, Path(tmp))
    print(json.dumps(result, indent=2))
    if not result['both_edits_before_native_base_registered']:
        sys.exit('Both changes survived, but an early completion was not observed on this runner.')
