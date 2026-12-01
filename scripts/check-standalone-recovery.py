#!/usr/bin/env python3
"""Recover a checked but unpublished change on a second disposable Linux host."""
import argparse
from contextlib import ExitStack
from hashlib import sha256
import importlib.util
import io
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tarfile
import uuid

from ci.recovery_host import git, graph


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def digest(value):
    return sha256(json.dumps(value, sort_keys=True, separators=(',', ':')).encode()).hexdigest()


def read(path):
    return json.loads(path.read_bytes())


def write(path, value):
    with path.open('x') as out:
        json.dump(value, out, sort_keys=True)
        out.write('\n')


def uid():
    return str(uuid.uuid4())


def boot():
    return Path('/proc/sys/kernel/random/boot_id').read_text().strip()


def add_file(archive, name, data, mode):
    entry = tarfile.TarInfo(name)
    entry.mode, entry.size = mode, len(data)
    archive.addfile(entry, io.BytesIO(data))


def fixture_image(h, native, expected=None):
    # Each runner supplies its own signed package and distro BusyBox. The backup
    # carries only their digests. Normalized layer headers and image configuration
    # let the recovery machine reproduce the exact image named in the policy.
    sources = {'init': h.binary.with_name('treeharbor-runtime-init'),
               'probe': Path('examples/standalone/task.sh'), 'bin/busybox': Path('/bin/busybox')}
    inputs = {}
    layer = io.BytesIO()
    with tarfile.open(fileobj=layer, mode='w', format=tarfile.USTAR_FORMAT) as tar:
        directory = tarfile.TarInfo('bin')
        directory.type, directory.mode = tarfile.DIRTYPE, 0o755
        tar.addfile(directory)
        for name, path in sources.items():
            contents = path.read_bytes()
            inputs[name] = sha256(contents).hexdigest()
            if expected is not None:
                require(inputs[name] == expected[name], 'validator image input changed: ' + name)
            add_file(tar, name, contents, 0o755)
    layer_bytes = layer.getvalue()
    config = json.dumps({'architecture': 'amd64', 'os': 'linux', 'config': {},
                         'rootfs': {'type': 'layers', 'diff_ids': ['sha256:' + sha256(layer_bytes).hexdigest()]}},
                        sort_keys=True, separators=(',', ':')).encode()
    image = sha256(config).hexdigest()
    tag = 'treeharbor-standalone-recovery:fixture'
    manifest = json.dumps([{'Config': image + '.json', 'RepoTags': [tag], 'Layers': ['layer.tar']}]).encode()
    archive = h.root / 'validator.tar'
    with tarfile.open(archive, mode='w', format=tarfile.USTAR_FORMAT) as tar:
        add_file(tar, 'manifest.json', manifest, 0o644)
        add_file(tar, image + '.json', config, 0o644)
        add_file(tar, 'layer.tar', layer_bytes, 0o644)
    native.managed.docker('image', 'load', '--input', archive)
    identity = native.managed.docker('image', 'inspect', '--format={{.Id}}', tag).stdout.strip()
    require(identity == 'sha256:' + image, 'loaded image digest differs from its configuration')
    return identity, inputs


def export(h, directory):
    receipt = h.value('client', '--socket', h.socket, '--credential-file', h.reviewer,
                      'git-export', '--epoch', '1', '--output', directory)
    mapping = read(directory / 'manifest.json')
    require(receipt['export'] == mapping and receipt['snapshot']['repository'] == h.repository and
            receipt['snapshot']['authority'] == 'standalone' and receipt['snapshot']['epoch'] == 1, 'wrong export')
    bare = directory.with_suffix('.git')
    git(h.root, 'clone', '--quiet', '--bare', directory / 'history.bundle', bare)
    refs = dict(line.split() for line in git(bare, 'for-each-ref', '--format=%(refname) %(objectname)', 'refs/heads').decode().splitlines())
    require(refs == {name: ref['git'] for name, ref in mapping['refs'].items()}, 'Git branch map differs')
    require(set(git(bare, 'rev-list', '--all').decode().splitlines()) == set(mapping['commits'].values()), 'incomplete commit map')
    return {'native_refs': receipt['snapshot']['refs'], 'commits': mapping['commits'],
            'graphs': {ref: graph(bare, ref, 'same.txt') for ref in sorted(refs)}}


def histories(h, changes, checks):
    return {'changes': {f'{c}/{v}': digest(h.client('diff', '--authority', 'standalone', '--epoch', '1', 'change',
                        '--changeset', c, '--version', str(v), credential=h.reviewer)) for c, v in changes},
            'checks': {c: digest(h.native('check_status', h.ci, run=c)) for c in checks}}


def run_check(h, prepared, placement):
    check = uid()
    case = {'candidate': prepared['candidate'], 'candidate_snapshot': prepared['snapshot'], 'check': check}
    h.native('check_assign', h.integrator, candidate=case['candidate'], name='tests', run=check, validator='ci')
    h.prepare_check(case, *placement, b'alpha\n')
    evidence = h.completed_check(case, h.start(case))
    h.native('check_release', h.ci, run=check)
    h.cleanup_workspace(case, already_drained=True)
    require(h.native('check_status', h.ci, run=check) == evidence, 'lost the completed check')
    return check


def require_denied(reply, code):
    require(reply.returncode != 0 and json.loads(reply.stdout)['error']['code'] == code,
            'expected the service to refuse the operation with ' + code)


def donor(h, native, folder):
    h.setup(empty_source=True, demo_busybox=Path('/bin/busybox'))
    initial = h.image
    h.image, image_inputs = fixture_image(h, native)
    if h.image != initial:
        native.managed.docker('image', 'rm', initial)
    h.exercise(overlap_only=True)
    main = h.main_ref()
    h.native('ref_create', h.policy_admin, name='checkpoint', head=main['head'], policy=main['policy'])
    # The demo's existing protected policy permits either the combined edit or alpha.
    # Save a real agent's proposal to return to alpha, then stop before landing it.
    case = h.case('isolation', 'alpha\n', h.secret, base=main['head'], source=b'alpha + beta\n', selected=True)
    h.finish(case, h.start(case))
    change = h.seal(case)
    h.cleanup_workspace(case)
    entry = h.enqueue_main(change, case['credential'])
    candidate = h.advance('main', h.journals / 'pending.json')
    require(candidate['state'] == 'checking' and candidate['entry'] == entry and candidate['policy'] == main['policy'], 'wrong pending candidate')
    _, node, slot, mount, profile = h.placement_profile(timeout=15000)
    check = run_check(h, candidate, (node, slot, mount))
    review = uid()
    approval = h.native('review', h.reviewer, candidate=candidate['candidate'], review=review, decision='approve')
    require(approval['review'] == review and approval['candidate'] == candidate['candidate'] and
            approval['decision'] == 'approve' and not approval['revoked'], 'missing source approval')
    require(h.main_ref() == main, 'the pending change was published before backup')
    reference = export(h, h.root / 'before')
    require(len(reference['commits']) == 7 and len(h.saved_changes) == 5 and len(h.saved_checks) == 4,
            'missing two-agent conflict, accepted versions or check records')
    data = {'repository': h.repository, 'schema': h.schema, 'boot': boot(), 'cluster': h.sql('SELECT system_identifier FROM pg_control_system()'),
            'image': h.image, 'image_inputs': image_inputs, 'profile': profile, 'main': main, 'change': change, 'entry': entry, 'candidate': candidate,
            'check': check, 'review': review, 'source_graph': reference,
            'changes': h.saved_changes, 'checks': h.saved_checks, 'history': histories(h, h.saved_changes, h.saved_checks)}
    for journal in h.journals.iterdir():
        require(journal.is_file() and not journal.is_symlink() and b'thv1_' not in journal.read_bytes(),
                'unexpected private state in the queue journals')
    native.cold_restore.backup_completed_demo(h, native.managed, folder / 'backup')
    data['manifest'] = sha256((folder / 'backup' / 'manifest.json').read_bytes()).hexdigest()
    write(folder / 'checkpoint.json', data)
    print('Saved a green check and approval for an unpublished change, the entire native history and the pinned runtime image.')


def issue(h, cleanup, name, permissions, new_node=False):
    grants = [a for p in permissions for a in ('--permission', p)]
    if new_node:
        h.admin('principal-create', '--tenant', 'managed-ci', '--principal', name, '--kind', 'node')
        h.admin('access-set', *h.scope, '--principal', name, *grants)
    path = h.root / (name + '.json')
    issued = h.admin('token-issue', *h.scope, '--principal', name, *grants, '--ttl-seconds', '300', '--output', path)
    cleanup.callback(h.admin, 'token-revoke', *h.scope, '--token-id', issued['token_id'])
    return path


def start(h, managed):
    with (h.root / 'restored-service.log').open('a') as log:
        h.server = subprocess.Popen([h.binary, 'serve', '--config', h.config], env=h.env, stdout=log, stderr=subprocess.STDOUT)
    h.children.append(h.server)
    managed.wait_until(lambda: h.server.poll() is not None or h.client('repository-info', credential=h.reviewer, check=False).returncode == 0)
    require(h.server.poll() is None and h.client('repository-info', credential=h.reviewer)['authority'] == 'standalone', 'restored service unavailable')


def stop(h):
    h.server.terminate()
    h.server.wait(timeout=10)


def stage(h, data, folder, url_file, pg_restore):
    manifest, dest = data['manifest'], h.root / 'stage'
    require(boot() != data['boot'] and h.sql('SELECT system_identifier FROM pg_control_system()') != data['cluster'], 'source host or cluster reused')
    opts = ('--manifest-sha256', manifest)
    require(h.value('backup', 'verify', '--backup', folder / 'backup', *opts)['complete'], 'incomplete cold backup')
    staged = h.value('backup', 'restore-stage', '--backup', folder / 'backup', *opts, '--directory', dest,
                     '--database-url-file', url_file, '--pg-restore', pg_restore, '--isolated-target')
    h.database = staged['database']
    require(re.fullmatch(r'th_restore_[0-9a-f]{32}', h.database) and staged['revoked_tokens'] > 0 and
            h.sql('SELECT count(*) FROM th_access_tokens WHERE revoked_at IS NULL') == '0', 'old credentials still active')
    common = ('--stage', dest, *opts, '--writers-stopped')
    quarantine = h.value('backup', 'restore-quarantine', *common)
    require(quarantine['changes']['nodes_disabled'] == 2 and quarantine['changes']['candidates_cancelled'] == 1 and
            quarantine['changes']['queue_cancelled'] == 1, 'unexpected outstanding work at quarantine')
    active = h.value('backup', 'restore-configure', *common, '--old-infrastructure-fenced')
    require(not active['service_started'] and not active['credentials_issued'], 'unexpected automatic startup')
    h.config, h.socket = Path(active['config']), Path(active['socket'])
    return staged['revoked_tokens']


def receiver(h, native, folder, url_file, pg_restore, result):
    data = read(folder / 'checkpoint.json')
    h.repository = str(uuid.UUID(data['repository']))
    h.scope[-1] = h.repository
    require(re.fullmatch(r'th_test_[0-9a-f]{32}', data['schema']) and re.fullmatch(r'sha256:[0-9a-f]{64}', data['image']), 'wrong fixture')
    h.schema = data['schema']
    revoked = stage(h, data, folder, url_file, pg_restore)
    h.image, _ = fixture_image(h, native, data['image_inputs'])
    require(h.image == data['image'], 'approved runtime image unavailable')
    old = data['candidate']['candidate']
    with ExitStack() as cleanup:
        h.reviewer = issue(h, cleanup, 'reviewer', ['read', 'review'])
        h.integrator = issue(h, cleanup, 'integrator', ['read', 'integration.control'])
        h.ci = issue(h, cleanup, 'ci', ['read', 'validation.report'])
        h.agents = [issue(h, cleanup, 'agent-a', ['read', 'queue.request'])]
        start(h, native.managed)
        try:
            require(h.main_ref() == data['main'] and export(h, h.root / 'restored') == data['source_graph'], 'restored source or policy differs')
            require(histories(h, data['changes'], data['checks']) == data['history'], 'accepted change or historical validation differs')
            cancelled = h.native('queue_status', h.reviewer, entry=data['entry'])
            require(cancelled['state'] == 'cancelled' and cancelled['reason'] == 'restore_quarantine' and
                    h.native('candidate_status', h.reviewer, candidate=old)['state'] == 'cancelled', 'old queue admission survived quarantine')
            require_denied(h.native('land', h.integrator, candidate=old, check=False), 'integration_state_changed')
            name = 'replacement-node'
            token = issue(h, cleanup, name, ['runtime.control'], new_node=True)
            root = h.root / name
            identity = h.value('node', 'initialize', '--root', root, '--tenant', 'managed-ci', '--principal', name)
            h.admin('node-register', '--tenant', 'managed-ci', '--principal', name, '--storage', identity['storage'])
            h.nodes.append({'root': root, 'credential': token, 'storage': identity['storage']})
            h.transport = h.root / 'proxy'
            h.transport.mkdir(mode=0o700)
            h.start_proxy()
            _, node, slot, mount, profile = h.placement_profile(timeout=15000)
            require(profile == data['profile'], 'provision the exact approved execution profile')
            h.journals = h.root / 'queue'
            h.journals.mkdir(mode=0o700)
            entry = h.enqueue_main(data['change'], h.agents[0])
            current = h.advance('main', h.journals / 'replacement.json')
            candidate = current['candidate']
            require(entry != data['entry'] and candidate != old and current['state'] == 'checking' and
                    all(current[k] == data['candidate'][k] for k in ('policy', 'expected_head', 'expected_generation', 'snapshot')),
                    'new admission does not refer to the preserved change and branch')
            require_denied(h.native('land', h.integrator, candidate=candidate, check=False), 'admission_blocked')
            require_denied(h.native('check_assign', h.integrator, candidate=candidate, name='tests', run=data['check'], validator='ci', check=False), 'integration_state_changed')
            check = run_check(h, current, (node, slot, mount))
            require_denied(h.native('land', h.integrator, candidate=candidate, check=False), 'admission_blocked')
            require_denied(h.native('review', h.reviewer, candidate=candidate, review=data['review'], decision='approve', check=False), 'idempotency_conflict')
            review = uid()
            h.native('review', h.reviewer, candidate=candidate, review=review, decision='approve')
            landed = h.native('land', h.integrator, key='land-replacement', candidate=candidate)
            require(landed['state'] == 'landed' and landed['revision'] == current['revision'], 'new candidate did not land')
            stop(h)
            start(h, native.managed)
            require(h.native('land', h.integrator, key='land-replacement', candidate=candidate) == landed and
                    h.main_ref()['generation'] == data['main']['generation'] + 1 and h.main_ref()['policy'] == data['main']['policy'],
                    'retry advanced the branch twice or changed policy')
            output = export(h, h.root / 'landed')
            before = data['source_graph']['graphs']['refs/heads/checkpoint']
            after = output['graphs']['refs/heads/main']
            require(output['graphs']['refs/heads/checkpoint'] == before and after['parent'].split()[0] == before['head'] and
                    after['file_sha256'] == sha256(b'alpha\n').hexdigest() and before['file_sha256'] == sha256(b'alpha + beta\n').hexdigest() and
                    all(output['commits'].get(k) == v for k, v in data['source_graph']['commits'].items()), 'final Git history differs')
        finally:
            if h.server.poll() is None:
                stop(h)
    require(h.sql('SELECT count(*) FROM th_access_tokens WHERE revoked_at IS NULL') == '0', 'temporary access remains')
    require(h.value('backup', 'verify', '--backup', folder / 'backup', '--manifest-sha256', data['manifest'])['complete'], 'original backup changed')
    write(result, {'version': 1, 'package': subprocess.check_output([h.binary, '--version'], text=True).strip(),
          'repository': h.repository, 'manifest': data['manifest'], 'runtime_image': h.image, 'policy': current['policy'],
          'change': data['change']['changeset'], 'change_version': data['change']['version'], 'snapshot': current['snapshot'],
          'source_boot': data['boot'], 'target_boot': boot(), 'historical_change_versions': len(data['changes']), 'historical_checks': len(data['checks']),
          'old_tokens_revoked': revoked, 'active_tokens_after_trial': 0, 'old': {'candidate': old, 'entry': data['entry'], 'check': data['check'], 'review': data['review']},
          'new': {'candidate': candidate, 'entry': entry, 'check': check, 'review': review, 'revision': landed['revision']},
          'git_before': before, 'git_after': after, 'source_commits': len(data['source_graph']['commits']), 'final_commits': len(output['commits']),
          'retry_after_restart': True, 'old_admission_refused': True, 'fresh_review_required': True})
    print('Verified the old merge was refused, a fresh gVisor check and review landed the same change once, and Git retained both histories.')


def main():
    os.umask(0o077)
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('phase', choices=['standalone-donor', 'standalone-restore'])
    p.add_argument('folder', type=Path)
    p.add_argument('--binary', required=True, type=Path)
    p.add_argument('--database-url-file', required=True, type=Path)
    p.add_argument('--pg-tool', required=True, type=Path)
    p.add_argument('--result', type=Path)
    a = p.parse_args()
    binary = a.binary.resolve(strict=True)
    os.environ.update(TH_TEST_SERVICE_BINARY=str(binary), TH_TEST_RUNTIME_INIT=str(binary.with_name('treeharbor-runtime-init')),
                      TH_RUNTIME_DATABASE_URL=a.database_url_file.read_text().strip())
    package = binary.parents[1]
    os.chdir(package)
    sys.path.insert(0, str(package / 'scripts'))
    spec = importlib.util.spec_from_file_location('signed_checks', package / 'scripts/test-native-checks.py')
    native = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(native)

    class Recorder(native.Checks):
        def __init__(self):
            super().__init__()
            self.saved_changes, self.saved_checks = [], []

        def seal(self, *args, **kwargs):
            change = super().seal(*args, **kwargs)
            self.saved_changes.append((change['changeset'], change['version']))
            return change

        def completed_check(self, case, child, *args, **kwargs):
            value = super().completed_check(case, child, *args, **kwargs)
            self.saved_checks.append(case['check'])
            return value

    h = Recorder()
    try:
        if a.phase == 'standalone-donor':
            donor(h, native, a.folder)
        else:
            receiver(h, native, a.folder, a.database_url_file, a.pg_tool, a.result)
    finally:
        h.cleanup()


if __name__ == '__main__':
    main()
