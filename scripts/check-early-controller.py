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


def export(s, owner, bridge, binding, change, original, label, unchanged=None):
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
    if unchanged:
        path, data = unchanged
        assert git(bare, 'show', result['head'] + ':' + path) == data
        assert git(bare, 'ls-tree', result['head'], '--', path) == git(bare, 'ls-tree', original, '--', path)
    return {'lane': label, 'changeset': change['changeset'], 'projected_git': result['head'],
            'original_git': original, 'files_and_history_git_fsck': True}


def git_control(source, original, root):
    """Two copies of the same selected Git blob, then two durable Git refs."""
    root.mkdir()
    started = monotonic_ns()
    assert git(source, 'rev-parse', '--verify', original + '^{commit}').decode().strip() == original
    mode, kind, tail = git(source, 'ls-tree', '-z', original, '--', PATH).split(maxsplit=2)
    object_id, name = tail.split(b'\t')
    assert name == PATH.encode() + b'\0' and (mode, kind) == (b'100644', b'blob')
    raw = git(source, 'cat-file', 'blob', object_id.decode())
    assert raw == BASE
    for label in EDITS:
        directory = root / label
        directory.mkdir()
        (directory / PATH).write_bytes(raw)

    def retain(label):
        work = root / label
        index = root / (label + '.index')
        env = {'PATH': os.defpath, 'LANG': 'C', 'GIT_INDEX_FILE': str(index), 'GIT_CONFIG_NOSYSTEM': '1',
               'GIT_CONFIG_GLOBAL': os.devnull, 'GIT_TERMINAL_PROMPT': '0'}

        def plumbing(*args):
            value = run('git', '-c', 'core.hooksPath=/dev/null', '-c', 'core.fsync=all',
                        '-c', 'core.fsyncMethod=fsync', '-c', 'user.name=CI fixture', '-c', 'user.email=ci@example.invalid',
                        '-C', source, *args, env=env)
            return value.stdout.decode().strip()

        assert (work / PATH).read_bytes() == EDITS[label]
        blob = plumbing('hash-object', '-w', '--no-filters', work / PATH)
        plumbing('read-tree', original)
        plumbing('update-index', '--cacheinfo', '100644,' + blob + ',' + PATH)
        tree = plumbing('write-tree')
        head = plumbing('commit-tree', tree, '-p', original, '-m', 'Retain test edit ' + label)
        ref = 'refs/heads/ci-' + root.name + '-' + label
        plumbing('update-ref', ref, head, '0' * 40)
        return ref, head, monotonic_ns()

    with ThreadPoolExecutor(max_workers=2) as pool:
        editors = {label: pool.submit(edit, root / label, content) for label, content in EDITS.items()}
        writes = [p.result() for p in editors.values()]
        retained = {label: pool.submit(retain, label) for label in EDITS}
        refs = {label: p.result() for label, p in retained.items()}
    shutil.rmtree(root)
    for label, (ref, head, _) in refs.items():
        assert git(source, 'rev-parse', ref).decode().strip() == head
        assert git(source, 'rev-parse', ref + '^').decode().strip() == original
        assert git(source, 'diff', '--name-only', '-z', original, head) == PATH.encode() + b'\0'
        assert git(source, 'show', ref + ':' + PATH) == EDITS[label]
    return {'both_writes_seconds': round((max(writes) - started) / 1e9, 6),
            'both_git_refs_saved_seconds': round((max(t for _, _, t in refs.values()) - started) / 1e9, 6)}


def bootstrap(binary, dsn, root):
    s = Service(binary, root, uid())
    s.value('init', '--directory', root / 'state', '--database-url-file', dsn)
    s.admin('migrate')
    s.admin('repository-create', *s.scope, '--authority', 'connected')
    owner, owner_id = s.credential('owner', 'human', ['read', 'workspace.write', 'repository.write'], ttl=600)
    bridge, bridge_id = s.credential('bridge', 'bridge', ['host.read', 'host.publish'], ttl=600)
    agent, agent_id = s.credential('controller', 'agent', ['read', 'workspace.write', 'change.write'], ttl=600)
    setup = {'version': 1, 'app_id': 7, 'client_id': 'Iv1_public_test', 'bridge': 'bridge', 'upstream':
             {'installation_id': 9, 'repository_id': 11, 'owner_id': 13, 'owner': 'example-org', 'name': 'demo'}}
    return s, owner, bridge, agent, (owner_id, bridge_id, agent_id), setup


def verify(binary, dsn, container, root):
    repo, pack, bundle, state = (root / n for n in ('source', 'pack', 'source.bundle', 'tasks'))
    commit = fixture(repo)
    s, owner, bridge, agent, token_ids, setup = bootstrap(binary, dsn, root)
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
        git_before = git_control(repo, commit, root / 'control-before')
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
                           '--credential-file', agent, '--import-state', root / 'import.json', '--profile-digest', profile, '--pack', pack)
        accepted = monotonic_ns()
        git_after = git_control(repo, commit, root / 'control-after')
        assert saved['git_revision'] == 'git:sha1:' + commit and saved['base'] == base and len(saved['changes']) == 2
        for key in ('changeset', 'run', 'workspace', 'result_snapshot'):
            assert len({c[key] for c in saved['changes']}) == 2
        for change in saved['changes']:
            assert change['base_revision'] == base and change['version'] == 1
            assert change['run_origin'] == 'external_api' and change['execution_observed'] is False
            assert s.client(agent, 'api-run-status', '--run', change['run'])['result']['state'] == 'closed'
        replay = controller('submit', '--treeharbor', binary, '--socket', s.socket,
                            '--credential-file', agent, '--import-state', root / 'import.json', '--profile-digest', profile, '--pack', pack)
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
                              '--credential-file', agent, '--import-state', root / 'import.json', '--profile-digest', profile, '--pack', wrong_pack,
                              directory=negative, check=False)
        assert rejected.returncode != 0 and row_count('th_agent_runs') == 2
        mismatch = json.loads((root / 'import.json').read_text())
        mismatch['pack_fingerprint'] = 'sha256:' + '0' * 64
        other_journal = root / 'mismatched-import.json'
        other_journal.write_text(json.dumps(mismatch))
        rejected = controller('submit', '--treeharbor', binary, '--socket', s.socket,
                              '--credential-file', agent, '--import-state', other_journal,
                              '--profile-digest', profile, '--pack', pack, directory=negative, check=False)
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
    for token in token_ids:
        s.admin('token-revoke', *s.scope, '--token-id', token)

    def seconds(mark):
        return round((mark - started) / 1e9, 6)

    return {'version': 1, 'binary': run(binary, '--version').stdout.decode().strip(),
            'fixture_files': EXTRA_FILES + 1, 'selected_path': PATH, 'pinned_git_head': commit,
            'targeted_git_controls': {'before': git_before, 'after': git_after},
            'both_edits_before_native_base_registered': after_writes == 0,
            'native_bases_observed_after_both_writes': after_writes,
            'elapsed_seconds': {'checkout_ready': seconds(prepared), 'write_a': seconds(writes['a']),
                                'write_b': seconds(writes['b']), 'both_edits_captured': seconds(captured),
                                'bundle_and_conversion_done': seconds(converted), 'source_import_receipt': seconds(admitted),
                                'both_changes_saved_and_closed': seconds(accepted),
                                'retry_and_negative_check_done': seconds(negative_done)},
            'projection_export_and_verification_duration_seconds': round((done - negative_done) / 1e9, 6),
            'elapsed_including_negative_check_seconds': seconds(done),
            'other_commit_with_same_selected_bytes_rejected': True, 'mismatched_import_journal_rejected': True,
            'changes': proof}


def verify_readonly_input(binary, dsn, container, root):
    """A separate, untimed native-admission and Git-export check on its own database."""
    repo, pack, bundle = (root / n for n in ('source', 'pack', 'source.bundle'))
    repo.mkdir()
    git(repo, 'init', '--quiet', '--template=', '-b', 'main')
    path, data = 'policy.json', b'{"a":20,"b":30}\n'
    (repo / PATH).write_bytes(BASE)
    (repo / path).write_bytes(data)
    git(repo, 'add', '--all')
    git(repo, 'commit', '--quiet', '-m', 'Pin policy and target')
    commit = git(repo, 'rev-parse', 'HEAD').decode().strip()
    s, owner, bridge, agent, token_ids, setup = bootstrap(binary, dsn, root)
    binding = uid()

    def controller(state, *args, check=True):
        return run(sys.executable, '-I', CONTROLLER, *args, '--state', state, check=check,
                   env={'PATH': os.defpath, 'LANG': 'C'})

    def edited_pair(name):
        state = root / name
        controller(state, 'prepare', '--source', repo, '--git-commit', commit, '--path', PATH,
                   '--input', path, '--tenant', TENANT, '--repository', s.repository, '--epoch', '1')
        command = ('import json, pathlib, sys; label=sys.argv[1]; '
                   'limits=json.loads(pathlib.Path("policy.json").read_text()); '
                   'p=pathlib.Path("shared.txt"); assert p.read_bytes()==b"limit=10\\n"; '
                   'p.write_text("limit=%d\\n" % limits[label])')
        with ThreadPoolExecutor(max_workers=2) as pool:
            jobs = [pool.submit(subprocess.run, [sys.executable, '-I', '-c', command, label],
                                cwd=state / 'workspaces' / label, env={'PATH': os.defpath, 'LANG': 'C'},
                                check=True, timeout=15) for label in EDITS]
            for job in jobs:
                job.result()
        controller(state, 'capture')
        shutil.rmtree(state / 'workspaces')
        return state

    journal = root / 'import.json'
    try:
        with s.serving(owner):
            s.request(owner, 'bind', binding=binding, specification=setup)
            allowed = s.client(owner, 'profile-put', '--key', uid(), *FENCE, '--path', PATH, '--path', path)['result']['profile_digest']
            denied = s.client(owner, 'profile-put', '--key', uid(), *FENCE, '--path', PATH)['result']['profile_digest']
            state = edited_pair('permitted')
            omitted = edited_pair('omitted')
            git(repo, 'bundle', 'create', bundle, 'refs/heads/main')
            run(binary, 'git-import', '--packed', '--bundle', bundle, '--commit', 'git:sha1:' + commit, '--output', pack)
            s.client(owner, 'source-import', *FENCE, '--pack', pack, '--state', journal)
            submit = ('submit', '--treeharbor', binary, '--socket', s.socket, '--credential-file', agent,
                      '--import-state', journal, '--pack', pack)
            rejected = controller(omitted, *submit, '--profile-digest', denied, check=False)
            assert rejected.returncode != 0 and not (omitted / 'a-operations.json').exists()
            assert run('docker', 'exec', container, 'psql', '-XAtq', '-U', 'treeharbor_test', '-d', 'treeharbor_input',
                       '-c', 'SELECT count(*) FROM th_changesets').stdout.strip() == b'0'
            ids = json.loads((omitted / 'intent.json').read_bytes())['tasks']['a']
            s.client(agent, 'api-run-close', '--key', uid(), *FENCE, '--run', ids['run'], '--generation', '1')
            saved = json.loads(controller(state, *submit, '--profile-digest', allowed).stdout)
            replay = json.loads(controller(state, *submit, '--profile-digest', allowed).stdout)
            assert saved == replay and len({v['changeset'] for v in saved['changes']}) == 2
            assert all(v['run_origin'] == 'external_api' and v['execution_observed'] is False for v in saved['changes'])
            for directory in (state, omitted, repo, pack):
                shutil.rmtree(directory)
            bundle.unlink()
            proof = [export(s, owner, bridge, binding, change, commit, label, unchanged=(path, data))
                     for label, change in zip(EDITS, saved['changes'], strict=True)]
    finally:
        for token in token_ids:
            s.admin('token-revoke', *s.scope, '--token-id', token)
    return {'version': 1, 'binary': run(binary, '--version').stdout.decode().strip(), 'input': path, 'editable': PATH,
            'omitted_input_rejected_before_acceptance': True, 'retry_returned_same_changes': True,
            'input_blob_and_mode_preserved_in_both_git_exports': True, 'changes': proof}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, required=True)
    parser.add_argument('--database-url-file', type=Path, required=True)
    parser.add_argument('--pg-container', required=True)
    parser.add_argument('--readonly-input', action='store_true', help='Verify the separate two-file scenario')
    args = parser.parse_args()
    os.umask(0o077)
    assert os.getuid() != 0
    with tempfile.TemporaryDirectory(prefix='th-early-', dir='/tmp') as tmp:
        check = verify_readonly_input if args.readonly_input else verify
        result = check(args.binary.resolve(strict=True), args.database_url_file.resolve(strict=True), args.pg_container, Path(tmp))
    print(json.dumps(result, indent=2))
    if not args.readonly_input and not result['both_edits_before_native_base_registered']:
        sys.exit('Both changes survived, but an early completion was not observed on this runner.')
