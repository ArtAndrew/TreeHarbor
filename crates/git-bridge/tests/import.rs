#![cfg(unix)]
use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    os::unix::fs::{DirBuilderExt, PermissionsExt, symlink},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use treeharbor_core::*;
use treeharbor_git_bridge::{
    BundleInput, Export, HashAlgorithm, Import, Limits, WorkspacePack, WorkspacePackIdentity,
    WorkspacePackScope, WorkspaceSeed, export, import, import_branches, import_with_workspace_pack,
    seed_workspace_from_pack,
};
use treeharbor_storage::{LocalStore, TenantId};
fn git(repo: &Path, args: &[&str], input: &[u8]) -> Vec<u8> {
    let mut p = Command::new("/usr/bin/git")
        .current_dir(repo)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    p.stdin.take().unwrap().write_all(input).unwrap();
    let r = p.wait_with_output().unwrap();
    assert!(
        r.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&r.stderr)
    );
    r.stdout
}
fn text(v: Vec<u8>) -> String {
    String::from_utf8(v).unwrap().trim().into()
}
fn oid(s: &str, algorithm: HashAlgorithm) -> GitOid {
    let RevisionRef::Git(oid) = format!("git:{}:{s}", algorithm.name()).parse().unwrap() else {
        panic!()
    };
    oid
}
struct Fixture {
    dir: tempfile::TempDir,
    repo: PathBuf,
    algorithm: HashAlgorithm,
}
impl Fixture {
    fn new(algorithm: HashAlgorithm) -> Self {
        let dir = tempfile::tempdir().unwrap();
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
        let repo = dir.path().join("source.git");
        git(
            dir.path(),
            &[
                "init",
                "--bare",
                &format!("--object-format={}", algorithm.name()),
                repo.to_str().unwrap(),
            ],
            b"",
        );
        Self {
            dir,
            repo,
            algorithm,
        }
    }
    fn tree(&self, entries: &[(u32, &str, &[u8])]) -> String {
        let mut raw = Vec::new();
        for (mode, oid, name) in entries {
            raw.extend_from_slice(
                format!(
                    "{mode:o} {} {oid}\t",
                    if *mode == 0o40000 {
                        "tree"
                    } else if *mode == 0o160000 {
                        "commit"
                    } else {
                        "blob"
                    }
                )
                .as_bytes(),
            );
            raw.extend_from_slice(name);
            raw.push(0);
        }
        text(git(&self.repo, &["mktree", "-z"], &raw))
    }
    fn blob(&self, body: &[u8]) -> String {
        text(git(&self.repo, &["hash-object", "-w", "--stdin"], body))
    }
    fn commit(&self, tree: &str, parents: &[&str], message: &str) -> String {
        let mut raw = format!("tree {tree}\n");
        for parent in parents {
            raw.push_str(&format!("parent {parent}\n"));
        }
        raw.push_str(&format!("author Author <author@example.invalid> 1234567890 -0530\ncommitter Different <committer@example.invalid> 1234567999 +0230\nencoding UTF-8\nx-preserve exact\n multiline\ngpgsig fixture-not-a-signature\n\n{message}"));
        text(git(
            &self.repo,
            &["hash-object", "-w", "-t", "commit", "--stdin"],
            raw.as_bytes(),
        ))
    }
    fn bundle(&self, head: &str, name: &str) -> PathBuf {
        git(&self.repo, &["update-ref", "refs/heads/main", head], b"");
        let path = self.dir.path().join(name);
        git(
            &self.repo,
            &[
                "bundle",
                "create",
                path.to_str().unwrap(),
                "refs/heads/main",
            ],
            b"",
        );
        path
    }
    fn store(&self, name: &str) -> LocalStore {
        LocalStore::open(
            self.dir.path().join(name),
            &TenantId::new("import-test").unwrap(),
        )
        .unwrap()
    }
    fn request<'a>(&'a self, bundle: &'a Path, head: &str) -> Import<'a> {
        Import {
            git: Path::new("/usr/bin/git"),
            bundle,
            scratch: self.dir.path(),
            commit: oid(head, self.algorithm),
            limits: Limits::default(),
        }
    }
}
#[test]
fn complete_branch_import_round_trips_shared_and_independent_history() {
    for algorithm in [HashAlgorithm::Sha1, HashAlgorithm::Sha256] {
        let f = Fixture::new(algorithm);
        let empty = f.tree(&[]);
        let file = f.blob(b"shared bytes\0\xff\n");
        let files = f.tree(&[(0o100644, &file, b"source")]);
        let root = f.commit(&empty, &[], "root");
        let left = f.commit(&files, &[&root], "left");
        let right = f.commit(&empty, &[&root], "right");
        let merge = f.commit(&files, &[&left, &right], "merge");
        let independent = f.commit(&empty, &[], "independent");
        let heads = BTreeMap::from([
            ("refs/heads/main", merge.as_str()),
            ("refs/heads/shared/right", right.as_str()),
            ("refs/heads/independent", independent.as_str()),
            ("refs/heads/independent-copy", independent.as_str()),
        ]);
        for (name, commit) in &heads {
            git(&f.repo, &["update-ref", name, commit], b"");
        }
        git(&f.repo, &["symbolic-ref", "HEAD", "refs/heads/main"], b"");
        let bundle = f.dir.path().join("branches.bundle");
        git(
            &f.repo,
            &["bundle", "create", bundle.to_str().unwrap(), "--all"],
            b"",
        );
        let expected: BTreeMap<_, _> = heads
            .iter()
            .map(|(name, commit)| (name.to_string(), oid(commit, algorithm)))
            .collect();
        let graph: BTreeSet<_> = text(git(&f.repo, &["rev-list", "--all", "--parents"], b""))
            .lines()
            .map(str::to_owned)
            .collect();
        let store = f.store("native");
        let imported = import_branches(
            &store,
            BundleInput {
                git: Path::new("/usr/bin/git"),
                bundle: &bundle,
                scratch: f.dir.path(),
                limits: Limits::default(),
            },
            &expected,
        )
        .unwrap();
        assert_eq!(imported.refs.len(), expected.len());
        assert_eq!(imported.refs["refs/heads/main"].filesystem_entries, 1);
        assert_eq!(
            imported.refs["refs/heads/shared/right"].filesystem_entries,
            0
        );
        assert_eq!(
            imported.refs["refs/heads/independent"],
            imported.refs["refs/heads/independent-copy"]
        );
        for (name, origin) in &expected {
            assert_eq!(imported.refs[name].origin, *origin);
        }
        let mut seen = BTreeSet::new();
        let mut frames = 0;
        let mut commits = 0;
        for id in &imported.objects {
            let object = store.get(*id).unwrap();
            assert!(
                object
                    .references()
                    .iter()
                    .all(|(child, _)| seen.contains(child))
            );
            assert!(seen.insert(*id));
            frames += object.encode().unwrap().len() as u64;
            commits += usize::from(matches!(object, Object::NativeCommit(_)));
        }
        assert_eq!(frames, imported.encoded_bytes);
        assert_eq!(commits, graph.len());
        fs::remove_dir_all(&f.repo).unwrap();
        fs::remove_file(&bundle).unwrap();
        let output = f.dir.path().join("export");
        let exported = export(
            &store,
            Export {
                git: Path::new("/usr/bin/git"),
                output: &output,
                refs: imported
                    .refs
                    .into_iter()
                    .map(|(name, tip)| (name, tip.commit))
                    .collect(),
                algorithm,
                limits: Limits::default(),
            },
        )
        .unwrap();
        assert_eq!(
            exported
                .refs
                .iter()
                .map(|(name, tip)| (name.as_str(), tip.git.as_str()))
                .collect::<BTreeMap<_, _>>(),
            heads
        );
        let restored = f.dir.path().join("restored.git");
        git(
            f.dir.path(),
            &[
                "clone",
                "--bare",
                output.join("history.bundle").to_str().unwrap(),
                restored.to_str().unwrap(),
            ],
            b"",
        );
        git(&restored, &["fsck", "--strict"], b"");
        let restored_graph = text(git(&restored, &["rev-list", "--all", "--parents"], b""));
        assert_eq!(
            restored_graph.lines().collect::<BTreeSet<_>>(),
            graph.iter().map(String::as_str).collect()
        );
    }
}

#[test]
fn complete_branch_import_refuses_partial_or_changed_inventory_before_native_writes() {
    use treeharbor_git_bridge::Error as ImportError;

    let f = Fixture::new(HashAlgorithm::Sha1);
    let empty = f.tree(&[]);
    let old = f.commit(&empty, &[], "previous main");
    let main = f.commit(&empty, &[&old], "current main");
    git(&f.repo, &["update-ref", "refs/heads/main", &main], b"");
    git(&f.repo, &["update-ref", "refs/heads/older", &old], b"");
    let bundle = f.dir.path().join("branches.bundle");
    git(
        &f.repo,
        &["bundle", "create", bundle.to_str().unwrap(), "--branches"],
        b"",
    );
    let old = oid(&old, f.algorithm);
    let main = oid(&main, f.algorithm);
    let expected = BTreeMap::from([
        ("refs/heads/main".into(), main),
        ("refs/heads/older".into(), old),
    ]);
    let store = f.store("unused");
    let request = |bundle| BundleInput {
        git: Path::new("/usr/bin/git"),
        bundle,
        scratch: f.dir.path(),
        limits: Limits::default(),
    };
    let mut moved = expected.clone();
    moved.insert("refs/heads/main".into(), old);
    let mut missing = expected.clone();
    missing.remove("refs/heads/older");
    let mut extra = expected.clone();
    extra.insert("refs/heads/absent".into(), old);
    for inventory in [moved, missing, extra] {
        assert!(matches!(
            import_branches(&store, request(&bundle), &inventory),
            Err(ImportError::RefInventoryMismatch)
        ));
    }
    let tagged = f.dir.path().join("tagged.bundle");
    git(
        &f.repo,
        &["update-ref", "refs/tags/kept-in-git", "refs/heads/main"],
        b"",
    );
    git(
        &f.repo,
        &["bundle", "create", tagged.to_str().unwrap(), "--all"],
        b"",
    );
    assert!(matches!(
        import_branches(&store, request(&tagged), &expected),
        Err(ImportError::Unsupported(_))
    ));
    let empty_native = Object::Directory(Directory::new(vec![]).unwrap())
        .id()
        .unwrap();
    assert!(store.get(empty_native).is_err());
}

#[test]
fn an_unrelated_bundled_branch_does_not_enter_the_selected_history() {
    let f = Fixture::new(HashAlgorithm::Sha1);
    let empty = f.tree(&[]);
    let selected = f.commit(&empty, &[], "selected\n");
    let secret = f.blob(b"other branch content");
    let other_tree = f.tree(&[(0o100644, &secret, b"unselected")]);
    let other = f.commit(&other_tree, &[], "other\n");
    git(&f.repo, &["update-ref", "refs/heads/main", &selected], b"");
    git(&f.repo, &["update-ref", "refs/heads/other", &other], b"");
    let bundle = f.dir.path().join("all.bundle");
    git(
        &f.repo,
        &["bundle", "create", bundle.to_str().unwrap(), "--all"],
        b"",
    );
    let store = f.store("native");
    let scope = WorkspacePackScope {
        tenant: "test".into(),
        repository: uuid::Uuid::from_u128(1),
        epoch: 1,
    };
    let imported =
        import_with_workspace_pack(&store, f.request(&bundle, &selected), &scope).unwrap();
    assert!(!f.dir.path().join("workspace-git-v1").exists());
    assert_eq!(imported.objects.len(), 5);
    assert_eq!(imported.filesystem_entries, 0);
    let Object::NativeCommit(c) = store.get(imported.commit).unwrap() else {
        panic!()
    };
    assert!(c.parents.is_empty());
    assert_eq!(
        c.git_origin.unwrap().oid,
        oid(&selected, HashAlgorithm::Sha1)
    );
    assert!(
        !imported
            .objects
            .contains(&Object::Blob(b"other branch content".to_vec()).id().unwrap())
    );
}

#[test]
fn retained_workspace_pack_requires_exact_scope_and_reproduces_history() {
    for algorithm in [HashAlgorithm::Sha1, HashAlgorithm::Sha256] {
        let f = Fixture::new(algorithm);
        let parent = f.commit(&f.tree(&[]), &[], "parent\n");
        let content = b"tracked file\n";
        let blob = f.blob(content);
        let tree = f.tree(&[(0o100644, &blob, b"file")]);
        let head = f.commit(&tree, &[&parent], "selected\n");
        let bundle = f.bundle(&head, "exact.bundle");
        let request = f.request(&bundle, &head);
        let expected = request.commit;
        let scope = WorkspacePackScope {
            tenant: "test".into(),
            repository: uuid::Uuid::from_u128(1),
            epoch: 2,
        };
        let imported = import_with_workspace_pack(&f.store("native"), request, &scope).unwrap();
        let load = |scope: &WorkspacePackScope, native: ObjectId, limits: Limits| {
            WorkspacePack::load(
                f.dir.path(),
                f.dir.path(),
                WorkspacePackIdentity {
                    scope,
                    native,
                    snapshot: imported.snapshot,
                    origin: expected,
                },
                limits,
            )
        };
        let limits = Limits::default();
        for wrong_scope in [
            WorkspacePackScope {
                tenant: "another-tenant".into(),
                ..scope.clone()
            },
            WorkspacePackScope {
                repository: uuid::Uuid::from_u128(2),
                ..scope.clone()
            },
            WorkspacePackScope {
                epoch: 1,
                ..scope.clone()
            },
        ] {
            assert!(load(&wrong_scope, imported.commit, limits).is_err());
        }
        assert!(load(&scope, imported.snapshot, limits).is_err());
        assert!(
            load(
                &scope,
                imported.commit,
                Limits {
                    source_bytes: 1,
                    ..limits
                }
            )
            .is_err()
        );
        let files = f.dir.path().join("files");
        fs::DirBuilder::new().mode(0o700).create(&files).unwrap();
        fs::write(files.join("file"), content).unwrap();
        seed_workspace_from_pack(
            load(&scope, imported.commit, limits).unwrap(),
            WorkspaceSeed {
                git: Path::new("/usr/bin/git"),
                files: &files,
                native: imported.commit,
                expected,
                limits,
            },
        )
        .unwrap();
        assert_eq!(text(git(&files, &["rev-parse", "HEAD"], b"")), head);
        assert_eq!(text(git(&files, &["rev-parse", "HEAD^"], b"")), parent);
        assert!(git(&files, &["status", "--porcelain"], b"").is_empty());
        assert!(git(&files, &["remote"], b"").is_empty());
        assert!(!files.join(".git/objects/info/alternates").exists());
        let artifact = f.dir.path().join("workspace-git-v1/objects.pack");
        let idx = fs::read_dir(files.join(".git/objects/pack"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|path| path.extension().is_some_and(|ext| ext == "idx"))
            .unwrap();
        assert_eq!(
            fs::read(idx.with_extension("pack")).unwrap(),
            fs::read(&artifact).unwrap()
        );
        let mut corrupt = fs::read(&artifact).unwrap();
        corrupt[20] ^= 1;
        fs::write(&artifact, corrupt).unwrap();
        assert!(load(&scope, imported.commit, limits).is_err());
    }
}
#[test]
fn actual_git_history_import_replays_every_delta_and_exports_all_original_ids() {
    for algorithm in [HashAlgorithm::Sha1, HashAlgorithm::Sha256] {
        let f = Fixture::new(algorithm);
        let binary = f.blob(b"binary\0\xff\n");
        let text_blob = f.blob(b"edited");
        let link = f.blob(b"a/file");
        let empty = f.tree(&[]);
        let flat = f.tree(&[(0o100644, &binary, b"a")]);
        let child = f.tree(&[(0o100755, &text_blob, b"file")]);
        let nested = f.tree(&[
            (0o40000, &child, b"a"),
            (0o100644, &binary, b"a.c"),
            (0o100644, &binary, b"raw-\xff\n"),
            (0o120000, &link, b"link"),
        ]);
        let root = f.commit(&empty, &[], "empty root");
        let file = f.commit(&flat, &[&root], "file");
        let dir = f.commit(&nested, &[&file], "file to directory");
        let back = f.commit(&flat, &[&dir], "directory to file");
        let unrelated = f.commit(&empty, &[], "independent root");
        let merge = f.commit(
            &nested,
            &[&back, &unrelated, &file],
            "merge without final newline",
        );
        let expected = [&root, &file, &dir, &back, &unrelated, &merge]
            .into_iter()
            .map(|id| (id.clone(), git(&f.repo, &["cat-file", "commit", id], b"")))
            .collect::<BTreeMap<_, _>>();
        let bundle = f.bundle(&merge, "complete.bundle");
        let store = f.store("native");
        let imported = import(&store, f.request(&bundle, &merge)).unwrap();
        assert_eq!(imported.filesystem_entries, 5);
        let empty_root = store
            .put(&Object::Directory(Directory::new(vec![]).unwrap()))
            .unwrap();
        let empty_base = store.put(&Object::Snapshot { root: empty_root }).unwrap();
        let mut commits = 0;
        for id in &imported.objects {
            if let Object::NativeCommit(c) = store.get(*id).unwrap() {
                commits += 1;
                let base = if let Some(parent) = c.parents.first() {
                    let Object::NativeCommit(p) = store.get(*parent).unwrap() else {
                        panic!()
                    };
                    p.snapshot
                } else {
                    empty_base
                };
                let Object::ChangeOperations(delta) = store.get(c.changes).unwrap() else {
                    panic!()
                };
                assert_eq!(
                    prepare_change(&store, base, &delta)
                        .unwrap()
                        .result_snapshot(),
                    c.snapshot
                );
                let Object::Blob(raw) = store.get(c.git_origin.as_ref().unwrap().raw).unwrap()
                else {
                    panic!()
                };
                assert!(expected.values().any(|value| *value == raw));
            }
        }
        assert_eq!(commits, 6);
        let repeated = import(&f.store("again"), f.request(&bundle, &merge)).unwrap();
        assert_eq!(imported.commit, repeated.commit);
        assert_eq!(imported.objects, repeated.objects);
        fs::remove_dir_all(&f.repo).unwrap();
        fs::remove_file(&bundle).unwrap();
        let output = f.dir.path().join("export");
        let exported = export(
            &store,
            Export {
                git: Path::new("/usr/bin/git"),
                output: &output,
                refs: BTreeMap::from([("refs/heads/main".into(), imported.commit)]),
                algorithm,
                limits: Limits::default(),
            },
        )
        .unwrap();
        assert_eq!(exported.refs["refs/heads/main"].git, merge);
        assert_eq!(
            exported
                .commits
                .values()
                .cloned()
                .collect::<std::collections::BTreeSet<_>>(),
            expected.keys().cloned().collect()
        );
        let restored = f.dir.path().join("restored.git");
        git(
            f.dir.path(),
            &[
                "clone",
                "--bare",
                output.join("history.bundle").to_str().unwrap(),
                restored.to_str().unwrap(),
            ],
            b"",
        );
        for (oid, raw) in expected {
            assert_eq!(git(&restored, &["cat-file", "commit", &oid], b""), raw);
        }
        assert_eq!(git(&restored, &["show", "main:a/file"], b""), b"edited");
    }
}
#[test]
fn incomplete_corrupt_wrong_tip_symlink_and_budget_inputs_are_rejected() {
    let f = Fixture::new(HashAlgorithm::Sha1);
    let empty = f.tree(&[]);
    let root = f.commit(&empty, &[], "root");
    let head = f.commit(&empty, &[&root], "next");
    let bundle = f.bundle(&head, "full.bundle");
    let incremental = f.dir.path().join("incremental.bundle");
    git(
        &f.repo,
        &[
            "bundle",
            "create",
            incremental.to_str().unwrap(),
            "refs/heads/main",
            &format!("^{root}"),
        ],
        b"",
    );
    assert!(import(&f.store("partial"), f.request(&incremental, &head)).is_err());
    let corrupt = f.dir.path().join("corrupt.bundle");
    let mut bytes = fs::read(&bundle).unwrap();
    *bytes.last_mut().unwrap() ^= 1;
    fs::write(&corrupt, bytes).unwrap();
    assert!(import(&f.store("corrupt"), f.request(&corrupt, &head)).is_err());
    assert!(import(&f.store("wrong"), f.request(&bundle, &"0".repeat(40))).is_err());
    let link = f.dir.path().join("linked.bundle");
    symlink(&bundle, &link).unwrap();
    assert!(import(&f.store("link"), f.request(&link, &head)).is_err());
    for (i, limits) in [
        Limits {
            objects: 1,
            ..Default::default()
        },
        Limits {
            source_bytes: 1,
            ..Default::default()
        },
        Limits {
            edges: 1,
            ..Default::default()
        },
        Limits {
            path_visits: 1,
            ..Default::default()
        },
        Limits {
            stream_bytes: 1,
            ..Default::default()
        },
    ]
    .into_iter()
    .enumerate()
    {
        let mut req = f.request(&bundle, &head);
        req.limits = limits;
        assert!(import(&f.store(&format!("bounded{i}")), req).is_err());
    }
    assert_eq!(text(git(&f.repo, &["rev-parse", "main"], b"")), head);
}
#[test]
fn unsupported_lfs_submodule_and_non_utf8_metadata_fail_explicitly() {
    let f = Fixture::new(HashAlgorithm::Sha1);
    let empty = f.tree(&[]);
    let root = f.commit(&empty, &[], "root");
    let lfs = f.blob(b"version https://git-lfs.github.com/spec/v1\noid sha256:missing\nsize 10\n");
    for (i, tree) in [
        f.tree(&[(0o100644, &lfs, b"large")]),
        f.tree(&[(0o160000, &root, b"module")]),
        f.tree(&[(0o40000, &empty, b"nested-empty")]),
    ]
    .into_iter()
    .enumerate()
    {
        let head = f.commit(&tree, &[], "unsupported");
        let bundle = f.bundle(&head, &format!("bad{i}.bundle"));
        assert!(import(&f.store(&format!("bad{i}")), f.request(&bundle, &head)).is_err());
    }
    let raw=format!("tree {empty}\nauthor Test <test@example.invalid> 0 +0000\ncommitter Test <test@example.invalid> 0 +0000\n\n").into_bytes();
    let mut raw = raw;
    raw.push(255);
    let head = text(git(
        &f.repo,
        &["hash-object", "-w", "-t", "commit", "--stdin"],
        &raw,
    ));
    let bundle = f.bundle(&head, "encoding.bundle");
    assert!(import(&f.store("encoding"), f.request(&bundle, &head)).is_err());
}

#[test]
fn workspace_seed_keeps_exact_head_and_private_git_mutations() {
    use treeharbor_git_bridge::{Error, WorkspaceSeed, seed_workspace};

    struct CountLeafReads<'a> {
        store: &'a LocalStore,
        leaf: ObjectId,
        reads: Cell<usize>,
    }

    impl ObjectStore for CountLeafReads<'_> {
        fn get(&self, id: ObjectId) -> treeharbor_core::Result<Object> {
            if id == self.leaf {
                self.reads.set(self.reads.get() + 1);
            }
            self.store.get(id)
        }

        fn put(&self, object: &Object) -> treeharbor_core::Result<ObjectId> {
            self.store.put(object)
        }
    }

    for algorithm in [HashAlgorithm::Sha1, HashAlgorithm::Sha256] {
        let f = Fixture::new(algorithm);
        let parent_tree = f.tree(&[]);
        let parent = f.commit(&parent_tree, &[], "parent\n");
        let body = b"baseline\n";
        let blob = f.blob(body);
        let tree = f.tree(&[(0o100644, &blob, b"file")]);
        let head = f.commit(&tree, &[&parent], "baseline\n");
        let bundle = f.bundle(&head, "workspace.bundle");
        let store = f.store("workspace-store");
        let imported = import(&store, f.request(&bundle, &head)).unwrap();
        let counted = CountLeafReads {
            store: &store,
            leaf: Object::Blob(body.to_vec()).id().unwrap(),
            reads: Cell::new(0),
        };
        let first = f.dir.path().join("first");
        let second = f.dir.path().join("second");
        for files in [&first, &second] {
            fs::create_dir(files).unwrap();
            fs::set_permissions(files, fs::Permissions::from_mode(0o700)).unwrap();
            fs::write(files.join("file"), body).unwrap();
        }
        let seed = |files: &Path, expected: &str| {
            counted.reads.set(0);
            let result = seed_workspace(
                &counted,
                WorkspaceSeed {
                    git: Path::new("/usr/bin/git"),
                    files,
                    native: imported.commit,
                    expected: oid(expected, algorithm),
                    limits: Limits::default(),
                },
            );
            if result.is_ok() {
                assert_eq!(counted.reads.get(), 1);
            }
            result
        };
        assert!(matches!(
            seed(&first, &parent),
            Err(Error::InvalidProjection)
        ));
        assert!(!first.join(".git").exists());
        assert_eq!(fs::read_dir(&first).unwrap().count(), 1);
        for files in [&first, &second] {
            seed(files, &head).unwrap();
            assert_eq!(text(git(files, &["rev-parse", "HEAD"], b"")), head);
            assert_eq!(text(git(files, &["rev-parse", "HEAD^"], b"")), parent);
            assert_eq!(
                text(git(files, &["rev-parse", "--abbrev-ref", "HEAD"], b"")),
                "HEAD"
            );
            assert!(git(files, &["status", "--porcelain"], b"").is_empty());
            assert!(git(files, &["remote"], b"").is_empty());
            assert!(!files.join(".git/objects/info/alternates").exists());
        }

        fs::write(first.join("file"), b"agent edit\n").unwrap();
        git(&first, &["add", "file"], b"");
        git(
            &first,
            &[
                "-c",
                "user.name=Agent",
                "-c",
                "user.email=agent@example.invalid",
                "commit",
                "-m",
                "agent edit",
            ],
            b"",
        );
        assert_ne!(text(git(&first, &["rev-parse", "HEAD"], b"")), head);
        assert_eq!(text(git(&second, &["rev-parse", "HEAD"], b"")), head);
        assert_eq!(fs::read(second.join("file")).unwrap(), body);
        assert!(matches!(seed(&first, &head), Err(Error::Configuration)));
        assert_eq!(fs::read(first.join("file")).unwrap(), b"agent edit\n");
        git(&first, &["reset", "--hard", &parent], b"");
        git(&first, &["gc", "--prune=now"], b"");
        assert!(!first.join("file").exists());
        assert_eq!(text(git(&second, &["rev-parse", "HEAD"], b"")), head);
        git(&second, &["fsck", "--strict"], b"");
        assert_eq!(fs::read(second.join("file")).unwrap(), body);
        assert!(matches!(
            store.get(imported.commit).unwrap(),
            Object::NativeCommit(c) if c.git_origin.as_deref().is_some_and(|origin| origin.oid == oid(&head, algorithm))
        ));
    }
}

#[test]
fn early_edit_rebuilds_the_git_result_tree_before_parent_history_is_available() {
    use treeharbor_git_bridge::early::{GitPathProof, verify_edit};

    for algorithm in [HashAlgorithm::Sha1, HashAlgorithm::Sha256] {
        let f = Fixture::new(algorithm);
        let raw = |kind: &str, id: &str| {
            let bytes = git(&f.repo, &["cat-file", kind, id], b"");
            bytes.iter().map(|b| format!("{b:02x}")).collect::<String>()
        };
        let original = f.blob(b"one\n");
        let sibling = f.blob(b"leave\0unchanged");
        let sub = f.tree(&[
            (0o100644, &original, b"f"),
            (0o100755, &sibling, b"sibling"),
        ]);
        let root = f.tree(&[(0o40000, &sub, b"sub"), (0o120000, &sibling, b"link")]);
        let base = f.commit(&root, &[], "edit this tree");
        let proof = GitPathProof {
            commit_hex: raw("commit", &base),
            trees_hex: vec![raw("tree", &root), raw("tree", &sub)],
        };
        let oid = format!("git:{}:{base}", algorithm.name());
        let call = |rev: &str, p: &str, m: &str, pre: &[u8], wit: &GitPathProof| {
            verify_edit(rev, p, m, pre, "100755", b"new\0bytes", wit)
        };
        let edit = call(&oid, "sub/f", "100644", b"one\n", &proof).unwrap();
        let changed = f.blob(b"new\0bytes");
        let new_sub = f.tree(&[(0o100755, &changed, b"f"), (0o100755, &sibling, b"sibling")]);
        assert_eq!(edit.base_tree, root);
        assert_eq!(
            edit.result_tree,
            f.tree(&[(0o40000, &new_sub, b"sub"), (0o120000, &sibling, b"link")])
        );
        assert!(call(&oid, "sub/f", "100644", b"ONE\n", &proof).is_err());
        assert!(call(&oid, "sub/f", "100755", b"one\n", &proof).is_err());
        assert!(call(&oid, "sub/sibling", "100644", b"one\n", &proof).is_err());
        assert!(call(&oid, ".git/f", "100644", b"one\n", &proof).is_err());
        let mut wrong = proof.clone();
        wrong.trees_hex[0] = raw("tree", &new_sub);
        assert!(call(&oid, "sub/f", "100644", b"one\n", &wrong).is_err());
        wrong.trees_hex = proof.trees_hex.clone();
        wrong.commit_hex.push_str("00");
        assert!(call(&oid, "sub/f", "100644", b"one\n", &wrong).is_err());
    }
}

#[test]
fn early_change_wire_example_has_the_documented_git_trees() {
    use treeharbor_git_bridge::early::{GitPathProof, verify_edit};
    let vector: serde_json::Value = serde_json::from_str(include_str!(
        "../../../examples/early-tree/early-change-v1.json"
    ))
    .unwrap();
    let proof: GitPathProof = serde_json::from_value(vector["proof"].clone()).unwrap();
    assert_eq!(vector["original_hex"], "626173650a");
    for (lane, hex, bytes, expected) in [
        (
            "a",
            "6c6566740a",
            b"left\n".as_slice(),
            "cbe0ee8c3a7453f61a3b82cf8a6b9a2a5a8f14e6",
        ),
        (
            "b",
            "72696768740a",
            b"right\n".as_slice(),
            "f9195dfeffe02ae1327ffc7d0255b47f0a350f46",
        ),
    ] {
        let task = &vector["tasks"][lane];
        assert_eq!(task["edited_hex"], hex);
        let verified = verify_edit(
            vector["git_revision"].as_str().unwrap(),
            vector["path"].as_str().unwrap(),
            vector["mode"].as_str().unwrap(),
            b"base\n",
            task["mode"].as_str().unwrap(),
            bytes,
            &proof,
        )
        .unwrap();
        assert_eq!(
            verified.base_tree,
            "c8aeb034b6b1d3f1d84cc0545c83f3a1b0ea9115"
        );
        assert_eq!(verified.result_tree, expected);
    }
}

#[test]
fn early_promotion_checks_siblings_and_reuses_only_digest_verified_subtrees() {
    use treeharbor_git_bridge::SnapshotProjection;

    for algorithm in [HashAlgorithm::Sha1, HashAlgorithm::Sha256] {
        let f = Fixture::new(algorithm);
        let live = f.store("native");
        let changed = f.store("only-changed-objects");
        let blob =
            |store: &LocalStore, bytes: &[u8]| store.put(&Object::Blob(bytes.to_vec())).unwrap();
        let snapshot = |store: &LocalStore, file, sibling| {
            let entries =
                [(b"a".to_vec(), file), (b"b".to_vec(), sibling)].map(|(name, target)| Entry {
                    name: Name::new(name).unwrap(),
                    value: EntryRef {
                        mode: EntryMode::File,
                        target,
                    },
                });
            let root = store
                .put(&Object::Directory(
                    Directory::new(entries.to_vec()).unwrap(),
                ))
                .unwrap();
            store.put(&Object::Snapshot { root }).unwrap()
        };
        let base_file = blob(&live, b"base");
        let sibling = blob(&live, b"kept");
        let edited_file = blob(&changed, b"edit");
        let base = snapshot(&live, base_file, sibling);
        let edit = snapshot(&changed, edited_file, sibling);
        let git_sibling = f.blob(b"kept");
        let expected = |bytes: &[u8]| {
            f.tree(&[
                (0o100644, &f.blob(bytes), b"a"),
                (0o100644, &git_sibling, b"b"),
            ])
        };
        let witness = SnapshotProjection::new(&live, base, algorithm).unwrap();
        assert_eq!(witness.root(), expected(b"base"));
        assert_eq!(
            witness.edited_root(&changed, edit).unwrap(),
            expected(b"edit")
        );

        let substituted_sibling = blob(&live, b"other");
        let forged = snapshot(&live, base_file, substituted_sibling);
        let other = SnapshotProjection::new(&live, forged, algorithm).unwrap();
        assert_ne!(other.root(), witness.root());
        // A new native sibling without a verified digest or accessible bytes cannot be projected.
        assert!(other.edited_root(&changed, edit).is_err());
    }
}
