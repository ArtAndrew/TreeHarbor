#!/usr/bin/env python3
"""Exercise the signed Connected publisher after a cold restore on a second host."""
import argparse
from contextlib import ExitStack, contextmanager
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import tempfile
import time
import uuid

from ci.recovery_host import FENCE, Service, import_public_sources, run, uid, write
from ci.recovery_sources import REPOSITORY, REPOSITORY_ID, api, inventory as public_inventory


OWNER, NAME = REPOSITORY.split('/')
OWNER_ID = 347269067
TTL = 300


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def load(path):
    return json.loads(path.read_bytes())


def digest(value, domain=b''):
    data = json.dumps(value, ensure_ascii=False, sort_keys=True, separators=(',', ':')).encode()
    return hashlib.sha256(domain + data).hexdigest()


def stable(trial, name):
    return str(uuid.uuid5(uuid.UUID(trial), name))


def binding_spec(identity, bridge):
    require(set(identity) == {'app_id', 'client_id', 'installation_id'} and
            all(type(identity[k]) is int and identity[k] > 0 for k in ('app_id', 'installation_id')) and
            re.fullmatch(r'[A-Za-z0-9_.]{1,128}', identity['client_id']), 'invalid public App identity')
    return {'version': 1, 'app_id': identity['app_id'], 'client_id': identity['client_id'], 'bridge': bridge,
            'upstream': {'owner_id': OWNER_ID, 'repository_id': REPOSITORY_ID, 'owner': OWNER, 'name': NAME,
                         'installation_id': identity['installation_id']}}


@contextmanager
def role(s, name, kind, permissions, *, existing=False):
    path, token = s.credential(name, kind, permissions, ttl=TTL, existing=existing)
    try:
        yield path
    finally:
        s.admin('token-revoke', *s.scope, '--token-id', token)
        path.unlink()


def github(s, actor, action, **fields):
    return s.github(actor, {'action': action, 'epoch': 1, **fields})


def change(s, agent, data, label):
    trial = data['trial']
    ident = stable(trial, label + '-run')
    filename = f'treeharbor-recovery-{trial}-{label}.txt'
    contents = f'{label} change in TreeHarbor recovery trial {trial}\n'.encode()
    s.client(agent, 'api-run-create', '--key', uid(), *FENCE, '--workspace', uid(), '--run', ident,
             '--agent', 'recovery-fixture', '--task', label, '--base', data['base'], '--profile-digest', data['profile'])
    upload, changeset = uid(), stable(trial, label + '-change')
    s.client(agent, 'change-begin', '--key', uid(), *FENCE, '--upload', upload, '--run', ident, '--generation', '1')
    file = s.root / filename
    file.write_bytes(contents)
    obj = s.client(agent, 'change-put', '--upload', upload, '--file', file)['result']['object']
    ops = s.root / uid()
    write(ops, [{'path_hex': filename.encode().hex(), 'expected': None, 'replacement': {'mode': 33188, 'object': obj}}])
    saved = s.client(agent, 'change-submit', '--key', uid(), *FENCE, '--upload', upload, '--changeset', changeset,
                     '--operations', ops)['result']
    closed = s.client(agent, 'api-run-close', '--key', uid(), *FENCE, '--run', ident, '--generation', '1')['result']
    require(saved['run_origin'] == 'external_api' and closed['state'] == 'deleted', 'immutable agent submission failed')
    return {'change': changeset, 'snapshot': saved['result_snapshot'], 'file': filename,
            'file_sha256': hashlib.sha256(contents).hexdigest()}


def project(s, owner, bridge, data, binding, proposal, label):
    projection = stable(data['trial'], label + '-projection')
    title = 'Add ' + proposal['file']
    github(s, owner, 'projection_request', key='request-' + projection, binding=binding, projection=projection,
           specification={'changeset': proposal['change'], 'version': 1, 'title': title, 'ttl_seconds': 600})
    ready = s.projection_command(owner, 'prepare', projection, '--key', 'prepare-' + projection)['result']
    require(ready['snapshot'] == proposal['snapshot'] and ready['changeset'] == proposal['change'], 'changed projection')
    pack = s.root / uid()
    s.projection_command(bridge, 'export', projection, '--output', pack)
    graph = s.git_graph(pack, proposal['file'])
    require(graph['file_sha256'] == proposal['file_sha256'] and graph['parent'] == data['git_base'], 'wrong exported change')
    return projection, graph


def request_branch(s, owner, data, projection, label):
    publication = stable(data['trial'], label + '-publication')
    receipt = github(s, owner, 'publication_request', key='request-' + publication, publication=publication,
                     specification={'projection': projection, 'expected_head': None, 'ttl_seconds': 600})
    require(receipt['publication'] == publication and receipt['projection'] == projection and
            receipt['branch'] == 'refs/heads/treeharbor/' + uuid.UUID(receipt['branch_id']).hex, 'unexpected publication target')
    return publication, receipt['branch'].removeprefix('refs/heads/')


def donor(s, args):
    inventory = load(args.public_inventory)
    require(inventory['scope'] == 'repository' and inventory['repository_id'] == REPOSITORY_ID, 'wrong public source')
    spec = binding_spec(load(args.binding), 'original-bridge')
    data = {'trial': args.trial, 'repository': s.repository, 'binding': stable(args.trial, 'original-binding'),
            'binding_spec': spec, 'git_base': inventory['branches']['main'], 'public_inventory': inventory,
            'source_boot': Path('/proc/sys/kernel/random/boot_id').read_text().strip(), 'source_arch': platform.machine()}
    s.value('init', '--directory', s.root / 'state', '--database-url-file', args.database_url_file, '--backend', 'recovery-ci')
    s.admin('migrate')
    s.admin('repository-create', *s.scope, '--authority', 'connected')
    with ExitStack() as stack:
        owner = stack.enter_context(role(s, 'donor-owner', 'human', ['read', 'repository.write', 'workspace.write']))
        bridge = stack.enter_context(role(s, 'original-bridge', 'bridge', ['host.read', 'host.publish']))
        agent = stack.enter_context(role(s, 'donor-agent', 'agent', ['read', 'workspace.write', 'change.write']))
        stack.enter_context(s.serving(owner))
        sources = import_public_sources(s, owner, args.public_bundle, inventory)
        data['sources'] = {head: source['revision'] for head, source in sources.items()}
        data['base'] = data['sources'][data['git_base']]
        data['profile'] = s.client(owner, 'profile-put', '--key', 'full', *FENCE, '--full')['result']['profile_digest']
        github(s, owner, 'bind', binding=data['binding'], key='original-bind', specification=spec)
        data['retained'] = change(s, agent, data, 'before')
        projection, data['original_graph'] = project(s, owner, bridge, data, data['binding'], data['retained'], 'original')
        data['unsent'], data['old_branch'] = request_branch(s, owner, data, projection, 'original')
        require(data['old_branch'] not in inventory['branches'], 'previously used trial branch')
    # The donor has no external route or App key. All donor access is revoked before pg_dump.
    journal = s.root / 'journal'
    journal.mkdir()
    write(journal / 'trial.json', data)
    backup = args.transfer / 'backup'
    verified = s.value('backup', 'create', '--config', s.config, '--output', backup, '--pg-dump', args.pg_tool,
                       '--state', journal, '--writers-stopped')
    require(s.value('backup', 'verify', '--backup', backup, '--manifest-sha256', verified['manifest_sha256']) == verified,
            'donor manifest mismatch')
    write(args.transfer / 'expected.json', {'repository': s.repository, 'manifest': verified['manifest_sha256'],
                                           'trial': data['trial'], 'old_branch': data['old_branch']})
    print('Backed up an accepted change and its undispatched branch intent. All donor credentials were revoked.')


def recover(s, args):
    expected = load(args.transfer / 'expected.json')
    manifest, stage = expected['manifest'], s.root / 'stage'
    backup = args.transfer / 'backup'
    s.value('backup', 'verify', '--backup', backup, '--manifest-sha256', manifest)
    s.value('backup', 'restore-stage', '--backup', backup, '--manifest-sha256', manifest, '--directory', stage,
            '--database-url-file', args.database_url_file, '--pg-restore', args.pg_tool, '--isolated-target')
    s.value('backup', 'restore-quarantine', '--stage', stage, '--manifest-sha256', manifest, '--writers-stopped')
    state = s.value('backup', 'restore-configure', '--stage', stage, '--manifest-sha256', manifest,
                    '--writers-stopped', '--old-infrastructure-fenced')
    require(not any(state[k] for k in ('credentials_issued', 'service_started', 'github_reconciled')), 'unexpected writer')
    s.config = Path(state['config'])
    data = load(stage / 'backup/private-state/00/trial.json')
    require(data['repository'] == s.repository and data['trial'] == expected['trial'] and data['old_branch'] == expected['old_branch']
            and data['source_arch'] != platform.machine() and data['source_boot'] != Path('/proc/sys/kernel/random/boot_id').read_text().strip(),
            'backup identity or host mismatch')
    data['manifest'] = manifest
    return data


def source_subjects(inv):
    subjects = {}
    for name, head in sorted(inv['branches'].items()):
        subjects.setdefault(head, {'kind': 'external_branch', 'name': name})
    for number, pull in sorted(inv['pulls'].items(), key=lambda p: int(p[0])):
        subject = {'kind': 'external_pull', 'number': int(number), 'node': pull['node_id']}
        for head in (pull['head'], pull['base'], pull['merge']):
            if head is not None:
                subjects.setdefault(head, subject)
    return subjects


def preserve(s, owner, data, context, evidence, inv):
    ctx = digest(context, b'treeharbor-restore-assessment\0v1\0')
    common = {'version': 2, 'binding': data['binding'], 'manifest_sha256': data['manifest'],
              'context_sha256': ctx, 'evidence_sha256': evidence}
    predecessors = {}
    mappings = {}
    for head, subject in sorted(source_subjects(inv).items()):
        revision = data['sources'][head]
        key = 'preserve-' + head
        chain = digest(subject)
        disposition = {'action': 'preserve_source', 'native_revision': revision,
                       'source_holder': 'base:' + revision.removeprefix('native:sha256:')}
        github(s, owner, 'restore_decision_record', key=key, specification={**common, 'subject': subject,
               'disposition': disposition, 'previous_key': predecessors.get(chain), 'note': 'Preserve the exact source observed for this trial.'})
        proof = s.client(owner, 'restore-verify-source', '--key', 'map-' + head, '--epoch', '1',
                         '--decision-key', key, '--git-revision', 'git:sha1:' + head)['result']
        require(proof['git_mapping_verified'] is True and proof['native_revision'] == revision and
                proof['git_revision'] == 'git:sha1:' + head and proof['publication_authorized'] is False, 'unverified source mapping')
        predecessors[chain] = key
        mappings[head] = proof['native_revision']
    subject = {'kind': 'retained', 'effect_kind': 'branch', 'operation': data['unsent']}
    native = 'native:sha256:' + context['effects'][0]['native_object_hex']
    github(s, owner, 'restore_decision_record', key='preserve-unsent', specification={**common,
           'subject': subject, 'previous_key': None, 'note': 'Retain the original undispatched change.',
           'disposition': {'action': 'preserve_source', 'source_holder': 'github-publication:' + data['unsent'],
                           'native_revision': native}})
    retained = s.client(owner, 'restore-verify-source', '--key', 'verify-unsent', '--epoch', '1',
                        '--decision-key', 'preserve-unsent', '--git-revision', 'git:sha1:' + data['original_graph']['head'])['result']
    require(retained['git_mapping_verified'] and retained['native_revision'] == native, 'original publication source differs')
    github(s, owner, 'restore_decision_record', key='retire-unsent', specification={**common,
           'subject': subject, 'disposition': {'action': 'do_not_replay'}, 'previous_key': 'preserve-unsent',
           'note': 'The isolated donor never possessed an App key or sent this branch.'})
    return mappings


def host_refs(observed):
    require(observed['token_revoked'] and observed['binding']['repository_id'] == REPOSITORY_ID, 'unverified host inventory')
    branches = {h['name']: h['target']['oid'] for h in observed['heads']}
    pulls = {str(p['number']): {'node_id': p['id'], 'base': p['baseRefOid'], 'head': p['headRefOid'],
             'head_repository': (p.get('headRepository') or {}).get('databaseId'), 'merge': (p.get('mergeCommit') or {}).get('oid')}
             for p in observed['pulls']}
    require(len(branches) == len(observed['heads']) and len(pulls) == len(observed['pulls']), 'duplicate host identity')
    return {'branches': branches, 'pulls': pulls}


def compare_refs(left, right):
    require(all(left[k] == right[k] for k in ('branches', 'pulls')), 'upstream source changed; review it before publishing')


def reconnect(s, owner, reader, bridge, data, app, policy, evidence):
    new = stable(data['trial'], 'replacement-binding')
    spec = {**data['binding_spec'], 'bridge': 'replacement-bridge'}
    plan = {'version': 1, 'manifest_sha256': data['manifest'], 'source_binding': data['binding'], 'new_binding': new,
            'binding': spec, 'ttl_seconds': TTL, 'evidence_sha256': digest({'assessment': evidence, 'policy': policy,
            'trial': data['trial'], 'controlled_host_window': True, 'old_branch': data['old_branch']}),
            'old_writers_and_runtimes_fenced': True, 'old_credentials_cannot_mint': True, 'old_tokens_revoked_or_expired': True,
            'prior_host_mutations_settled': True, 'host_writes_controlled': True, 'host_policy_reviewed': True}
    saved = github(s, owner, 'restore_reconnect_plan', key='reconnect-plan', specification=plan)
    delay = max(0, saved['observe_after_unix'] - time.time())
    require(delay <= 5, 'unexpected plan clock')
    time.sleep(delay)
    probe_dir, inventory_dir = s.root / 'probe', s.root / 'sealed-inventory'
    for path in (probe_dir, inventory_dir):
        path.mkdir(mode=0o700)
    probe = s.value('github', 'restore-reconnect', 'probe', '--socket', s.socket, '--credential-file', bridge,
                    '--epoch', '1', '--plan-key', 'reconnect-plan', '--config', app, '--state', probe_dir)
    captured = s.value('github', 'restore-capture-inventory', '--socket', s.socket, '--credential-file', reader,
                       '--epoch', '1', '--binding', data['binding'], '--manifest-sha256', data['manifest'],
                       '--config', app, '--state', inventory_dir, timeout=130)
    review = {'version': 1, 'manifest_sha256': data['manifest'], 'inventory_keys': [captured['inventory_key']]}
    checked = github(s, owner, 'restore_review', specification=review)
    require(checked['assessment']['local_review_complete'] is True, 'restored source or retained operations still need review')
    activate = {'version': 1, 'plan_key': 'reconnect-plan', 'probe_key': probe['key'], 'review': review,
                'assessment_sha256': checked['assessment_sha256'], 'external_assertions_still_valid': True}
    admitted = github(s, owner, 'restore_reconnect_activate', key='activate-once', specification=activate)
    require(admitted['outcome'] == 'configured_after_operator_assisted_restore' and admitted['old_operations_replayed'] is False,
            'the fresh publisher was not admitted')
    return new, activate, admitted


def publish(s, owner, bridge, agent, data, binding, app, args, deadline):
    _, kept = project(s, owner, bridge, data, binding, data['retained'], 'recovered')
    require(kept == data['original_graph'], 'restored change differs from the original projection')
    proposal = change(s, agent, data, 'after')
    projection, graph = project(s, owner, bridge, data, binding, proposal, 'new')
    publication, branch = request_branch(s, owner, data, projection, 'new')
    pull = stable(data['trial'], 'new-pull')
    require(branch not in data['public_inventory']['branches'] and branch != data['old_branch'], 'trial branch already exists')
    intent = {'trial': data['trial'], 'repository': REPOSITORY, 'binding': binding, 'projection': projection,
              'publication': publication, 'pull': pull, 'branch': branch, 'head': graph['head'], 'base': data['git_base']}
    write(args.receipt.with_name('publisher-intent.json'), intent)
    state = {}
    for action in ('publish', 'pull'):
        state[action] = s.root / action
        state[action].mkdir(mode=0o700)
    endpoint = ['--socket', s.socket, '--credential-file', bridge, '--epoch', '1']
    def remaining():
        seconds = int(deadline - time.monotonic())
        require(seconds >= 15, 'publisher window expired; inspect the saved intent before starting more work')
        return seconds
    published = s.value('github', 'publish', *endpoint, '--config', app, '--publication', publication,
                        '--state', state['publish'], '--git', '/usr/bin/git', timeout=remaining())
    require(published['state'] == 'observed' and published['observation']['token_revoked'] is True and
            published['observation']['remote_revision'] == 'git:sha1:' + graph['head'], 'branch observation incomplete')
    specification = {'publication': publication, 'base': 'main', 'title': 'TreeHarbor recovery trial ' + data['trial'],
                     'body': 'A test of draft PR publication after restoring the Connected service.',
                     'draft': True, 'previous': None, 'ttl_seconds': 600}
    github(s, owner, 'pull_request', key='request-' + pull, pull=pull, specification=specification)
    args_pull = ['github', 'pull', *endpoint, '--pull', pull, '--state', state['pull']]
    # The caller discards the first delivery response. After a process restart
    # the exact same operation must be recoverable without access to the App key.
    run(s.binary, *args_pull, '--config', app, env=s.env, timeout=remaining())
    first = github(s, owner, 'pull_status', pull=pull)
    require(first['state'] == 'observed' and first['observation']['token_revoked'] is True, 'draft delivery uncertain')
    return intent, first, args_pull, specification


def receiver(s, args):
    data = recover(s, args)
    inv = data['public_inventory']
    began = time.monotonic()
    result = {'mode': args.phase, 'trial': data['trial'], 'repository': REPOSITORY, 'manifest': data['manifest'],
              'old_branch': data['old_branch'], 'before': {k: inv[k] for k in ('branches', 'pulls')}, 'requested_drafts': 0}
    with ExitStack() as roles:
        owner = roles.enter_context(role(s, 'recovery-owner', 'human', ['read', 'repository.write', 'workspace.write']))
        reader = roles.enter_context(role(s, 'original-bridge', 'bridge', ['host.read'], existing=True))
        with s.serving(owner):
            require(s.client(owner, 'repository-info')['result']['github_reconciliation_required'], 'old writer not fenced')
            ctx = github(s, reader, 'restore_context', binding=data['binding'], manifest_sha256=data['manifest'])
            require(ctx['specification'] == data['binding_spec'] and [e['id'] for e in ctx['effects']] == [data['unsent']]
                    and ctx['effects'][0]['kind'] == 'branch' and ctx['effects'][0]['attempt'] is None
                    and not any(ctx[k] for k in ('dequeues', 'recoveries', 'redeliveries')), 'unexpected pre-crash host effects')
            evidence = digest(inv)
            if args.phase != 'rehearse':
                app = s.root / 'app.json'
                spec = data['binding_spec']
                write(app, {'version': 1, 'app_id': spec['app_id'], 'client_id': spec['client_id'],
                            'repository': spec['upstream'], 'private_key_file': str(args.key_file.resolve(strict=True))})
                observed = s.value('github', 'restore-assess', '--socket', s.socket, '--credential-file', reader,
                                   '--epoch', '1', '--binding', data['binding'], '--manifest-sha256', data['manifest'],
                                   '--config', app, timeout=130)
                compare_refs(inv, host_refs(observed['inventory']))
                found = observed['findings']
                require(observed['context'] == ctx and len(found) == 1 and found[0]['operation'] == data['unsent'] and
                        found[0]['branch'] == data['old_branch'] and found[0]['classification'] == 'branch_absent', 'unsettled donor branch')
                evidence = digest(observed)
                policy = s.value('github', 'policy-inspect', '--config', app, '--base', 'main')
                require(policy['inspection']['token_revoked'] and policy['before_digest'] == policy['after_digest'], 'unstable policy')
                result['policy_digest'] = policy['after_digest']
                result['policy_limitations'] = policy['reasons']
            result['verified_source_roots'] = len(preserve(s, owner, data, ctx, evidence, inv))
            pending = github(s, owner, 'restore_review', specification={'version': 1, 'manifest_sha256': data['manifest'], 'inventory_keys': []})
            require(pending['assessment']['local_review_complete'] is False, 'writer could pass without an authenticated final capture')
            if args.phase == 'publish':
                require(result['policy_digest'] == args.policy_digest and data['git_base'] == args.expected_base,
                        'current policy or base differs from operator approval; no host writes attempted')
                bridge = roles.enter_context(role(s, 'replacement-bridge', 'bridge', ['host.read', 'host.publish']))
                agent = roles.enter_context(role(s, 'recovery-agent', 'agent', ['read', 'workspace.write', 'change.write']))
                fresh, activation, admitted = reconnect(s, owner, reader, bridge, data, app, result['policy_digest'], evidence)
                intent, first, delivery, spec = publish(s, owner, bridge, agent, data, fresh, app, args, began + TTL)
        if args.phase == 'publish':
            # Starting with the same database but no accessible App key proves a
            # completed delivery is recovered from the durable operation identity.
            args.key_file.unlink()
            with s.serving(owner):
                require(github(s, owner, 'restore_reconnect_activate', key='activate-once', specification=activation) == admitted,
                        'restart changed activation receipt')
                require(not s.client(owner, 'repository-info')['result']['github_reconciliation_required'], 'fresh writer unavailable')
                github(s, owner, 'pull_request', key='request-' + intent['pull'], pull=intent['pull'], specification=spec)
                replay = s.value(*delivery, '--config', app)
                observed = replay['observation']['pull']
                require(replay['state'] == 'observed' and replay['attempt'] == first['attempt'] and
                        replay['observation'] == first['observation'] and observed['draft'] and
                        observed['head_revision'] == 'git:sha1:' + intent['head'], 'restart changed draft PR identity')
                result.update(requested_drafts=1, intent=intent, number=observed['identity']['number'], node=observed['identity']['node_id'],
                              replayed_after_restart=True)
    result['local_credentials_revoked'] = True
    result['credential_seconds'] = round(time.monotonic() - began, 3)
    require(result['credential_seconds'] < TTL, 'credential window exceeded')
    write(args.receipt, result)
    print(f"{args.phase}: verified {result['verified_source_roots']} source mappings and the undispatched original change.")


def readback(path):
    result = load(path)
    intent, number = result['intent'], str(result['number'])
    current = public_inventory()
    before = result['before']
    require(current['branches'] == {**before['branches'], intent['branch']: intent['head']} and
            result['old_branch'] not in current['branches'], 'unexpected public branch changes')
    pulls = {str(k): v for k, v in current['pulls'].items()}
    require(number not in before['pulls'] and pulls.pop(number)['node_id'] == result['node'] and pulls == before['pulls'],
            'unexpected public pull request changes')
    pull = api('/pulls/' + number)
    require(pull['node_id'] == result['node'] and pull['draft'] is True and pull['state'] == 'open' and
            pull['head']['repo']['id'] == pull['base']['repo']['id'] == REPOSITORY_ID and
            (pull['head']['ref'], pull['head']['sha'], pull['base']['ref'], pull['base']['sha']) ==
            (intent['branch'], intent['head'], 'main', intent['base']), 'public draft differs from the recovered proposal')
    write(path.with_name('publisher-public.json'), {'repository': REPOSITORY, 'number': int(number), 'node': result['node'],
          'branch': intent['branch'], 'head': intent['head'], 'base': intent['base'], 'branches_before': len(before['branches']),
          'branches_after': len(current['branches']), 'pulls_before': len(before['pulls']), 'pulls_after': len(current['pulls'])})
    print(f"Verified exactly one new branch and draft PR https://github.com/{REPOSITORY}/pull/{number} after retry.")


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('phase', choices=('donor', 'rehearse', 'inspect', 'publish', 'readback'))
    p.add_argument('transfer', nargs='?', type=Path)
    for field in ('binary', 'public-bundle', 'public-inventory', 'binding', 'database-url-file', 'pg-tool', 'key-file', 'receipt'):
        p.add_argument('--' + field, type=Path)
    p.add_argument('--trial', type=str)
    p.add_argument('--policy-digest')
    p.add_argument('--expected-base')
    args = p.parse_args()
    os.umask(0o077)
    if args.phase == 'readback':
        readback(args.receipt)
        return
    if args.phase == 'publish':
        require(re.fullmatch(r'sha256:[a-f0-9]{64}', args.policy_digest or '') and re.fullmatch(r'[a-f0-9]{40}', args.expected_base or ''),
                'supply the reviewed policy digest and base commit')
    with tempfile.TemporaryDirectory(prefix='thpr-', dir='/tmp') as tmp:
        repo = stable(args.trial, 'repository') if args.phase == 'donor' else load(args.transfer / 'expected.json')['repository']
        s = Service(args.binary.resolve(strict=True), Path(tmp), repo)
        if args.phase == 'donor':
            donor(s, args)
        else:
            receiver(s, args)


if __name__ == '__main__':
    main()
