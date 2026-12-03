#!/usr/bin/env python3
"""Compare full workspaces from one local Git mirror and recover two real changes after an import fault."""

import argparse
from contextlib import ExitStack
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import runpy
import shutil
import signal
import subprocess
import sys
from threading import Event
from time import monotonic, sleep

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
from ci.recovery_host import FENCE, TENANT, git, run, uid

bootstrap = runpy.run_path(str(SCRIPTS / 'check-early-controller.py'))['bootstrap']
REV = 'd170e13a3236e025dbddb0c6deed8d708a02e0e1'
TARGET = 'crates/service/src/main.rs'
SECOND = 'Cargo.toml'
LANES = ('a', 'b')
ENV = {'PATH': os.defpath, 'LANG': 'C', 'GIT_CONFIG_NOSYSTEM': '1',
       'GIT_CONFIG_GLOBAL': os.devnull, 'GIT_TERMINAL_PROMPT': '0'}


def elapsed(start):
    return round(monotonic() - start, 6)


def edited(base, lane):
    return base + ('\n// Full-tree acceptance edit ' + lane + '\n').encode()


def write_pair(workspaces, base, other, start):
    # Trusted fixture tasks read a second file and edit the same nested file differently.
    # Ordinary writes to the workspace are timed separately from durable persistence.
    def edit(lane):
        directory = Path(workspaces[lane])
        assert (directory / SECOND).read_bytes() == other
        target = directory / TARGET
        assert target.read_bytes() == base
        target.write_bytes(edited(base, lane))
        assert target.read_bytes() == edited(base, lane)
        return elapsed(start)

    with ThreadPoolExecutor(2) as pool:
        return dict(zip(LANES, pool.map(edit, LANES)))


def verify_commit(repo, ref, original, lane):
    head = git(repo, 'rev-parse', ref).decode().strip()
    assert git(repo, 'show', '-s', '--format=%P', head).decode().strip() == REV
    assert git(repo, 'diff', '--name-only', '-z', REV, head) == TARGET.encode() + b'\0'
    assert git(repo, 'show', head + ':' + TARGET) == edited(original, lane)
    assert git(repo, 'ls-tree', REV, '--', TARGET).split()[0] == git(repo, 'ls-tree', head, '--', TARGET).split()[0]
    return head


def git_control(mirror, root, base, other):
    root.mkdir()
    workspaces = {lane: root / lane for lane in LANES}
    refs = {lane: 'control-' + root.name + '-' + lane for lane in LANES}
    start = monotonic()

    def command(directory, *argv, durable=False):
        fsync = ('-c', 'core.fsync=all', '-c', 'core.fsyncMethod=fsync') if durable else ()
        return run('git', '-c', 'core.hooksPath=/dev/null', '-c', 'checkout.workers=2',
                   '-c', 'user.name=CI fixture', '-c', 'user.email=ci@example.invalid',
                   *fsync, '-C', directory, *argv, env=ENV)

    # Git reads the common worktree registry when adding an entry. Register both
    # before checking files out so neither add sees a half-created peer entry.
    for lane in LANES:
        command(mirror, 'worktree', 'add', '--no-checkout', '--quiet', '-b', refs[lane], workspaces[lane], REV)

    def checkout(lane):
        command(workspaces[lane], 'reset', '--quiet', '--hard', REV)

    def save(lane):
        command(workspaces[lane], 'add', '--', TARGET, durable=True)
        command(workspaces[lane], 'commit', '--quiet', '-m', 'Retain independent source edit ' + lane, durable=True)

    with ThreadPoolExecutor(2) as pool:
        list(pool.map(checkout, LANES))
        ready = elapsed(start)
        writes = write_pair(workspaces, base, other, start)
        list(pool.map(save, LANES))
    saved = elapsed(start)
    for work in workspaces.values():
        command(mirror, 'worktree', 'remove', work)
    cleaned = elapsed(start)
    refs_after_cleanup = {lane: verify_commit(mirror, refs[lane], base, lane) for lane in LANES}
    git(mirror, 'fsck', '--full', '--strict')
    return {'workspaces_ready_s': ready, 'write_s': writes, 'both_commits_saved_s': saved,
            'cleanup_s': round(cleaned - saved, 6), 'total_through_cleanup_s': cleaned,
            'verified_retained_commits': refs_after_cleanup,
            'result_trees': {lane: git(mirror, 'rev-parse', head + '^{tree}').decode().strip()
                             for lane, head in refs_after_cleanup.items()}}


def pack(mirror, directory, binary, start):
    bundle = directory / 'source.bundle'
    git(mirror, 'bundle', 'create', bundle, 'refs/heads/main')
    bundled = elapsed(start)
    output = directory / 'pack'
    run(binary, 'git-import', '--packed', '--bundle', bundle, '--commit', 'git:sha1:' + REV,
        '--output', output, env=ENV, timeout=360)
    return {'bundle_s': bundled, 'bundle_and_conversion_s': elapsed(start), 'bundle_bytes': bundle.stat().st_size}


def import_command(service, owner):
    return [service.binary, 'client', '--socket', service.socket, '--credential-file', owner, 'source-import',
            *FENCE, '--pack', service.root / 'pack', '--state', service.root / 'import.json']


def service_for(binary, directory, database):
    directory.mkdir()
    dsn = directory / 'db.url'
    dsn.write_text('host=/var/run/th-early-ci-pg user=treeharbor_test dbname=' + database + '\n')
    return bootstrap(binary, dsn, directory)


def old_receipt(binary, mirror, directory):
    s, owner, _, _, tokens, _ = service_for(binary, directory, 'previous')
    try:
        with s.serving(owner):
            start = monotonic()
            result = pack(mirror, directory, binary, start)
            value = json.loads(run(*import_command(s, owner), timeout=420, env=s.env).stdout)['result']
            result.update(receipt_s=elapsed(start), registered_revision=value['revision'])
        return result
    finally:
        for token in tokens:
            s.admin('token-revoke', *s.scope, '--token-id', token)


def counts(container, database):
    sql = ('SELECT (SELECT count(*) FROM th_source_upload_items WHERE complete),'
           '(SELECT count(*) FROM th_bases),(SELECT count(*) FROM th_agent_runs),'
           '(SELECT count(*) FROM th_changesets),(SELECT count(*) FROM th_change_versions)')
    raw = run('docker', 'exec', container, 'psql', '-XAtq', '-v', 'ON_ERROR_STOP=1', '-U', 'treeharbor_test',
              '-d', database, '-c', sql).stdout
    return dict(zip(('complete_items', 'bases', 'runs', 'changes', 'versions'), map(int, raw.strip().split(b'|')), strict=True))


def interrupt(s, owner, mirror, container, database, start, capture_done, expected_changes=0):
    timings = pack(mirror, s.root, s.binary, start)
    with subprocess.Popen(import_command(s, owner), env=s.env, stdout=subprocess.PIPE) as proc:
        try:
            deadline = monotonic() + 180
            while proc.poll() is None and monotonic() < deadline:
                observation = counts(container, database)
                if observation['complete_items'] and not observation['bases']:
                    proc.send_signal(signal.SIGSTOP)
                    if not capture_done.wait(timeout=40):
                        raise RuntimeError('Writers did not complete and seal the capture before the import fault')
                    proc.kill()
                    assert proc.wait(timeout=10) == -signal.SIGKILL
                    assert (s.root / 'import.json').is_file()
                    after = counts(container, database)
                    assert after['complete_items'] and after['bases'] == after['versions'] == 0
                    assert after['changes'] == expected_changes
                    return {**timings, 'sigkill_s': elapsed(start), 'exit_signal': 'SIGKILL', 'after_kill': after,
                            'upload': json.loads((s.root / 'import.json').read_bytes())['upload']}
                sleep(0.15)
            raise RuntimeError('Did not interrupt an actual partially accepted import before the base receipt')
        finally:
            if proc.poll() is None:
                proc.kill()
            proc.wait(timeout=10)


def export_both(s, owner, bridge, binding, changes, original):
    proof = []
    for lane, change in zip(LANES, changes, strict=True):
        projection = uid()
        s.request(owner, 'projection_request', binding=binding, projection=projection, specification={
            'changeset': change['changeset'], 'version': 1, 'title': 'Retain nested edit ' + lane, 'ttl_seconds': 600})
        args = ('--socket', s.socket, '--projection', projection, '--epoch', '1')
        prepared = s.value('github', 'prepare', *args, '--credential-file', owner, '--key', uid(), timeout=240)['result']
        assert prepared['snapshot'] == change['result_snapshot'] and prepared['changeset'] == change['changeset']
        archive, output, bare = [s.root / uid() for _ in range(3)]
        s.value('github', 'export', *args, '--credential-file', bridge, '--output', archive, timeout=240)
        run(s.binary, 'git-export', '--git', '/usr/bin/git', '--pack', archive, '--output', output, timeout=240)
        git(s.root, 'clone', '--bare', '--quiet', output / 'history.bundle', bare)
        git(bare, 'fsck', '--strict', '--full')
        head = verify_commit(bare, 'refs/heads/main', original, lane)
        proof.append({'lane': lane, 'git_head': head, 'git_parent': REV, 'change': change['changeset'],
                      'run': change['run'], 'workspace': change['workspace'], 'version': change['version'],
                      'snapshot': change['result_snapshot'], 'git_tree': git(bare, 'rev-parse', head + '^{tree}').decode().strip(),
                      'sha256': hashlib.sha256(edited(original, lane)).hexdigest()})
    assert len({item['git_head'] for item in proof}) == 2
    return proof


def admit(s, owner, mirror, start):
    stages = pack(mirror, s.root, s.binary, start)
    receipt = json.loads(run(*import_command(s, owner), env=s.env, timeout=420).stdout)['result']
    return {**stages, 'receipt_s': elapsed(start), 'receipt': receipt}


def remove_layers(state, tool):
    tool('early-tree', 'detach')
    # The kernel creates privileged OverlayFS workdirs. Only clean up the five fixed
    # layer paths after verifying the operator has detached every mount.
    layers = [state / name for name in ('lower', 'base', 'upper', 'work', 'workspaces')]
    mounts = {row.split()[4] for row in Path('/proc/self/mountinfo').read_text().splitlines()}
    assert not any(m == str(state) or m.startswith(str(state) + '/') for m in mounts)
    run('sudo', '-n', 'rm', '-rf', '--', *layers)
    assert all(not path.exists() for path in layers)


def pending_ids(container, database):
    raw = run('docker', 'exec', container, 'psql', '-XAtq', '-v', 'ON_ERROR_STOP=1',
              '-U', 'treeharbor_test', '-d', database, '-c',
              'SELECT changeset FROM th_changesets WHERE latest_version=0 ORDER BY changeset').stdout
    return set(raw.decode().splitlines())


def stored_edits(container, database):
    rows = run('docker', 'exec', container, 'psql', '-XAtq', '-v', 'ON_ERROR_STOP=1',
               '-U', 'treeharbor_test', '-d', database, '-c',
               "SELECT lane, changeset, run, workspace, result_tree, encode(sha256(content),'hex') "
               "FROM th_early_changes ORDER BY lane").stdout.decode().splitlines()
    return [row.split('|') for row in rows]


def check_unpublished(s, owner, binding, changeset):
    request = s.root / 'projection-before-base.json'
    request.write_text(json.dumps({'action': 'projection_request', 'epoch': 1, 'key': uid(),
        'binding': binding, 'projection': uid(), 'specification': {
        'changeset': changeset, 'version': 1, 'title': 'Check publication before import', 'ttl_seconds': 600}}))
    response = run(s.binary, 'client', '--socket', s.socket, '--credential-file', owner,
                   'github', '--request', request, env=s.env, check=False)
    assert response.returncode and json.loads(response.stdout)['error']['code'] == 'not_found'


def verify_deposit(receipt, original, expected_trees, mirror):
    assert receipt['state'] == 'awaiting_base' and receipt['git_revision'] == 'git:sha1:' + REV
    assert receipt['tree'] == git(mirror, 'rev-parse', REV + '^{tree}').decode().strip()
    assert set(receipt['tasks']) == set(LANES)
    rows = [receipt['tasks'][lane] for lane in LANES]
    for lane, row in zip(LANES, rows, strict=True):
        assert row['state'] == 'awaiting_base'
        assert row['sha256'] == hashlib.sha256(edited(original, lane)).hexdigest()
        assert row['result_tree'] == expected_trees[lane]
    for field in ('changeset', 'workspace', 'run'):
        assert len({row[field] for row in rows}) == 2
    return [row['changeset'] for row in rows]


def crash_postgres(container):
    config = json.loads(run('docker', 'inspect', container).stdout)[0]['Config']
    assert 'TREEHARBOR_DISPOSABLE_CRASH_TRIAL=early-changeset-benchmark' in config['Env'], \
        'only the PostgreSQL container created for this crash trial may be stopped'
    run('docker', 'kill', '--signal', 'KILL', container)
    assert run('docker', 'inspect', '--format', '{{.State.ExitCode}}', container).stdout.strip() == b'137'
    run('docker', 'start', container)
    deadline = monotonic() + 60
    while monotonic() < deadline:
        check = run('docker', 'exec', container, 'psql', '-XAtq', '-U', 'treeharbor_test',
                    '-d', 'treeharbor_test', '-c', 'SELECT 1', check=False)
        if check.returncode == 0 and check.stdout.strip() == b'1':
            return
        sleep(.2)
    raise RuntimeError('PostgreSQL did not complete crash recovery')


def trial(args, mirror, base, other, *, fault, database, previous=False, expected_trees=None):
    binary = args.previous_binary if previous else args.binary
    examples = args.previous_examples if previous else args.examples
    s, owner, bridge, agent, tokens, setup = service_for(binary, args.root / database, database)
    state, binding = s.root / 'pair', uid()
    early = expected_trees is not None and not previous
    early_evidence = {}

    def tool(example, action, *argv):
        command = examples / example / ('workspace.py' if example == 'early-tree' else 'controller.py')
        return json.loads(run(sys.executable, '-IB', command, action, '--state', state, *argv,
                              env=ENV, timeout=240).stdout)

    try:
        with ExitStack() as hosts:
            service_process = hosts.enter_context(s.serving(owner))
            profile = s.client(owner, 'profile-put', '--key', uid(), *FENCE, '--full')['result']['profile_digest']
            s.request(owner, 'bind', binding=binding, specification=setup)
            assert counts(args.pg_container, database)['bases'] == 0
            start = monotonic()
            capture_done = Event()
            with ThreadPoolExecutor(1) as pool:
                if fault:
                    importer = pool.submit(interrupt, s, owner, mirror, args.pg_container, database, start,
                                           capture_done, 2 if early else 0)
                else:
                    importer = pool.submit(admit, s, owner, mirror, start)
                pair = tool('early-tree', 'prepare', '--source', mirror, '--git-commit', REV, '--path', TARGET,
                            '--tenant', TENANT, '--repository', s.repository, '--epoch', '1')
                ready = elapsed(start)
                writes = write_pair(pair['workspaces'], base, other, start)
                controller = ('--treeharbor', s.binary, '--socket', s.socket, '--credential-file', agent)
                if early:
                    deposit_args = (*controller, '--source', mirror)
                    deposited = tool('early-checkout', 'deposit', *deposit_args)
                    early_evidence['both_early_changesets_saved_s'] = elapsed(start)
                    capture = None  # The operator's deposit command includes local capture.
                    early_ids = [pair['changesets'][lane] for lane in LANES]
                    assert verify_deposit(deposited, base, expected_trees, mirror) == early_ids
                    early_evidence['receipts'] = deposited
                else:
                    records = tool('early-checkout', 'capture')
                    capture = elapsed(start)
                    for lane in LANES:
                        assert records[lane]['sha256'] == hashlib.sha256(edited(base, lane)).hexdigest()
                capture_done.set()
                before = counts(args.pg_container, database)
                assert before['bases'] == before['versions'] == 0 and before['changes'] == (2 if early else 0)
                if early:
                    assert pending_ids(args.pg_container, database) == set(early_ids)
                    if fault:
                        assert tool('early-checkout', 'deposit', *deposit_args) == deposited
                        rows = stored_edits(args.pg_container, database)
                        assert rows == [[lane, *(deposited['tasks'][lane][field] for field in (
                            'changeset', 'run', 'workspace', 'result_tree', 'sha256'))] for lane in LANES]
                        check_unpublished(s, owner, binding, early_ids[0])
                        early_evidence['premature_projection_error'] = 'not_found'
                if fault:
                    cleanup_start = monotonic()
                    remove_layers(state, tool)
                    cleanup_s, detached = elapsed(cleanup_start), elapsed(start)
                    if early:
                        shutil.rmtree(state)
                        assert not state.exists()
                stages = importer.result()
            if fault:
                if early:
                    service_process.kill()
                    assert service_process.wait(timeout=10) == -signal.SIGKILL
                hosts.close()
                if early:
                    crash_postgres(args.pg_container)
                hosts.enter_context(s.serving(owner))
                if early:
                    assert pending_ids(args.pg_container, database) == set(early_ids)
                    assert rows == stored_edits(args.pg_container, database)
                    early_evidence['persisted_edit_sha256_after_postgres_restart'] = {row[0]: row[-1] for row in rows}
                    state = s.root / 'replacement-pair'
                    assert not state.exists()
                    recovery = ('--epoch', '1', '--changeset', early_ids[1])
                    restored = tool('early-checkout', 'recover', *controller, *recovery)
                    assert not any((state / part).exists() for part in ('base', 'lower', 'upper', 'workspaces'))
                    assert verify_deposit(restored, base, expected_trees, mirror) == early_ids
                    early_evidence.update(recovered_before_import_s=elapsed(start),
                                          service_exit_signal='SIGKILL', postgres_exit_signal='SIGKILL')
                    still_pending = counts(args.pg_container, database)
                    assert still_pending['changes'] == 2 and still_pending['bases'] == still_pending['versions'] == 0
                    early_evidence['counts_after_restart'] = still_pending
                else:
                    assert records == tool('early-checkout', 'capture')
                for lane in LANES:
                    assert (state / 'captured' / lane).read_bytes() == edited(base, lane)
                receipt = json.loads(run(*import_command(s, owner), env=s.env, timeout=420).stdout)['result']
                assert receipt['upload'] == stages['upload'] and receipt['state'] == 'completed'
                admitted = elapsed(start)
            else:
                receipt, admitted = stages.pop('receipt'), stages['receipt_s']
            submit = ('--treeharbor', s.binary, '--socket', s.socket, '--credential-file', agent, '--pack', s.root/'pack',
                      '--import-state', s.root/'import.json', '--profile-digest', profile)
            saved = tool('early-checkout', 'submit', *submit)
            accepted = elapsed(start)
            if early:
                assert early_ids == [change['changeset'] for change in saved['changes']]
                for lane, native in zip(LANES, saved['changes'], strict=True):
                    deposit = deposited['tasks'][lane]
                    assert all(deposit[k] == native[k] for k in ('changeset', 'run', 'workspace'))
                assert pending_ids(args.pg_container, database) == set()
            assert saved['base'] == receipt['revision'] and saved['git_revision'] == 'git:sha1:' + REV
            for field in ('changeset', 'run', 'workspace', 'result_snapshot'):
                assert len({change[field] for change in saved['changes']}) == 2
            if not fault:
                cleanup_start = monotonic()
                remove_layers(state, tool)
                cleanup_s, detached = elapsed(cleanup_start), elapsed(start)
            for change in saved['changes']:
                assert change['base_revision'] == saved['base'] and change['version'] == 1
                assert s.client(agent, 'api-run-status', '--run', change['run'])['result']['state'] == 'closed'
            assert tool('early-checkout', 'submit', *submit) == saved
            after = counts(args.pg_container, database)
            assert after['bases'] == 1 and after['runs'] == after['changes'] == after['versions'] == 2
            for path in (state, s.root / 'pack'):
                shutil.rmtree(path)
            (s.root / 'source.bundle').unlink()
            cleaned = elapsed(start)
            result = {'workspaces_ready_s': ready, 'write_s': writes, 'capture_s': capture,
                      'workspace_cleanup_s': cleanup_s, 'layers_deleted_at_s': detached,
                      'native_counts_after_capture': before, 'import_stages': stages, 'source_receipt_s': admitted,
                      'both_changesets_saved_s': accepted, 'replay_and_remove_capture_completed_s': cleaned,
                      'native_base': saved['base'], 'result_snapshots': [c['result_snapshot'] for c in saved['changes']],
                      'after_replay': after}
            result.update(early_evidence)
            if fault:
                result['exports'] = export_both(s, owner, bridge, binding, saved['changes'], base)
                result['both_exports_verified_s'] = elapsed(start)
                if early:
                    assert {row['lane']: row['git_tree'] for row in result['exports']} == expected_trees
            return result
    finally:
        for token in tokens:
            s.admin('token-revoke', *s.scope, '--token-id', token)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('root', 'examples', 'binary', 'previous-binary', 'source', 'output'):
        parser.add_argument('--' + name, type=Path, required=True)
    parser.add_argument('--previous-examples', type=Path,
                        help='Compare two complete packaged early-tree paths in A–B–B–A order.')
    parser.add_argument('--early-changesets', action='store_true',
                        help='Compare durable service acknowledgements before full import and native readiness.')
    parser.add_argument('--pg-container', required=True)
    args = parser.parse_args()
    os.umask(0o077)
    # The runner supplies a fresh private root and an already local public checkout.
    start = monotonic()
    mirror = args.root / 'mirror.git'
    git(args.root, 'init', '--bare', '--quiet', '--template=', '-b', 'main', mirror)
    git(mirror, 'fetch', '--quiet', '--no-tags', args.source, REV + ':refs/heads/main')
    common = elapsed(start)
    base, other = (git(mirror, 'show', REV + ':' + path) for path in (TARGET, SECOND))
    report = {'pinned_git': REV, 'path': TARGET, 'simultaneous_workspaces': 2,
              'fixture_commits': int(git(mirror, 'rev-list', '--count', REV)),
              'fixture_files': git(mirror, 'ls-tree', '-rz', REV).count(b'\0'),
              'common_local_mirror_s': common, 'git': run('git', '--version').stdout.decode().strip(),
              'previous_core': run(args.previous_binary, '--version').stdout.decode().strip(),
              'candidate_core': run(args.binary, '--version').stdout.decode().strip()}
    report['git_before'] = git_control(mirror, args.root / 'before', base, other)
    print('Two Git worktrees retained and verified before trial', flush=True)
    expected_trees = report['git_before']['result_trees'] if args.early_changesets else None
    if args.early_changesets:
        assert args.previous_examples and report['previous_core'] == 'treeharbor 0.1.42-alpha.1'
    if args.previous_examples:
        clean = []
        order = ('baseline', 'candidate', 'candidate', 'baseline')
        for index, variant in enumerate(order, 1):
            values = trial(args, mirror, base, other, fault=False, database=f'clean_{index}',
                           previous=variant == 'baseline', expected_trees=expected_trees)
            clean.append({'variant': variant, **values})
            print(f'Clean {index}/4: {variant}, both ChangeSets at {values["both_changesets_saved_s"]} s', flush=True)
        report['clean_samples'] = clean
        report['candidate_sha256'] = hashlib.sha256(args.binary.read_bytes()).hexdigest()
        report['baseline_sha256'] = hashlib.sha256(args.previous_binary.read_bytes()).hexdigest()
    else:
        report['previous_full_native_earliest_possible_edit'] = old_receipt(
            args.previous_binary, mirror, args.root / 'old')
        report['early_clean'] = trial(args, mirror, base, other, fault=False, database='uninterrupted')
        print('Both changes saved from fresh clean import', flush=True)
        clean = [report['early_clean']]

    recovered = trial(args, mirror, base, other, fault=True, database='treeharbor_test',
                      expected_trees=expected_trees)
    report['early_full_tree'] = recovered
    for sample in clean:
        assert sample['native_base'] == recovered['native_base']
        assert sample['result_snapshots'] == recovered['result_snapshots']
    report['git_after'] = git_control(mirror, args.root / 'after', base, other)
    report['conditions'] = ('One Linux ARM64 runner, local Git mirror and warm OS page cache. Each TreeHarbor trial '
                            'starts with a provisioned service, empty repository database and fresh object store. '
                            'Full-file Git worktrees with durable branch commits bracket the trials. The cold native '
                            'timer includes bundling, conversion, upload, capture and acceptance of both edits. '
                            'The crash trial also deletes both views and restarts the service before native acceptance. '
                            'Network fetch, provisioning and builds are outside these times.')
    if args.previous_examples:
        a1, b1, b2, a2 = (sample['both_changesets_saved_s'] for sample in clean)
        report['changeset_seconds_saved_per_pair'] = [round(a1 - b1, 6), round(a2 - b2, 6)]
        report['checkout_sha'] = os.environ.get('GITHUB_SHA')
        print('Verified matching native base and both snapshots in all clean and recovered trials.')
    else:
        report['conditions'] += ' The previous full native measurement ends at its clean import receipt.'
    if args.early_changesets:
        assert report['git_after']['result_trees'] == expected_trees
        quicker = [s['both_early_changesets_saved_s'] for s in clean if s['variant'] == 'candidate']
        baseline = [s['both_changesets_saved_s'] for s in clean if s['variant'] == 'baseline']
        assert all(s['both_early_changesets_saved_s'] < s['source_receipt_s'] <= s['both_changesets_saved_s']
                   for s in [*clean, recovered] if 'both_early_changesets_saved_s' in s)
        report['native_version_seconds_saved_per_pair'] = report.pop('changeset_seconds_saved_per_pair')
        report['service_ack_seconds_saved_per_pair'] = [round(old-new, 6) for old, new in zip(baseline, quicker)]
        report['pre_import_ack_earlier_than_both_baselines'] = max(quicker) < min(baseline)
        report['conditions'] += (' The candidate also times the service receipt for both immutable changes '
            'awaiting their native base. The baseline first retains them on the service at native submission. '
            'The separate crash trial deletes the full pair directory and kills the service and PostgreSQL. '
            'Recovery uses one of the two ChangeSet IDs before resuming the original history import.')
    args.output.write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps(report, indent=2))


if __name__ == '__main__':
    main()
