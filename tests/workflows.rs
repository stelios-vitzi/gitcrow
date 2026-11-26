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
        git.run(&["config", "user.name", "Test Author"], true, None).unwrap();
        git.run(&["config", "user.email", "test@example.test"], true, None)
            .unwrap();
        git.run(&["config", "core.autocrlf", "false"], true, None).unwrap();
        git.run(&["config", "commit.gpgsign", "false"], true, None).unwrap();
        let workspace = Workspace::new(&dir.path().join("prefs.sqlite")).unwrap();
        let repo = workspace.open(root.to_str().unwrap()).unwrap();
        Self { dir, workspace, repo }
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
        self.git().run(&["commit", "-m", subject], true, None).unwrap();
    }
}

#[test]
fn tags_create_push_and_delete_the_selected_ref() {
    let f = Fixture::new();
    f.write("readme", "snapshot");
    f.commit("Initial commit");
    let git = f.git();
    let commit = git.text(&["rev-parse", "HEAD"], false).unwrap().trim().to_owned();
    let tag = |name: &str, action| {
        f.run(Request::Tag {
            repo: f.repo.id.clone(),
            name: name.into(),
            action,
        })
    };
    let create = |message: Option<&str>| TagAction::Create {
        commit: commit.clone(),
        message: message.map(str::to_owned),
    };
    assert_eq!(tag("v1", create(None)).unwrap_err().code, "trust");
    f.trust();
    assert!(tag("invalid..tag", create(None)).is_err());
    tag("v1", create(None)).unwrap();
    tag("release/v2", create(Some("Release two\n\nNotes."))).unwrap();
    tag("other-annotated", create(Some("Keep this tag local"))).unwrap();
    assert!(tag("v1", create(Some("Cannot replace v1"))).is_err());
    let refs = git.refs().unwrap();
    let lightweight = refs.iter().find(|r| r.full_name == "refs/tags/v1").unwrap();
    let annotated = refs.iter().find(|r| r.full_name == "refs/tags/release/v2").unwrap();
    assert_eq!(lightweight.oid, commit);
    assert!(lightweight.peeled_oid.is_empty());
    assert_ne!(annotated.oid, commit);
    assert_eq!(annotated.peeled_oid, commit);
    assert!(
        git.text(&["cat-file", "-p", &annotated.oid], false)
            .unwrap()
            .contains("Release two\n\nNotes.")
    );

    let remote_path = f.dir.path().join("tags.git");
    git.run(&["init", "--bare", remote_path.to_str().unwrap()], true, None)
        .unwrap();
    git.run(&["remote", "add", "origin", remote_path.to_str().unwrap()], true, None)
        .unwrap();
    git.run(&["config", "remote.origin.mirror", "true"], true, None)
        .unwrap();
    git.run(&["config", "push.followTags", "true"], true, None).unwrap();
    let push = |expected_oid: &str| TagAction::Push {
        expected_oid: expected_oid.into(),
        remote: "origin".into(),
    };
    assert_eq!(tag("release/v2", push(&commit)).unwrap_err().code, "tag");
    tag("release/v2", push(&annotated.oid)).unwrap();
    let remote = Git::new("git".into(), remote_path);
    let remote_refs = remote.refs().unwrap();
    assert_eq!(remote_refs.len(), 1);
    assert_eq!(remote_refs[0].full_name, annotated.full_name);
    assert_eq!(remote_refs[0].oid, annotated.oid);

    let delete = |expected_oid: &str| TagAction::Delete {
        expected_oid: expected_oid.into(),
    };
    assert!(tag("release/v2", delete(&commit)).is_err());
    tag("release/v2", delete(&annotated.oid)).unwrap();
    assert!(git.refs().unwrap().iter().all(|r| r.full_name != annotated.full_name));
    assert_eq!(remote.refs().unwrap()[0].oid, annotated.oid);
    tag("release/v2", create(None)).unwrap();
    assert!(tag("release/v2", push(&commit)).is_err());
    assert_eq!(remote.refs().unwrap()[0].oid, annotated.oid);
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
    assert!(f.git().diff("source.txt", true, None).unwrap().text.is_empty());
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
    let script = format!("echo executed > '{}'", marker.to_string_lossy().replace('\\', "/"));
    f.git()
        .run(&["config", "core.fsmonitor", &format!("!{script}")], true, None)
        .unwrap();
    f.git()
        .run(
            &["config", "diff.hostile.textconv", &format!("sh -c \"{script}\"")],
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
            &["init", "--bare", "--initial-branch=main", bare.to_str().unwrap()],
            true,
            None,
        )
        .unwrap();
    f.git()
        .run(&["remote", "add", "origin", bare.to_str().unwrap()], true, None)
        .unwrap();
    f.git().run(&["push", "-u", "origin", "main"], true, None).unwrap();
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
        fs::read_to_string(cloned.join("a.txt")).unwrap().replace("\r\n", "\n"),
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
    f.git().run(&["mv", "old.txt", "new.txt"], true, None).unwrap();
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
    assert_eq!(status.files.iter().find(|x| x.path == "l.txt").unwrap().index, "?");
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
        .run(&["merge", "--no-ff", "side", "-m", "Merge side"], true, None)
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
            &["-c", "alias.vijigit-test-wait=!sleep 20", "vijigit-test-wait"],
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

fn divergent_recovery_fixture() -> Fixture {
    let f = Fixture::new();
    f.trust();
    f.write("conflict.txt", "base\n");
    f.write("notes.txt", "base notes\n");
    f.commit("Base");
    f.git().run(&["switch", "-c", "upstream"], true, None).unwrap();
    f.write("conflict.txt", "from upstream\n");
    f.commit("Upstream update");
    f.git().run(&["switch", "main"], true, None).unwrap();
    f.write("conflict.txt", "from main\n");
    f.commit("Local update");
    f
}

#[test]
fn dirty_diverged_branch_can_be_stashed_rebased_resumed_and_pushed() {
    let f = divergent_recovery_fixture();
    let git = f.git();
    let repo = f.repo.id.clone();
    let bare_path = f.dir.path().join("upstream.git");
    let bare = Git::new("git".into(), bare_path.clone());
    git.run(&["init", "--bare", bare_path.to_str().unwrap()], true, None)
        .unwrap();
    f.run(Request::ConfigureRemote {
        repo: repo.clone(),
        name: "origin".into(),
        change: RemoteChange::Add(bare_path.to_str().unwrap().into()),
    })
    .unwrap();
    git.run(&["push", "origin", "refs/heads/upstream:refs/heads/main"], true, None)
        .unwrap();
    git.run(&["branch", "--set-upstream-to=origin/main", "main"], true, None)
        .unwrap();
    let original = git.status(false).unwrap();
    assert_eq!((original.ahead, original.behind), (1, 1));
    assert_eq!(
        f.run(Request::Remote {
            repo: repo.clone(),
            action: "pull".into(),
            remote: "origin".into(),
            branch: String::new(),
        })
        .unwrap_err()
        .code,
        "diverged"
    );

    f.write("notes.txt", "staged notes\n");
    git.run(&["add", "--", "notes.txt"], true, None).unwrap();
    f.write("notes.txt", "unstaged notes\n");
    f.write("new.txt", "untracked\n");
    let rebase = || Request::Integrate {
        repo: repo.clone(),
        kind: Integration::Rebase,
        target: "refs/remotes/origin/main".into(),
        head: original.head.clone(),
    };
    assert_eq!(f.run(rebase()).unwrap_err().code, "dirty");
    f.run(Request::SaveStash {
        repo: repo.clone(),
        message: "Preserve local work".into(),
        include_untracked: true,
    })
    .unwrap();
    let stashes: Vec<RecoveryEntry> =
        serde_json::from_value(f.run(Request::Stashes { repo: repo.clone() }).unwrap()).unwrap();
    assert_eq!(stashes.len(), 1);
    assert!(stashes[0].subject.contains("Preserve local work"));
    let after_stash = git.status(false).unwrap();
    assert!(after_stash.files.is_empty(), "{after_stash:?}");
    assert_eq!(f.run(rebase()).unwrap_err().code, "conflict");

    // Recreate the workspace and repository session with the same persistent store.
    let reopened = Workspace::new(&f.dir.path().join("prefs.sqlite")).unwrap();
    let info = reopened.open(&f.repo.path).unwrap();
    assert!(info.trusted);
    let repo = &info.id;
    let run = |request| reopened.dispatch(request, Arc::new(AtomicBool::new(false)), Arc::new(|_| {}));
    let status: Status = serde_json::from_value(run(Request::Status { repo: repo.clone() }).unwrap()).unwrap();
    assert_eq!(status.operation.as_deref(), Some("Rebase in progress"));
    assert_eq!(status.operation_progress, Some((1, 1)));
    let step = || Request::IntegrationStep {
        repo: repo.clone(),
        kind: Integration::Rebase,
        step: IntegrationStep::Continue,
    };
    assert_eq!(run(step()).unwrap_err().code, "conflict");

    let read_conflict = || -> Conflict {
        serde_json::from_value(
            run(Request::Conflict {
                repo: repo.clone(),
                path: "conflict.txt".into(),
            })
            .unwrap(),
        )
        .unwrap()
    };
    let conflict = read_conflict();
    assert_eq!(conflict.base.unwrap().text.as_deref(), Some("base\n"));
    assert_eq!(conflict.ours.unwrap().text.as_deref(), Some("from upstream\n"));
    assert_eq!(conflict.theirs.unwrap().text.as_deref(), Some("from main\n"));
    let save = |fingerprint| Request::Resolve {
        repo: repo.clone(),
        path: "conflict.txt".into(),
        fingerprint,
        resolution: Resolution::Edit("combined result\n".into()),
    };
    f.write("conflict.txt", "another editor was here\n");
    assert_eq!(run(save(conflict.fingerprint)).unwrap_err().code, "stale");
    run(save(read_conflict().fingerprint)).unwrap();
    run(step()).unwrap();
    assert_eq!(git.status(false).unwrap().operation, None);
    let entries: Vec<RecoveryEntry> =
        serde_json::from_value(run(Request::Reflog { repo: repo.clone() }).unwrap()).unwrap();
    assert!(
        entries
            .iter()
            .any(|entry| entry.oid == original.head && entry.selector.starts_with("refs/vijigit/recovery/"))
    );
    assert!(entries.iter().any(|entry| entry.selector.starts_with("HEAD@{")));
    run(Request::Branch {
        repo: repo.clone(),
        action: "recover".into(),
        name: "before-rebase".into(),
        target: original.head.clone(),
    })
    .unwrap();
    assert_eq!(git.status(false).unwrap().branch, "main");

    let stash = &stashes[0];
    run(Request::UseStash {
        repo: repo.clone(),
        action: StashAction::Pop,
        selector: stash.selector.clone(),
        oid: stash.oid.clone(),
    })
    .unwrap();
    assert_eq!(git.text(&["show", ":notes.txt"], false).unwrap(), "staged notes\n");
    assert_eq!(
        fs::read_to_string(git.cwd.join("notes.txt")).unwrap(),
        "unstaged notes\n"
    );
    assert_eq!(fs::read_to_string(git.cwd.join("new.txt")).unwrap(), "untracked\n");
    assert_eq!(
        run(Request::Stashes { repo: repo.clone() })
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        0
    );
    run(Request::PushBranch {
        repo: repo.clone(),
        remote: "origin".into(),
        source: "main".into(),
        destination: "main".into(),
        track: false,
        expected_remote_tip: None,
    })
    .unwrap();
    assert_eq!(
        bare.text(&["show", "refs/heads/main:conflict.txt"], false).unwrap(),
        "combined result\n"
    );
}

#[test]
fn merge_resolution_and_abort_use_git_operation_state() {
    let f = divergent_recovery_fixture();
    let git = f.git();
    let repo = f.repo.id.clone();
    let before = git.status(false).unwrap().head;
    let start = || Request::Integrate {
        repo: repo.clone(),
        kind: Integration::Merge,
        target: "refs/heads/upstream".into(),
        head: before.clone(),
    };
    let step = |kind, step| Request::IntegrationStep {
        repo: repo.clone(),
        kind,
        step,
    };
    assert_eq!(f.run(start()).unwrap_err().code, "conflict");
    assert_eq!(
        f.run(step(Integration::Rebase, IntegrationStep::Abort))
            .unwrap_err()
            .code,
        "operation"
    );
    f.run(step(Integration::Merge, IntegrationStep::Abort)).unwrap();
    assert_eq!(git.status(false).unwrap().head, before);
    assert!(git.status(false).unwrap().files.is_empty());
    assert_eq!(f.run(start()).unwrap_err().code, "conflict");
    let conflict: Conflict = serde_json::from_value(
        f.run(Request::Conflict {
            repo: repo.clone(),
            path: "conflict.txt".into(),
        })
        .unwrap(),
    )
    .unwrap();
    f.run(Request::Resolve {
        repo: repo.clone(),
        path: "conflict.txt".into(),
        fingerprint: conflict.fingerprint,
        resolution: Resolution::Theirs,
    })
    .unwrap();
    f.run(step(Integration::Merge, IntegrationStep::Continue)).unwrap();
    assert_eq!(git.history(0, "").unwrap()[0].parents.len(), 2);
    assert_eq!(
        git.text(&["show", "HEAD:conflict.txt"], false).unwrap(),
        "from upstream\n"
    );
}

#[test]
fn push_targets_one_branch_and_rejects_a_stale_explicit_lease() {
    let f = Fixture::new();
    f.trust();
    let git = f.git();
    f.write("a.txt", "base\n");
    f.commit("Base");
    let older = git.status(false).unwrap().head;
    f.write("a.txt", "second\n");
    f.commit("Advance");
    let tip = git.status(false).unwrap().head;
    let bare_path = f.dir.path().join("push.git");
    git.run(&["init", "--bare", bare_path.to_str().unwrap()], true, None)
        .unwrap();
    git.run(&["remote", "add", "origin", bare_path.to_str().unwrap()], true, None)
        .unwrap();
    git.run(&["tag", "-a", "release", "-m", "Release"], true, None).unwrap();
    git.run(&["config", "push.followTags", "true"], true, None).unwrap();
    git.run(
        &["config", "remote.origin.push", "+refs/heads/*:refs/heads/*"],
        true,
        None,
    )
    .unwrap();
    git.run(&["config", "remote.origin.mirror", "true"], true, None)
        .unwrap();
    let push = |source: &str, expected_remote_tip| Request::PushBranch {
        repo: f.repo.id.clone(),
        remote: "origin".into(),
        source: source.into(),
        destination: "release-line".into(),
        track: true,
        expected_remote_tip,
    };
    f.run(push("main", None)).unwrap();
    let bare = Git::new("git".into(), bare_path);
    assert_eq!(
        bare.refs()
            .unwrap()
            .iter()
            .map(|r| r.full_name.as_str())
            .collect::<Vec<_>>(),
        ["refs/heads/release-line"]
    );
    let main = git.refs().unwrap().into_iter().find(|r| r.current).unwrap();
    assert_eq!(main.upstream_remote, "origin");
    assert_eq!(main.upstream_ref, "refs/heads/release-line");
    git.run(&["branch", "old", &older], true, None).unwrap();
    assert!(f.run(push("old", None)).is_err());
    assert!(f.run(push("old", Some(older.clone()))).is_err());
    assert_eq!(bare.refs().unwrap()[0].oid, tip);
    f.run(push("old", Some(tip.clone()))).unwrap();
    assert_eq!(bare.refs().unwrap()[0].oid, older);
    let recovery: Vec<RecoveryEntry> = serde_json::from_value(
        f.run(Request::Reflog {
            repo: f.repo.id.clone(),
        })
        .unwrap(),
    )
    .unwrap();
    assert!(
        recovery
            .iter()
            .any(|entry| entry.selector.starts_with("refs/vijigit/recovery/push/") && entry.oid == tip)
    );
}

#[test]
fn initialize_and_manage_remotes_through_workspace() {
    let f = Fixture::new();
    let path = f.dir.path().join("new repository");
    fs::create_dir(&path).unwrap();
    fs::write(path.join("keep.txt"), "keep").unwrap();
    let init = || Request::Init {
        path: path.to_str().unwrap().into(),
    };
    let info: Repository = serde_json::from_value(f.run(init()).unwrap()).unwrap();
    assert!(!info.trusted);
    assert!(path.join(".git").is_dir());
    assert_eq!(fs::read_to_string(path.join("keep.txt")).unwrap(), "keep");
    assert_eq!(f.run(init()).unwrap_err().code, "init");
    let configure = |change| Request::ConfigureRemote {
        repo: info.id.clone(),
        name: "origin".into(),
        change,
    };
    assert_eq!(
        f.run(configure(RemoteChange::Add("https://example.test/repo".into())))
            .unwrap_err()
            .code,
        "trust"
    );
    f.run(Request::Trust {
        repo: info.id.clone(),
        trusted: true,
    })
    .unwrap();
    assert_eq!(
        f.run(configure(RemoteChange::Add(
            "https://user:secret@example.test/repo".into()
        )))
        .unwrap_err()
        .code,
        "url"
    );
    f.run(configure(RemoteChange::Add("https://example.test/repo".into())))
        .unwrap();
    f.run(configure(RemoteChange::SetUrl("ssh://git@[::1]/repo".into())))
        .unwrap();
    let git = Git::new("git".into(), path);
    assert_eq!(
        git.text(&["remote", "get-url", "origin"], false).unwrap().trim(),
        "ssh://git@[::1]/repo"
    );
    f.run(configure(RemoteChange::Remove)).unwrap();
    assert!(git.text(&["remote"], false).unwrap().is_empty());
}

#[test]
fn stale_stash_selection_cannot_drop_a_different_entry() {
    let f = Fixture::new();
    f.trust();
    let repo = f.repo.id.clone();
    f.write("a.txt", "base\n");
    f.commit("Base");
    let save = |message: &str| Request::SaveStash {
        repo: repo.clone(),
        message: message.into(),
        include_untracked: false,
    };
    let list = || -> Vec<RecoveryEntry> {
        serde_json::from_value(f.run(Request::Stashes { repo: repo.clone() }).unwrap()).unwrap()
    };
    f.write("a.txt", "first\n");
    f.run(save("First")).unwrap();
    let first = list().remove(0);
    f.write("a.txt", "second\n");
    f.run(save("Second")).unwrap();
    let use_entry = |entry: &RecoveryEntry, action| Request::UseStash {
        repo: repo.clone(),
        action,
        selector: entry.selector.clone(),
        oid: entry.oid.clone(),
    };
    assert_eq!(f.run(use_entry(&first, StashAction::Drop)).unwrap_err().code, "stale");
    let entries = list();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[1].oid, first.oid);
    f.run(use_entry(&entries[1], StashAction::Apply)).unwrap();
    assert_eq!(fs::read_to_string(f.git().cwd.join("a.txt")).unwrap(), "first\n");
    assert_eq!(list().len(), 2);
    f.run(use_entry(&entries[1], StashAction::Drop)).unwrap();
    assert_eq!(list().len(), 1);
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
            &["config", "gpg.program", &verifier.to_string_lossy().replace('\\', "/")],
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
    assert!(Store::open(&path).unwrap().preferences().hidden_warnings.is_empty());
}
