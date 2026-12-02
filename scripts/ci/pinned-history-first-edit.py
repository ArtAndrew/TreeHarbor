#!/usr/bin/env python3
"""Public Linux benchmark on one immutable TreeHarbor revision; run only on a disposable runner."""
import concurrent.futures
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import subprocess
import sys
import tempfile
import threading
import time


REVISION = 'd170e13a3236e025dbddb0c6deed8d708a02e0e1'
EDIT_PATH = 'crates/service/src/main.rs'
EDIT_BLOB = b'453ef8b138e36b9f821b7d6aa66d6454f4b06d3b'
ROOT_ATTRIBUTES = b'06c334a504cbac116b827919e81f8ac1114908fe'
CLOCK = time.monotonic


def run(*args, env=None):
    proc = subprocess.run(args, check=True, stdout=subprocess.PIPE, env=env,
                          stdin=subprocess.DEVNULL, timeout=180)
    return proc.stdout


def git(repository, *args, **values):
    return run('git', '-c', 'core.hooksPath=/dev/null', '-c', 'checkout.workers=2',
               '-c', 'core.autocrlf=false', '-c', 'core.attributesFile=/dev/null',
               '--literal-pathspecs', '-C', repository, *args, env=dict(GIT_ENV, **values))


def manifest_for(mirror):
    local_keys = set(git(mirror, 'config', '--local', '--no-includes', '--name-only', '--list').splitlines())
    assert local_keys <= {b'core.repositoryformatversion', b'core.filemode', b'core.bare', b'core.logallrefupdates'}
    assert not (mirror/'info/attributes').exists() and not (mirror/'info/grafts').exists()
    entries = {}
    for record in git(mirror, 'ls-tree', '-r', '-z', '-l', REVISION).split(b'\0')[:-1]:
        header, raw_path = record.split(b'\t', 1)
        mode, kind, oid, size = header.split()
        path = raw_path.decode('ascii')
        assert all(re.fullmatch(r'[+A-Za-z0-9._-]{1,255}', part) and part.lower() not in ('.git','.','..') for part in path.split('/'))
        if any(p.lower() == '.gitattributes' for p in path.split('/')):
            assert path == '.gitattributes' and oid == ROOT_ATTRIBUTES  # only linguist-vendored
        assert kind == b'blob' and mode in {b'100644', b'100755'} and int(size) <= 2*1024*1024
        entries[path] = (mode, oid, int(size))
    assert len(entries) == 1414 and entries[EDIT_PATH][1] == EDIT_BLOB
    return entries


def verify_lower(tree, manifest):
    seen = set()
    for parent, directories, files in os.walk(tree, followlinks=False):
        for directory in directories:
            assert not (Path(parent)/directory).is_symlink()
        for name in files:
            p = Path(parent)/name
            key = p.relative_to(tree).as_posix()
            mode, oid, size = manifest[key]
            assert not p.is_symlink() and p.is_file() and bool(p.stat().st_mode & 0o111) == (mode == b'100755')
            content = p.read_bytes()
            assert len(content) == size and hashlib.sha1(b'blob '+str(size).encode()+b'\0'+content).hexdigest().encode() == oid
            seen.add(key)
    assert seen == manifest.keys()


def capture(binary, folder, mirror, tree):
    bundle, pack, export, repo = [folder/name for name in ['input.bundle','native-pack','export','restored']]
    git(mirror, 'bundle', 'create', bundle, 'refs/heads/main')
    run(binary, 'git-import', '--packed', '--bundle', bundle, '--commit', 'git:sha1:'+REVISION, '--output', pack, env=GIT_ENV)
    captured = CLOCK()
    run(binary, 'git-export', '--pack', pack, '--output', export, env=GIT_ENV)
    git(mirror, 'clone', '--bare', '--quiet', export/'history.bundle', repo)
    assert git(repo, 'rev-parse', 'refs/heads/main^{commit}').strip().decode() == REVISION
    assert git(repo, 'rev-parse', 'refs/heads/main^{tree}').strip() == tree
    return captured, CLOCK()


def trial(root, mirror, target_bytes, tree, lanes, system, binary):
    results = {}
    cleanup = None
    with tempfile.TemporaryDirectory(dir=root, prefix='views-') as folder_name:
        folder = Path(folder_name)
        lower = folder/'source'
        views = [folder/f'view-{i}' for i in range(lanes)]
        mounted = []
        lock = threading.Lock()
        with concurrent.futures.ThreadPoolExecutor(max_workers=lanes+1) as pool:
            try:
                start = CLOCK()
                assert git(mirror, 'rev-parse', 'refs/heads/main^{commit}').strip().decode() == REVISION
                future = pool.submit(capture, binary, folder, mirror, tree) if system.endswith('plus-capture') else None
                candidate = system.startswith('prototype-')
                manifest = manifest_for(mirror) if candidate else None
                if system != 'git-worktree':
                    lower.mkdir()
                    git(mirror, '--work-tree='+str(lower), 'read-tree', '--reset', '-u', REVISION, GIT_INDEX_FILE=str(folder/'index'))
                    results['lower_ready'] = CLOCK() - start
                def edit(i):
                    view = views[i]
                    if system == 'git-worktree':
                        git(mirror, 'worktree', 'add', '--quiet', '--detach', view, REVISION)
                    else:
                        upper, work = folder/f'upper-{i}', folder/f'work-{i}'
                        for path in [view, upper, work]:
                            path.mkdir()
                        options = f'lowerdir={lower},upperdir={upper},workdir={work},nosuid,nodev,noexec'
                        run('sudo','-n','mount','-t','overlay','-o',options,'overlay',view)
                        with lock:
                            mounted.append((view, work))
                    target = view/EDIT_PATH
                    assert target.read_bytes() == target_bytes
                    with target.open('ab') as output:
                        output.write(f'\n// lane {i}\n'.encode())
                    return CLOCK() - start
                times = list(pool.map(edit, range(lanes)))
                results.update(first_edit=min(times), all_edited=max(times), per_lane=times)
                for i, view in enumerate(views):
                    assert (view/EDIT_PATH).read_bytes() == target_bytes+f'\n// lane {i}\n'.encode()
                if system != 'git-worktree':
                    assert (lower/EDIT_PATH).read_bytes() == target_bytes
                if candidate:
                    verify_lower(lower, manifest)
                    results['lower_verified'] = CLOCK() - start
                if future is not None:
                    captured, restored = future.result()
                    results.update(base_pack_converted=captured-start, base_git_identity_roundtrip=restored-start)
                cleanup = CLOCK()
            finally:
                for view, work in mounted:
                    run('sudo', '-n', 'umount', view)
                    if (work/'work').exists():
                        run('sudo', '-n', 'rmdir', work/'work')
                if system == 'git-worktree':
                    for view in views:
                        if view.exists():
                            git(mirror, 'worktree', 'remove', '--force', view)
    results['cleanup'] = CLOCK() - cleanup
    return results


if __name__ == '__main__':
    source_checkout, binary, output_path = [Path(p).resolve() for p in sys.argv[1:]]
    assert platform.system() == 'Linux' and os.getuid() != 0 and os.environ.get('GITHUB_ACTIONS') == 'true'
    os.umask(0o077)
    with tempfile.TemporaryDirectory(prefix='th-history-edit-') as root_name:
        root = Path(root_name)
        GIT_ENV = dict(PATH=os.environ['PATH'], HOME=str(root), LC_ALL='C', GIT_CONFIG_NOSYSTEM='1',
                       GIT_CONFIG_GLOBAL='/dev/null', GIT_ATTR_NOSYSTEM='1', GIT_NO_REPLACE_OBJECTS='1')
        mirror = root/'mirror'
        git(root, 'init', '--bare', '--quiet', '--initial-branch=main', '--template=', mirror)
        git(mirror, 'fetch', '--quiet', '--no-tags', '--no-write-fetch-head', str(source_checkout), REVISION+':refs/heads/main')
        assert int(git(mirror, 'rev-list','--count',REVISION)) == 311
        tree = git(mirror, 'rev-parse', REVISION+'^{tree}').strip()
        target = git(mirror, 'cat-file', 'blob', EDIT_BLOB.decode())
        result = dict(commit=REVISION, tree=tree.decode(), tracked_files=1414, kernel=platform.release(),
                      filesystem=run('stat','-f','-c','%T',root).decode().strip(), machine=platform.machine(),
                      cpus=len(os.sched_getaffinity(0)), git=run('git','--version').decode().strip(),
                      treeharbor=run(binary,'--version').decode().strip(), checkout_workers=2,
                      binary_sha256=hashlib.sha256(binary.read_bytes()).hexdigest(), trials=[])
        for lanes in (4,16):
            systems=['git-worktree','git-overlay','prototype-overlay','prototype-overlay-plus-capture']
            for repeat in range(4):
                ordered = systems[repeat:]+systems[:repeat]
                for system in ordered:
                    row=trial(root, mirror, target, tree, lanes, system, binary)
                    result['trials'].append(dict(lanes=lanes, system=system, repeat=repeat+1, **row))
                    output_path.write_text(json.dumps(result, indent=2)+'\n')
                    print(lanes, repeat+1, system, 'all edits', round(row['all_edited'],3), flush=True)
