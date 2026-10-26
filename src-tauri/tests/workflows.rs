use std::{
    fs,
    path::Path,
    sync::{Arc, atomic::AtomicBool},
};
use tempfile::TempDir;
use vijigit_lib::{
    git::{Git, parse_status, validate_path},
    model::*,
    workspace::Workspace,
};

struct Fixture {
    dir: TempDir,
    workspace: Workspace,
    repo: Repository,
}
impl Fixture {
    fn new() -> Self {
        let dir = TempDir::new().unwrap();
        let root = dir.path().join("repository with spaces");
        fs::create_dir(&root).unwrap();
        let git = Git::new("git".into(), root.clone());
        git.run(&["init", "-b", "main"], true, None).unwrap();
        git.run(&["config", "user.name", "Test Author"], true, None)
            .unwrap();
        git.run(&["config", "user.email", "test@example.test"], true, None)
            .unwrap();
        git.run(&["config", "core.autocrlf", "false"], true, None)
            .unwrap();
        git.run(&["config", "commit.gpgsign", "false"], true, None)
            .unwrap();
        let workspace = Workspace::new(&dir.path().join("prefs.sqlite")).unwrap();
        let repo = workspace.open(root.to_str().unwrap()).unwrap();
        Self {
            dir,
            workspace,
            repo,
        }
    }
    fn git(&self) -> Git {
        Git::new("git".into(), Path::new(&self.repo.path).into())
    }
    fn run(&self, request: Request) -> Result<serde_json::Value> {
        self.workspace
            .dispatch(request, Arc::new(AtomicBool::new(false)), Arc::new(|_| {}))
    }
    fn trust(&self) {
        self.run(Request::Trust {
            repo: self.repo.id.clone(),
            trusted: true,
        })
        .unwrap();
    }
    fn write(&self, name: &str, text: impl AsRef<[u8]>) {
        fs::write(Path::new(&self.repo.path).join(name), text).unwrap();
    }
    fn commit(&self, subject: &str) {
        self.git().run(&["add", "--all"], true, None).unwrap();
        self.git()
            .run(&["commit", "-m", subject], true, None)
            .unwrap();
    }
}

#[test]
fn empty_repository_is_inspectable_but_mutations_require_trust() {
    let f = Fixture::new();
    assert!(f.git().history(0, "").unwrap().is_empty());
    f.write("hello world.txt", "hello\n");
    let err = f
        .run(Request::Stage {
            repo: f.repo.id.clone(),
            paths: vec!["hello world.txt".into()],
            unstage: false,
        })
        .unwrap_err();
    assert_eq!(err.code, "trust");
    f.trust();
    f.run(Request::Stage {
        repo: f.repo.id.clone(),
        paths: vec!["hello world.txt".into()],
        unstage: false,
    })
    .unwrap();
    assert_eq!(f.git().status(false).unwrap().files[0].index, "A");
    f.run(Request::Stage {
        repo: f.repo.id.clone(),
        paths: vec!["hello world.txt".into()],
        unstage: true,
    })
    .unwrap();
    assert_eq!(f.git().status(false).unwrap().files[0].index, "?");
}

#[test]
fn hunk_staging_rejects_stale_content_and_preserves_other_changes() {
    let f = Fixture::new();
    f.trust();
    let original = (1..=30).map(|i| format!("line {i}\n")).collect::<String>();
    f.write("source.txt", &original);
    f.commit("Initial");
    let changed = original
        .replace("line 2\n", "changed 2\n")
        .replace("line 28\n", "changed 28\n");
    f.write("source.txt", &changed);
    let diff = f.git().diff("source.txt", false, None).unwrap();
    assert_eq!(diff.hunks.len(), 2);
    f.run(Request::StageHunk {
        repo: f.repo.id.clone(),
        path: "source.txt".into(),
        staged: false,
        index: 0,
        fingerprint: diff.fingerprint.clone(),
    })
    .unwrap();
    let cached = f.git().text(&["show", ":source.txt"], false).unwrap();
    assert!(cached.contains("changed 2\n"));
    assert!(!cached.contains("changed 28\n"));
    let err = f
        .run(Request::StageHunk {
            repo: f.repo.id.clone(),
            path: "source.txt".into(),
            staged: false,
            index: 1,
            fingerprint: diff.fingerprint,
        })
        .unwrap_err();
    assert_eq!(err.code, "stalePatch");
    let cached_diff = f.git().diff("source.txt", true, None).unwrap();
    f.run(Request::StageHunk {
        repo: f.repo.id.clone(),
        path: "source.txt".into(),
        staged: true,
        index: 0,
        fingerprint: cached_diff.fingerprint,
    })
    .unwrap();
    assert!(
        f.git()
            .diff("source.txt", true, None)
            .unwrap()
            .text
            .is_empty()
    );
    assert_eq!(
        fs::read_to_string(Path::new(&f.repo.path).join("source.txt")).unwrap(),
        changed
    );
}

#[test]
fn commit_subject_body_history_search_and_drafts_round_trip() {
    let f = Fixture::new();
    f.trust();
    f.write("δ file.txt", "one\r\ntwo\r\n");
    f.run(Request::Stage {
        repo: f.repo.id.clone(),
        paths: vec!["δ file.txt".into()],
        unstage: false,
    })
    .unwrap();
    f.run(Request::Draft {
        repo: f.repo.id.clone(),
        draft: Some(Draft {
            subject: "First".into(),
            body: "Description".into(),
        }),
    })
    .unwrap();
    f.run(Request::Commit {
        repo: f.repo.id.clone(),
        subject: "First".into(),
        body: "Description".into(),
    })
    .unwrap();
    let history = f.git().history(0, "First").unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].subject, "First");
    assert!(
        f.git()
            .diff("δ file.txt", false, Some(&history[0].oid))
            .unwrap()
            .text
            .contains("+one")
    );
    assert!(f.git().history(0, "missing").unwrap().is_empty());
    let details = f
        .run(Request::CommitDetails {
            repo: f.repo.id.clone(),
            oid: history[0].oid.clone(),
        })
        .unwrap();
    assert!(details["message"].as_str().unwrap().contains("Description"));
    assert_eq!(details["files"][0], "δ file.txt");
    let source = f
        .run(Request::Source {
            repo: f.repo.id.clone(),
            oid: history[0].oid.clone(),
            path: "δ file.txt".into(),
        })
        .unwrap();
    assert_eq!(source["text"], "one\r\ntwo\r\n");
    assert_eq!(
        f.run(Request::Draft {
            repo: f.repo.id.clone(),
            draft: None
        })
        .unwrap()["subject"],
        ""
    );
}

#[test]
fn inspection_never_runs_fsmonitor_or_textconv() {
    let f = Fixture::new();
    f.write("sample.txt", "before\n");
    f.commit("Initial");
    let marker = f.dir.path().join("executed");
    let script = format!(
        "echo executed > '{}'",
        marker.to_string_lossy().replace('\\', "/")
    );
    f.git()
        .run(
            &["config", "core.fsmonitor", &format!("!{script}")],
            true,
            None,
        )
        .unwrap();
    f.git()
        .run(
            &[
                "config",
                "diff.hostile.textconv",
                &format!("sh -c \"{script}\""),
            ],
            true,
            None,
        )
        .unwrap();
    f.write(".gitattributes", "*.txt diff=hostile\n");
    f.write("sample.txt", "after\n");
    f.git().status(false).unwrap();
    f.git().diff("sample.txt", false, None).unwrap();
    f.git().history(0, "").unwrap();
    assert!(!marker.exists());
}

#[test]
fn branches_preserve_dirty_files_and_refuse_unsafe_names() {
    let f = Fixture::new();
    f.trust();
    f.write("a.txt", "base\n");
    f.commit("Initial");
    f.run(Request::Branch {
        repo: f.repo.id.clone(),
        action: "create".into(),
        name: "feature/test".into(),
        target: "".into(),
    })
    .unwrap();
    assert_eq!(f.git().status(false).unwrap().branch, "feature/test");
    f.write("a.txt", "dirty\n");
    f.run(Request::Branch {
        repo: f.repo.id.clone(),
        action: "switch".into(),
        name: "main".into(),
        target: "".into(),
    })
    .unwrap();
    assert_eq!(
        fs::read_to_string(Path::new(&f.repo.path).join("a.txt")).unwrap(),
        "dirty\n"
    );
    assert!(
        f.run(Request::Branch {
            repo: f.repo.id.clone(),
            action: "create".into(),
            name: "--force".into(),
            target: "".into()
        })
        .is_err()
    );
}

#[test]
fn clone_push_fetch_and_fast_forward_pull_with_local_remote() {
    let f = Fixture::new();
    f.trust();
    f.write("a.txt", "base\n");
    f.commit("Initial");
    let bare = f.dir.path().join("remote.git");
    f.git()
        .run(
            &[
                "init",
                "--bare",
                "--initial-branch=main",
                bare.to_str().unwrap(),
            ],
            true,
            None,
        )
        .unwrap();
    f.git()
        .run(
            &["remote", "add", "origin", bare.to_str().unwrap()],
            true,
            None,
        )
        .unwrap();
    f.git()
        .run(&["push", "-u", "origin", "main"], true, None)
        .unwrap();
    let cloned = f.dir.path().join("cloned");
    let clone = f
        .run(Request::Clone {
            url: bare.to_string_lossy().into_owned(),
            destination: cloned.to_string_lossy().into_owned(),
        })
        .unwrap();
    let id = clone["id"].as_str().unwrap().to_owned();
    f.run(Request::Trust {
        repo: id.clone(),
        trusted: true,
    })
    .unwrap();
    f.run(Request::Branch {
        repo: id.clone(),
        action: "track".into(),
        name: "origin/main".into(),
        target: "tracked-main".into(),
    })
    .unwrap();
    let cloned_git = Git::new("git".into(), cloned.clone());
    assert_eq!(
        cloned_git.status(false).unwrap().upstream.as_deref(),
        Some("origin/main")
    );
    f.write("a.txt", "new\n");
    f.commit("Update");
    f.run(Request::Remote {
        repo: f.repo.id.clone(),
        action: "push".into(),
        remote: "origin".into(),
        branch: "main".into(),
    })
    .unwrap();
    f.run(Request::Remote {
        repo: id.clone(),
        action: "fetch".into(),
        remote: "origin".into(),
        branch: "".into(),
    })
    .unwrap();
    f.run(Request::Remote {
        repo: id,
        action: "pull".into(),
        remote: "origin".into(),
        branch: "".into(),
    })
    .unwrap();
    assert_eq!(
        fs::read_to_string(cloned.join("a.txt"))
            .unwrap()
            .replace("\r\n", "\n"),
        "new\n"
    );
    let info = f.workspace.open(bare.to_str().unwrap()).unwrap();
    assert!(info.bare);
}

#[test]
fn binary_and_rename_are_whole_file_only() {
    let f = Fixture::new();
    f.write("image.bin", [0, 1, 2]);
    f.write("old.txt", "same\n");
    f.commit("Initial");
    f.write("image.bin", [0, 1, 3]);
    assert!(f.git().diff("image.bin", false, None).unwrap().binary);
    f.git()
        .run(&["mv", "old.txt", "new.txt"], true, None)
        .unwrap();
    let status = f.git().status(false).unwrap();
    let rename = status.files.iter().find(|x| x.index == "R").unwrap();
    assert_eq!(rename.old_path.as_deref(), Some("old.txt"));
    assert!(!f.git().diff("new.txt", true, None).unwrap().partial);
}

#[test]
fn path_and_literal_pathspec_safety() {
    for path in [
        "../secret",
        "/etc/passwd",
        "C:/Windows/file",
        ".git/config",
        "foo/../../bar",
        "x\\y",
        "",
    ] {
        assert!(validate_path(path).is_err(), "{path}");
    }
    let f = Fixture::new();
    f.trust();
    f.write("[literal].txt", "yes\n");
    f.write("l.txt", "no\n");
    f.run(Request::Stage {
        repo: f.repo.id.clone(),
        paths: vec!["[literal].txt".into()],
        unstage: false,
    })
    .unwrap();
    let status = f.git().status(false).unwrap();
    assert_eq!(
        status
            .files
            .iter()
            .find(|x| x.path == "l.txt")
            .unwrap()
            .index,
        "?"
    );
}

#[test]
fn status_parser_handles_conflicts_and_special_names() {
    let bytes = b"# branch.head main\0# branch.ab +2 -3\0u UU N... 100644 100644 100644 100644 a b c conflict file.txt\0? untracked\nname\0";
    let s = parse_status(bytes).unwrap();
    assert_eq!((s.ahead, s.behind), (2, 3));
    assert!(s.files[0].conflict);
    assert_eq!(s.files[0].path, "conflict file.txt");
    assert_eq!(s.files[1].path, "untracked\nname");
}

#[test]
fn index_locks_and_failing_hooks_preserve_drafts_and_index() {
    let f = Fixture::new();
    f.trust();
    f.write("a.txt", "base\n");
    f.commit("Initial");
    f.write("a.txt", "changed\n");
    let lock = Path::new(&f.repo.path).join(".git/index.lock");
    fs::write(&lock, "fixture lock").unwrap();
    let err = f
        .run(Request::Stage {
            repo: f.repo.id.clone(),
            paths: vec!["a.txt".into()],
            unstage: false,
        })
        .unwrap_err();
    assert_eq!(err.code, "locked");
    fs::remove_file(lock).unwrap();
    f.run(Request::Stage {
        repo: f.repo.id.clone(),
        paths: vec!["a.txt".into()],
        unstage: false,
    })
    .unwrap();
    let hook = Path::new(&f.repo.path).join(".git/hooks/pre-commit");
    fs::write(&hook, "#!/bin/sh\necho fixture-hook-refused >&2\nexit 1\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    }
    f.run(Request::Draft {
        repo: f.repo.id.clone(),
        draft: Some(Draft {
            subject: "Keep my draft".into(),
            body: "Details".into(),
        }),
    })
    .unwrap();
    let err = f
        .run(Request::Commit {
            repo: f.repo.id.clone(),
            subject: "Keep my draft".into(),
            body: "Details".into(),
        })
        .unwrap_err();
    assert!(err.message.contains("fixture-hook-refused"));
    assert_eq!(
        f.run(Request::Draft {
            repo: f.repo.id.clone(),
            draft: None
        })
        .unwrap()["subject"],
        "Keep my draft"
    );
    assert_eq!(f.git().status(false).unwrap().files[0].index, "M");
}

#[test]
fn linked_worktree_detached_head_and_merge_details_are_inspectable() {
    let f = Fixture::new();
    f.write("a.txt", "base\n");
    f.commit("Initial");
    let linked = f.dir.path().join("linked");
    f.git()
        .run(
            &["worktree", "add", "-b", "linked", linked.to_str().unwrap()],
            true,
            None,
        )
        .unwrap();
    let info = f.workspace.open(linked.to_str().unwrap()).unwrap();
    assert!(!info.bare);
    let linked_git = Git::new("git".into(), linked.clone());
    linked_git.run(&["switch", "--detach"], true, None).unwrap();
    assert_eq!(linked_git.status(false).unwrap().branch, "(detached)");
    f.git().run(&["switch", "-c", "side"], true, None).unwrap();
    f.write("side.txt", "side\n");
    f.commit("Side");
    f.git().run(&["switch", "main"], true, None).unwrap();
    f.write("main.txt", "main\n");
    f.commit("Main");
    f.git()
        .run(
            &["merge", "--no-ff", "side", "-m", "Merge side"],
            true,
            None,
        )
        .unwrap();
    let head = f.git().history(0, "").unwrap()[0].clone();
    assert_eq!(head.parents.len(), 2);
    let details = f
        .run(Request::CommitDetails {
            repo: f.repo.id.clone(),
            oid: head.oid,
        })
        .unwrap();
    assert_eq!(details["files"][0], "side.txt");
}

#[test]
fn credential_url_redaction_and_patch_floor_diagnostics() {
    use vijigit_lib::git::{redact, version_warning};
    assert!(!redact("fatal: https://user:password@example.test/repo denied").contains("password"));
    assert!(version_warning("git version 2.46.2.windows.1").is_some());
    assert!(version_warning("git version 2.46.4").is_none());
    assert!(version_warning("git version 2.53.0").is_none());
}

#[test]
fn cancellation_terminates_a_git_process_tree() {
    let f = Fixture::new();
    let git = f.git();
    let cancellation = git.cancelled.clone();
    let started = std::time::Instant::now();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(250));
        cancellation.store(true, std::sync::atomic::Ordering::Relaxed);
    });
    let err = git
        .run(
            &[
                "-c",
                "alias.vijigit-test-wait=!sleep 20",
                "vijigit-test-wait",
            ],
            true,
            None,
        )
        .unwrap_err();
    assert_eq!(err.code, "cancelled");
    assert!(started.elapsed().as_secs() < 10);
}

#[test]
fn conflicts_are_reported_and_do_not_allow_an_ordinary_commit() {
    let f = Fixture::new();
    f.trust();
    f.write("conflict.txt", "base\n");
    f.commit("Base");
    f.git().run(&["switch", "-c", "other"], true, None).unwrap();
    f.write("conflict.txt", "theirs\n");
    f.commit("Theirs");
    f.git().run(&["switch", "main"], true, None).unwrap();
    f.write("conflict.txt", "ours\n");
    f.commit("Ours");
    assert!(f.git().run(&["merge", "other"], true, None).is_err());
    let status = f.git().status(false).unwrap();
    assert_eq!(status.operation.as_deref(), Some("Merge in progress"));
    assert!(status.files[0].conflict);
    let err = f
        .run(Request::Commit {
            repo: f.repo.id.clone(),
            subject: "Do not commit conflicts".into(),
            body: String::new(),
        })
        .unwrap_err();
    assert_eq!(err.code, "conflict");
}

#[test]
fn inspection_does_not_execute_configured_signature_verification() {
    let f = Fixture::new();
    f.write("a.txt", "base\n");
    f.commit("Initial");
    let tree = f.git().text(&["rev-parse", "HEAD^{tree}"], false).unwrap();
    let commit = format!(
        "tree {}\nauthor Fixture <fixture@example.test> 1700000000 +0000\ncommitter Fixture <fixture@example.test> 1700000000 +0000\ngpgsig -----BEGIN PGP SIGNATURE-----\n \n Zml4dHVyZQ==\n -----END PGP SIGNATURE-----\n\nSigned fixture\n",
        tree.trim()
    );
    let oid = f
        .git()
        .run(
            &["hash-object", "-t", "commit", "-w", "--stdin"],
            true,
            Some(commit.as_bytes()),
        )
        .unwrap();
    let oid = String::from_utf8(oid).unwrap();
    f.git()
        .run(&["update-ref", "refs/heads/main", oid.trim()], true, None)
        .unwrap();
    let marker = f.dir.path().join("signature-executed");
    let verifier = f.dir.path().join("fixture-gpg.sh");
    fs::write(
        &verifier,
        format!(
            "#!/bin/sh\necho executed > '{}'\nexit 1\n",
            marker.to_string_lossy().replace('\\', "/")
        ),
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&verifier, fs::Permissions::from_mode(0o755)).unwrap();
    }
    f.git()
        .run(
            &[
                "config",
                "gpg.program",
                &verifier.to_string_lossy().replace('\\', "/"),
            ],
            true,
            None,
        )
        .unwrap();
    f.git()
        .run(&["config", "log.showSignature", "true"], true, None)
        .unwrap();
    let _ = f.git().run(&["log", "-1", "--show-signature"], true, None);
    assert!(
        marker.exists(),
        "Fixture must actually execute the configured verifier when enabled"
    );
    fs::remove_file(&marker).unwrap();
    assert_eq!(f.git().history(0, "").unwrap()[0].subject, "Signed fixture");
    assert!(!marker.exists());
}

#[test]
fn branches_start_at_selected_commits_and_checkout_preserves_dirty_work() {
    let f = Fixture::new();
    f.trust();
    f.write("a.txt", "base\n");
    f.commit("Base");
    let base = f.git().status(false).unwrap().head;
    f.write("a.txt", "latest\n");
    f.commit("Latest");
    let latest = f.git().status(false).unwrap().head;
    f.run(Request::Branch {
        repo: f.repo.id.clone(),
        action: "create".into(),
        name: "feature/from-base".into(),
        target: base.clone(),
    })
    .unwrap();
    let status = f.git().status(false).unwrap();
    assert_eq!(status.branch, "feature/from-base");
    assert_eq!(status.head, base);
    assert_eq!(
        fs::read_to_string(Path::new(&f.repo.path).join("a.txt")).unwrap(),
        "base\n"
    );
    f.run(Request::Branch {
        repo: f.repo.id.clone(),
        action: "checkout".into(),
        name: latest.clone(),
        target: String::new(),
    })
    .unwrap();
    let status = f.git().status(false).unwrap();
    assert_eq!(status.branch, "(detached)");
    assert_eq!(status.head, latest);
    f.write("a.txt", "keep my edits\n");
    assert!(
        f.run(Request::Branch {
            repo: f.repo.id.clone(),
            action: "checkout".into(),
            name: base.clone(),
            target: String::new(),
        })
        .is_err()
    );
    assert_eq!(f.git().status(false).unwrap().head, latest);
    assert_eq!(
        fs::read_to_string(Path::new(&f.repo.path).join("a.txt")).unwrap(),
        "keep my edits\n"
    );
    assert!(
        f.run(Request::Branch {
            repo: f.repo.id.clone(),
            action: "checkout".into(),
            name: "--discard-changes".into(),
            target: String::new(),
        })
        .is_err()
    );
    assert!(
        f.run(Request::Branch {
            repo: f.repo.id.clone(),
            action: "create".into(),
            name: "feature/invalid-start".into(),
            target: "--force".into(),
        })
        .is_err()
    );
}

#[test]
fn warning_preferences_survive_restart_and_default_for_existing_users() {
    use vijigit_lib::store::Store;
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("preferences.sqlite");
    let legacy: Preferences = serde_json::from_str(r#"{"fontSize":12}"#).unwrap();
    assert!(legacy.hidden_warnings.is_empty());
    {
        let store = Store::open(&path).unwrap();
        let mut prefs = legacy;
        prefs.hidden_warnings = vec![
            "git-version".into(),
            "inspection-mode".into(),
            "operation:Merge in progress".into(),
        ];
        store.save_preferences(&prefs).unwrap();
    }
    let store = Store::open(&path).unwrap();
    let mut prefs = store.preferences();
    assert_eq!(prefs.hidden_warnings.len(), 3);
    assert_eq!(prefs.font_size, 12);
    prefs.hidden_warnings.clear();
    store.save_preferences(&prefs).unwrap();
    drop(store);
    assert!(
        Store::open(&path)
            .unwrap()
            .preferences()
            .hidden_warnings
            .is_empty()
    );
}
