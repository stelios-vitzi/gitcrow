use crate::{
    git::{Git, read_worktree, validate_oid, validate_path},
    model::*,
    undo,
};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs,
    io::{Read, Write},
    process::Command,
};
use uuid::Uuid;

pub fn reset(git: &Git, oid: &str, head: &str, branch: &str, mode: ResetMode) -> Result<()> {
    validate_oid(oid)?;
    validate_oid(head)?;
    if git.text(&["cat-file", "-t", oid], false)?.trim() != "commit" {
        return Err(AppError::new("invalidOid", "Select a commit to reset to."));
    }
    let status = git.status(false)?;
    if status.head != head || status.branch != branch {
        return Err(AppError::new(
            "stale",
            "The current checkout changed. Select the target commit again.",
        ));
    }
    if status.operation.is_some() || status.files.iter().any(|file| file.conflict) {
        return Err(AppError::new(
            "operation",
            "Finish or abort the current operation before resetting.",
        ));
    }
    save_recovery_ref(git, "reset", head)?;
    let changes = match undo::snapshot(git, mode, &status) {
        Err(error) if error.code == "cancelled" => return Err(error),
        changes => changes,
    };
    let flag = match mode {
        ResetMode::Soft => "--soft",
        ResetMode::Mixed => "--mixed",
        ResetMode::Hard => "--hard",
    };
    git.run(&["reset", flag, "--no-recurse-submodules", oid, "--"], true, None)?;
    match changes {
        // Resetting to HEAD without losing anything leaves nothing to undo.
        Ok(None) if oid == head => {}
        Ok(changes) => undo::record_head(git, HeadChange::Reset { mode, changes }, &status),
        // Undoing would bring back the commit but not the changes, so do not offer it.
        Err(error) => crate::log::warn(&format!("This reset cannot be undone: {}", error.message)),
    }
    Ok(())
}

/// The root .gitignore opened for appending (created when missing), with its bytes.
fn open_ignore(git: &Git) -> Result<(fs::File, Vec<u8>)> {
    let ignore = git.cwd.join(".gitignore");
    match ignore.symlink_metadata() {
        Ok(meta) if meta.is_file() => {}
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => return Err(err.into()),
        Ok(_) => return Err(AppError::new("ignore", "The root .gitignore must be a regular file.")),
    }
    let mut file = fs::OpenOptions::new()
        .read(true)
        .append(true)
        .create(true)
        .open(ignore)?;
    let mut contents = Vec::new();
    file.read_to_end(&mut contents)?;
    if contents.contains(&0) {
        return Err(AppError::new(
            "ignore",
            "The root .gitignore contains NUL bytes. Open it in an editor.",
        ));
    }
    Ok((file, contents))
}

/// The file's line ending (CRLF when it already uses one) and the separator needed
/// before appending, so new lines never join the last existing one.
fn ignore_layout(contents: &[u8]) -> (&'static str, &'static str) {
    let rules = contents.strip_prefix(b"\xef\xbb\xbf").unwrap_or(contents);
    let newline = if contents
        .iter()
        .rposition(|b| *b == b'\n')
        .is_some_and(|i| i > 0 && contents[i - 1] == b'\r')
    {
        "\r\n"
    } else {
        "\n"
    };
    let separator = if rules.is_empty() || contents.ends_with(b"\n") {
        ""
    } else {
        newline
    };
    (newline, separator)
}

/// Append the named built-in templates to the root .gitignore, skipping rules it
/// already has. Returns how many rules were added.
pub fn add_ignore_templates(git: &Git, names: &[String]) -> Result<usize> {
    let templates = names
        .iter()
        .map(|name| {
            crate::ignore_templates::find(name)
                .ok_or_else(|| AppError::new("ignore", format!("Unknown .gitignore template \"{name}\".")))
        })
        .collect::<Result<Vec<_>>>()?;
    if templates.is_empty() {
        return Err(AppError::new("ignore", "Select at least one template."));
    }
    let (mut file, contents) = open_ignore(git)?;
    let text = String::from_utf8_lossy(contents.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&contents)).into_owned();
    let mut seen: HashSet<String> = text.lines().map(|line| line.trim_end().to_owned()).collect();
    let (newline, separator) = ignore_layout(&contents);
    let mut out = String::new();
    let mut added = 0;
    for template in templates {
        let rules: Vec<&str> = template
            .rules
            .lines()
            .filter(|rule| seen.insert((*rule).to_owned()))
            .collect();
        if rules.is_empty() {
            continue;
        }
        if !(out.is_empty() && text.trim().is_empty()) {
            out.push_str(newline);
        }
        out.push_str(&format!("# {}{newline}", template.name));
        for rule in &rules {
            out.push_str(rule);
            out.push_str(newline);
        }
        added += rules.len();
    }
    if added > 0 {
        file.write_all(format!("{separator}{out}").as_bytes())?;
    }
    Ok(added)
}

/// Add a rule for `path` (or its extension) and, with `untrack`, remove the files it
/// now covers from the index so Git stops tracking them. Working files are kept.
pub fn ignore_and_untrack(git: &Git, path: &str, target: IgnoreTarget, untrack: bool) -> Result<()> {
    add_ignore(git, path, target)?;
    if !untrack {
        return Ok(());
    }
    // Pathspec magic is off by default; enable it to say exactly literal or glob.
    let spec = match target {
        IgnoreTarget::Path => format!(":(literal){path}"),
        IgnoreTarget::Extension => {
            let extension =
                IgnoreTarget::extension(path).ok_or_else(|| AppError::new("ignore", "This file has no extension."))?;
            format!(":(glob)**/*.{extension}")
        }
    };
    git.run(
        &[
            "--no-literal-pathspecs",
            "rm",
            "--cached",
            "-r",
            "--quiet",
            "--ignore-unmatch",
            "--",
            &spec,
        ],
        true,
        None,
    )?;
    Ok(())
}

pub fn add_ignore(git: &Git, path: &str, target: IgnoreTarget) -> Result<()> {
    validate_path(path)?;
    if path.contains(['\r', '\n']) {
        return Err(AppError::new(
            "ignore",
            "A .gitignore rule cannot contain a line break.",
        ));
    }
    let (prefix, value) = match target {
        IgnoreTarget::Path => ("/", path),
        IgnoreTarget::Extension => {
            let extension =
                IgnoreTarget::extension(path).ok_or_else(|| AppError::new("ignore", "This file has no extension."))?;
            ("*.", extension)
        }
    };
    let mut rule = prefix.to_owned();
    for ch in value.chars() {
        if matches!(ch, '*' | '?' | '[' | ']' | ' ') {
            rule.push('\\');
        }
        rule.push(ch);
    }

    let (mut file, contents) = open_ignore(git)?;
    let rules = contents.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&contents);
    // A later negation can override an identical rule earlier in the file.
    let last_rule = rules
        .rsplit(|b| *b == b'\n')
        .map(|line| line.strip_suffix(b"\r").unwrap_or(line))
        .find(|line| !line.is_empty() && !line.starts_with(b"#"));
    if last_rule == Some(rule.as_bytes()) {
        return Ok(());
    }
    let (newline, separator) = ignore_layout(&contents);
    file.write_all(format!("{separator}{rule}{newline}").as_bytes())?;
    Ok(())
}

pub fn fetch(git: &Git, remote: &str, automatic: bool) -> Result<bool> {
    if !git.text(&["remote"], false)?.lines().any(|name| name == remote) {
        return Err(AppError::new("remote", "Select a configured remote."));
    }
    let remote_tips = || -> Result<HashSet<String>> {
        Ok(git
            .text(
                &["for-each-ref", "--format=%(objectname) %(symref)", "refs/remotes"],
                false,
            )?
            .lines()
            .filter_map(|line| line.strip_suffix(' ').map(str::to_owned))
            .collect())
    };
    let before = remote_tips()?;
    git.fetch(remote, automatic)?;
    let after = remote_tips()?;
    let mut input = String::new();
    for oid in after.difference(&before) {
        input.push_str(oid);
        input.push('\n');
    }
    if input.is_empty() {
        return Ok(false);
    }
    for oid in &before {
        input.push('^');
        input.push_str(oid);
        input.push('\n');
    }
    let new_commits = git.run(&["rev-list", "--max-count=1", "--stdin"], false, Some(input.as_bytes()))?;
    Ok(!new_commits.is_empty())
}

pub fn checkout_tracking(git: &Git, remote_ref: &str, local: &str) -> Result<()> {
    let full = if remote_ref.starts_with("refs/remotes/") {
        remote_ref.to_owned()
    } else {
        format!("refs/remotes/{remote_ref}")
    };
    let refs = git.refs()?;
    if !refs.iter().any(|r| r.full_name == full && r.kind == "remote") {
        return Err(AppError::new(
            "branch",
            "Select an existing remote branch. Fetch to refresh remote branches.",
        ));
    }
    let local_ref = format!("refs/heads/{local}");
    if let Some(branch) = refs.iter().find(|r| r.full_name == local_ref) {
        if branch.upstream_full != full {
            return Err(AppError::new(
                "branch",
                "A local branch with this name already exists. Choose another name.",
            ));
        }
        git.run(&["switch", "--no-guess", "--", local], true, None)?;
    } else {
        git.run(&["switch", "-c", local, "--track=direct", "--", &full], true, None)?;
    }
    Ok(())
}

pub fn discard_snapshot(
    git: &Git,
    path: &str,
    target: DiscardTarget,
    diff_fingerprint: Option<&str>,
) -> Result<(String, Option<String>)> {
    validate_path(path)?;
    let stale = || AppError::new("stale", "This file changed. Review the current changes and try again.");
    let status = git.run(
        &[
            "status",
            "--porcelain=v2",
            "-z",
            "--no-renames",
            "--untracked-files=all",
            "--",
            path,
        ],
        false,
        None,
    )?;
    let parsed = crate::git::parse_status(&status)?;
    let [file] = parsed.files.as_slice() else {
        return Err(stale());
    };
    let untracked = matches!(target, DiscardTarget::Untracked);
    let eligible = if untracked {
        file.index == "?" && file.worktree == "?"
    } else {
        !file.conflict && !file.submodule && matches!(file.worktree.as_str(), "M" | "D" | "T")
    };
    if file.path != path || !eligible {
        return Err(stale());
    }

    let absolute = git.cwd.join(path);
    for parent in absolute.ancestors().skip(1).take_while(|p| *p != git.cwd) {
        match fs::symlink_metadata(parent) {
            Ok(meta) if meta.is_dir() => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            _ => return Err(stale()),
        }
    }
    let mut hash = Sha256::new();
    hash.update(&status);
    match fs::symlink_metadata(&absolute) {
        Ok(meta) if meta.is_file() => {
            hash.update(b"file");
            hash.update(git.run(&["hash-object", "--no-filters", "--", path], false, None)?);
        }
        Ok(meta) if meta.is_symlink() => {
            hash.update(b"symlink");
            hash.update(fs::read_link(absolute)?.as_os_str().as_encoded_bytes());
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && file.worktree == "D" => hash.update(b"missing"),
        _ => return Err(stale()),
    }

    let patch = if let DiscardTarget::Hunk { index, context } = target {
        let diff = git.diff_with(path, false, None, DiffOptions::hunks(context))?;
        if diff_fingerprint.is_some_and(|expected| expected != diff.fingerprint) {
            return Err(stale());
        }
        let hunk = diff
            .hunks
            .get(index as usize)
            .filter(|_| diff.partial)
            .ok_or_else(stale)?;
        hash.update(index.to_le_bytes());
        hash.update(diff.fingerprint);
        let (header, _) = diff.text.split_once("\n@@ ").ok_or_else(stale)?;
        let mut patch = String::new();
        for line in header.lines() {
            // Keep an unstaged mode change when reversing a content hunk.
            if !line.starts_with("old mode ") && !line.starts_with("new mode ") {
                patch.push_str(line);
                patch.push('\n');
            }
        }
        patch.push_str(&hunk.standalone(true));
        Some(patch)
    } else {
        None
    };
    let fingerprint = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    Ok((fingerprint, patch))
}

pub fn discard(git: &Git, path: &str, target: DiscardTarget, fingerprint: &str) -> Result<()> {
    let (current, patch) = discard_snapshot(git, path, target, None)?;
    if current != fingerprint {
        return Err(AppError::new(
            "stale",
            "This file changed after confirmation opened. Review it and try again.",
        ));
    }
    match target {
        DiscardTarget::File => git.run(
            &["restore", "--worktree", "--no-recurse-submodules", "--", path],
            true,
            None,
        )?,
        DiscardTarget::Untracked => git.run(
            &[
                "--no-literal-pathspecs",
                "clean",
                "-f",
                "--",
                &format!(":(top,literal){path}"),
                // A pathspec can match a directory recursively even without -d.
                &format!(":(top,exclude,literal){path}/"),
            ],
            true,
            None,
        )?,
        DiscardTarget::Hunk { .. } => git.run(
            &["apply", "--reverse", "--whitespace=nowarn"],
            true,
            patch.as_deref().map(str::as_bytes),
        )?,
    };
    Ok(())
}

pub fn integrate(git: &Git, kind: Integration, target: &str, head: &str, autostash: bool) -> Result<()> {
    if !matches!(kind, Integration::Merge | Integration::Rebase) {
        return Err(AppError::new("operation", "Select Merge or Rebase for branches."));
    }
    validate_oid(head)?;
    if !target.starts_with("refs/heads/") && !target.starts_with("refs/remotes/") {
        return Err(AppError::new("branch", "Select a local or remote-tracking branch."));
    }
    git.run(&["check-ref-format", target], false, None)?;
    let target = git.text(
        &[
            "rev-parse",
            "--verify",
            "--end-of-options",
            &format!("{target}^{{commit}}"),
        ],
        false,
    )?;
    let target = target.trim();
    validate_oid(target)?;
    let status = git.status(false)?;
    if status.head != head || status.branch == "(detached)" {
        return Err(AppError::new(
            "stale",
            "The current branch changed. Refresh before retrying.",
        ));
    }
    if autostash {
        // Git stashes tracked changes and reapplies them when the operation ends,
        // including after a paused merge or rebase is continued or aborted.
        require_no_operation(&status)?;
    } else {
        require_clean(&status)?;
    }
    if kind == Integration::Rebase {
        save_recovery_ref(git, "rebase", head)?;
    }
    let stash = if autostash { "--autostash" } else { "--no-autostash" };
    let args: &[&str] = match kind {
        Integration::Merge => &["merge", "--ff", "--no-edit", stash, "--", target],
        Integration::Rebase => &[
            "rebase",
            "--merge",
            stash,
            "--no-update-refs",
            "--no-rebase-merges",
            "--",
            target,
        ],
        _ => unreachable!(),
    };
    run_integration(git, args)
}

pub(crate) fn require_no_operation(status: &Status) -> Result<()> {
    if status.operation.is_some() || status.files.iter().any(|f| f.conflict) {
        return Err(AppError::new(
            "operation",
            "Finish the current operation and resolve conflicts first.",
        ));
    }
    Ok(())
}

pub(crate) fn require_clean(status: &Status) -> Result<()> {
    require_no_operation(status)?;
    if !status.files.is_empty() {
        return Err(AppError::new(
            "dirty",
            "Commit or stash local changes before continuing.",
        ));
    }
    Ok(())
}

pub fn integration_step(git: &Git, kind: Integration, step: IntegrationStep) -> Result<()> {
    let status = git.status(false)?;
    if Integration::in_progress(status.operation.as_deref()) != Some(kind) {
        return Err(AppError::new(
            "operation",
            "The operation changed. Refresh before retrying.",
        ));
    }
    let flag = match step {
        IntegrationStep::Continue => {
            if status.files.iter().any(|f| f.conflict) {
                return Err(AppError::new(
                    "conflict",
                    "Resolve the remaining files before continuing.",
                ));
            }
            "--continue"
        }
        IntegrationStep::Skip if kind.can_skip() => "--skip",
        IntegrationStep::Abort => "--abort",
        IntegrationStep::Skip => return Err(AppError::new("operation", "A merge cannot skip commits.")),
    };
    if let Some(oid) = &status.split {
        crate::rewrite::split_step(git, oid, &status, step)?;
    }
    run_integration(git, &[kind.command(), flag])?;
    if kind == Integration::Rebase && step != IntegrationStep::Abort {
        crate::rewrite::start_split(git)?;
    }
    Ok(())
}

pub(crate) fn run_integration(git: &Git, args: &[&str]) -> Result<()> {
    let mut command = git.command(true);
    command.env("GIT_EDITOR", ":").args(args);
    if args.first() == Some(&"rebase") && matches!(args.get(1), Some(&"--continue" | &"--skip")) {
        crate::rewrite::continue_editor(git, &mut command)?;
    }
    run_integration_command(git, command)
}

pub(crate) fn run_integration_command(git: &Git, command: Command) -> Result<()> {
    git.run_command(command, None).map_err(|error| {
        if error.code == "git" && git.status(false).is_ok_and(|s| s.files.iter().any(|f| f.conflict)) {
            AppError::new(
                "conflict",
                "Git paused with conflicts. Open Resolve conflicts to continue.",
            )
        } else {
            error
        }
    })?;
    Ok(())
}

pub fn push(
    git: &Git,
    remote: &str,
    source: &str,
    destination: &str,
    track: bool,
    expected_remote_tip: Option<&str>,
    tags: bool,
) -> Result<()> {
    if !git.text(&["remote"], false)?.lines().any(|name| name == remote) {
        return Err(AppError::new("remote", "Select a configured remote."));
    }
    let source_name = source;
    let source = format!("refs/heads/{source_name}");
    let destination = format!("refs/heads/{destination}");
    for name in [&source, &destination] {
        git.run(&["check-ref-format", name], false, None)?;
    }
    if git
        .run(&["show-ref", "--verify", "--quiet", "--", &source], false, None)
        .is_err()
    {
        return Err(AppError::new(
            "branch",
            format!("Local branch {source_name} no longer exists."),
        ));
    }
    let config = format!("remote.{remote}.mirror=false");
    let refspec = format!("{source}:{destination}");
    let mut args = vec![
        "-c",
        &config,
        "push",
        "--progress",
        "--no-follow-tags",
        "--recurse-submodules=no",
    ];
    if track {
        args.push("--set-upstream");
    }
    let lease;
    if let Some(expected) = expected_remote_tip {
        validate_oid(expected)?;
        if expected.bytes().all(|b| b == b'0') {
            return Err(AppError::new(
                "lease",
                "Fetch the destination branch before replacing its history.",
            ));
        }
        lease = format!("--force-with-lease={destination}:{expected}");
        args.push(&lease);
        save_recovery_ref(git, "push", expected)?;
    }
    args.extend(["--", remote, &refspec]);
    if tags {
        // No leading '+': existing remote tags are never overwritten.
        args.push("refs/tags/*:refs/tags/*");
    }
    git.run(&args, true, None)?;
    Ok(())
}

pub fn tag(git: &Git, name: &str, action: TagAction) -> Result<()> {
    if name.is_empty() || name.starts_with('-') {
        return Err(AppError::new("tag", "Enter a valid tag name."));
    }
    let tag_ref = format!("refs/tags/{name}");
    git.run(&["check-ref-format", &tag_ref], false, None)?;
    match action {
        TagAction::Create { commit, message } => {
            validate_oid(&commit)?;
            if git.text(&["cat-file", "-t", &commit], false)?.trim() != "commit" {
                return Err(AppError::new("tag", "Select a commit to tag."));
            }
            if let Some(message) = message {
                if message.trim().is_empty() {
                    return Err(AppError::new("tag", "Enter a message for the annotated tag."));
                }
                git.run(&["tag", "-a", "-m", &message, "--", name, &commit], true, None)?;
            } else {
                git.run(&["tag", "--no-sign", "--", name, &commit], true, None)?;
            }
        }
        TagAction::Delete { expected_oid } => {
            validate_oid(&expected_oid)?;
            git.run(&["update-ref", "--no-deref", "-d", &tag_ref, &expected_oid], true, None)?;
        }
        TagAction::Push { expected_oid, remote } => {
            validate_oid(&expected_oid)?;
            if !git.text(&["remote"], false)?.lines().any(|name| name == remote) {
                return Err(AppError::new("remote", "Select a configured remote."));
            }
            if !git
                .text(&["show-ref", "--verify", "--hash", "--", &tag_ref], false)
                .is_ok_and(|oid| oid.trim() == expected_oid)
            {
                return Err(AppError::new(
                    "tag",
                    "The tag changed or was removed. Refresh before retrying.",
                ));
            }
            let config = format!("remote.{remote}.mirror=false");
            let refspec = format!("{expected_oid}:{tag_ref}");
            git.run(
                &[
                    "-c",
                    &config,
                    "push",
                    "--progress",
                    "--no-follow-tags",
                    "--recurse-submodules=no",
                    "--",
                    &remote,
                    &refspec,
                ],
                true,
                None,
            )?;
        }
    }
    Ok(())
}

pub(crate) fn save_recovery_ref(git: &Git, operation: &str, oid: &str) -> Result<()> {
    git.run(
        &[
            "update-ref",
            "--create-reflog",
            "-m",
            &format!("VijiGit: before {operation}"),
            &format!("refs/vijigit/recovery/{operation}/{oid}"),
            oid,
        ],
        true,
        None,
    )?;
    Ok(())
}

pub fn entries(git: &Git, stashes: bool) -> Result<Vec<RecoveryEntry>> {
    let args: &[&str] = if stashes {
        &["stash", "list", "--format=%gd%x00%H%x00%gs", "-z"]
    } else {
        &["reflog", "show", "-100", "--format=%gd%x00%H%x00%gs", "-z"]
    };
    let output = git.text(args, false)?;
    let mut entries = output
        .split_terminator('\0')
        .collect::<Vec<_>>()
        .as_chunks::<3>()
        .0
        .iter()
        .map(|row| RecoveryEntry {
            selector: row[0].into(),
            oid: row[1].into(),
            subject: row[2].into(),
        })
        .collect::<Vec<_>>();
    if !stashes {
        let saved = git.text(
            &[
                "for-each-ref",
                "--count=100",
                "--sort=-creatordate",
                "--format=%(refname)%00%(objectname)%00%(subject)",
                "refs/vijigit/recovery/",
            ],
            false,
        )?;
        let refs = saved.lines().filter_map(|line| {
            let mut fields = line.splitn(3, '\0');
            Some(RecoveryEntry {
                selector: fields.next()?.into(),
                oid: fields.next()?.into(),
                subject: fields.next()?.into(),
            })
        });
        entries.splice(0..0, refs);
    }
    Ok(entries)
}

struct StageVersion {
    mode: String,
    oid: String,
}

struct ConflictState {
    stages: [Option<StageVersion>; 3],
    fingerprint: String,
    result: Option<String>,
}

fn editable_text(bytes: Vec<u8>) -> Option<String> {
    if bytes.len() > 1024 * 1024 || bytes.contains(&0) {
        return None;
    }
    String::from_utf8(bytes).ok()
}

fn conflict_state(git: &Git, path: &str) -> Result<ConflictState> {
    validate_path(path)?;
    let index = git.run(&["ls-files", "--unmerged", "-z", "--", path], false, None)?;
    let mut stages = [None, None, None];
    for row in index.split(|b| *b == 0).filter(|row| !row.is_empty()) {
        let row = std::str::from_utf8(row).map_err(|_| AppError::new("encoding", "Cannot read the conflict path."))?;
        let Some((header, name)) = row.split_once('\t') else {
            continue;
        };
        if name != path {
            continue;
        }
        let mut fields = header.split_whitespace();
        if let (Some(mode), Some(oid), Some(stage)) = (fields.next(), fields.next(), fields.next())
            && let Some(slot) = stage
                .parse::<usize>()
                .ok()
                .and_then(|i| i.checked_sub(1))
                .and_then(|i| stages.get_mut(i))
        {
            *slot = Some(StageVersion {
                mode: mode.into(),
                oid: oid.into(),
            });
        }
    }
    if stages.iter().all(Option::is_none) {
        return Err(AppError::new(
            "stale",
            "This file no longer has an unresolved conflict.",
        ));
    }
    let worktree = git.cwd.join(path);
    let mut hash = Sha256::new();
    hash.update(&index);
    let result = match fs::symlink_metadata(&worktree) {
        Ok(meta) if meta.is_file() && meta.len() <= 1024 * 1024 => {
            let bytes = read_worktree(&git.cwd, path)?;
            hash.update(b"file");
            hash.update(&bytes);
            editable_text(bytes)
        }
        Ok(meta) => {
            hash.update(format!("{:?} {:?} {}", meta.file_type(), meta.modified(), meta.len()));
            None
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            hash.update(b"missing");
            None
        }
        Err(e) => return Err(e.into()),
    };
    let result = result.filter(|_| stages.iter().flatten().all(|v| v.mode.starts_with("100")));
    let fingerprint = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    Ok(ConflictState {
        stages,
        fingerprint,
        result,
    })
}

pub fn conflict(git: &Git, path: &str) -> Result<Conflict> {
    let state = conflict_state(git, path)?;
    let version = |stage: &Option<StageVersion>| -> Result<Option<ConflictVersion>> {
        stage
            .as_ref()
            .map(|v| {
                let text = if v.mode.starts_with("100") {
                    let size = git.text(&["cat-file", "-s", &v.oid], false)?;
                    if size.trim().parse::<u64>().is_ok_and(|n| n <= 1024 * 1024) {
                        editable_text(git.run(&["cat-file", "blob", &v.oid], false, None)?)
                    } else {
                        None
                    }
                } else {
                    None
                };
                Ok(ConflictVersion { text })
            })
            .transpose()
    };
    Ok(Conflict {
        fingerprint: state.fingerprint,
        base: version(&state.stages[0])?,
        ours: version(&state.stages[1])?,
        theirs: version(&state.stages[2])?,
        result: state.result,
    })
}

pub fn resolve(git: &Git, path: &str, fingerprint: &str, resolution: Resolution) -> Result<()> {
    let state = conflict_state(git, path)?;
    if state.fingerprint != fingerprint {
        return Err(AppError::new(
            "stale",
            "The index or file changed. Reopen the conflict before saving.",
        ));
    }
    match resolution {
        Resolution::Edit(text) => {
            if state.result.is_none() || text.len() > 1024 * 1024 || text.contains('\0') {
                return Err(AppError::new("conflict", "The editor supports text files up to 1 MiB."));
            }
            let file = git.cwd.join(path);
            let canonical = file.canonicalize()?;
            if file != canonical || !fs::symlink_metadata(&file)?.is_file() {
                return Err(AppError::new(
                    "invalidPath",
                    "Choose a regular file inside the working tree.",
                ));
            }
            let temporary = file.with_file_name(format!(".vijigit-{}.tmp", Uuid::new_v4()));
            let replace = (|| -> std::io::Result<()> {
                let mut output = fs::OpenOptions::new().write(true).create_new(true).open(&temporary)?;
                output.write_all(text.as_bytes())?;
                output.set_permissions(fs::metadata(&file)?.permissions())?;
                drop(output);
                fs::rename(&temporary, &file)
            })();
            if replace.is_err() {
                let _ = fs::remove_file(&temporary);
            }
            replace?;
        }
        Resolution::Ours | Resolution::Theirs => {
            let ours = matches!(resolution, Resolution::Ours);
            let stage = if ours { &state.stages[1] } else { &state.stages[2] };
            let Some(stage) = stage else {
                git.run(&["rm", "--", path], true, None)?;
                return Ok(());
            };
            if stage.mode == "160000" {
                return Err(AppError::new(
                    "conflict",
                    "Select the submodule commit in the terminal, then mark it resolved.",
                ));
            }
            let side = if ours { "--ours" } else { "--theirs" };
            git.run(&["checkout", side, "--", path], true, None)?;
            let entry = format!("{},{},{path}", stage.mode, stage.oid);
            git.run(&["update-index", "--cacheinfo", &entry], true, None)
                .map_err(after_worktree_change)?;
            return Ok(());
        }
        Resolution::MarkResolved => {}
    }
    if fs::symlink_metadata(git.cwd.join(path)).is_ok_and(|m| m.is_dir())
        && !state.stages.iter().flatten().any(|v| v.mode == "160000")
    {
        return Err(AppError::new(
            "conflict",
            "Resolve the file/directory collision before marking this path resolved.",
        ));
    }
    git.run(&["add", "-A", "--", path], true, None)
        .map_err(after_worktree_change)?;
    Ok(())
}

fn after_worktree_change(error: AppError) -> AppError {
    AppError::new(
        &error.code,
        format!(
            "Git did not stage the file. Reopen the conflict before retrying. {}",
            error.message
        ),
    )
}
