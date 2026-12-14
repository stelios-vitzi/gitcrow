use crate::{
    git::{Git, validate_oid},
    model::*,
    operations::{require_clean, run_integration, run_integration_command, save_recovery_ref},
};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use uuid::Uuid;

// Git appends the editor filename as an argument. Plans and commit messages are files,
// and their paths enter the fixed scripts through quoted environment variables.
const SEQUENCE_EDITOR: &str = r#"sh -c 'cp -R -- "$VIJIGIT_REBASE_INPUT/messages" "${1%/*}/vijigit-messages" && cat -- "$VIJIGIT_REBASE_INPUT/todo" > "$1"' --"#;
const MESSAGE_EDITOR: &str = r#"sh -c 'set -f; read -r action oid rest <<EOF
$(tail -n 1 -- "$VIJIGIT_REBASE_STATE/done")
EOF
case "$action" in reword|r) case "$oid" in ""|*[!a-fA-F0-9]*) exit 1;; esac; cat -- "$VIJIGIT_REBASE_STATE/vijigit-messages/$oid" > "$1";; esac' --"#;

// A split is `label`, `pick`, `break` in the plan. The label remembers the commit below the
// split one. Unlike `edit`, `break` still pauses when the pick stopped on a conflict first.
const SPLIT_LABEL: &str = "vijigit-split-";

fn git_path(git: &Git, name: &str) -> Result<(PathBuf, String)> {
    let path = git.text(&["rev-parse", "--git-path", name], false)?;
    let path = path.trim_end_matches(['\r', '\n']);
    Ok((git.cwd.join(path), path.to_owned()))
}

pub fn continue_editor(git: &Git, command: &mut Command) -> Result<()> {
    let (path, shell_path) = git_path(git, "rebase-merge")?;
    if path.join("vijigit-messages").is_dir() {
        command
            .env("GIT_EDITOR", MESSAGE_EDITOR)
            .env("VIJIGIT_REBASE_STATE", shell_path);
    }
    Ok(())
}

/// The commit being split, if the rebase whose state is in `state` is paused for that.
pub fn splitting(state: &Path) -> Option<String> {
    if !state.join("vijigit-messages").is_dir() {
        return None;
    }
    let done = fs::read_to_string(state.join("done")).ok()?;
    let mut steps = done.lines().rev().filter(|line| !line.trim().is_empty());
    // Git shortens the commands when rebase.abbreviateCommands is set.
    if !matches!(steps.next()?.trim(), "break" | "b") || !steps.next()?.starts_with('p') {
        return None;
    }
    let (command, label) = steps.next()?.trim().split_once(' ')?;
    let oid = label.strip_prefix(SPLIT_LABEL)?;
    (matches!(command, "label" | "l") && validate_oid(oid).is_ok()).then(|| oid.to_owned())
}

fn split_base(git: &Git, oid: &str) -> Result<String> {
    let base = git.text(
        &["rev-parse", "--verify", &format!("refs/rewritten/{SPLIT_LABEL}{oid}")],
        false,
    )?;
    Ok(base.trim().to_owned())
}

/// Files that exist in `to` but not in `from`.
fn added_files(git: &Git, from: &str, to: &str) -> Result<Vec<String>> {
    let text = git.text(
        &[
            "diff-tree",
            "-r",
            "-z",
            "--name-only",
            "--no-renames",
            "--diff-filter=A",
            from,
            to,
            "--",
        ],
        false,
    )?;
    Ok(text.split_terminator('\0').map(str::to_owned).collect())
}

/// Stage files even if they are ignored. Files missing from the working tree are left out.
fn stage(git: &Git, paths: &[String]) -> Result<()> {
    let list = paths
        .iter()
        .filter(|path| git.cwd.join(path).symlink_metadata().is_ok())
        .map(|path| format!("{path}\0"))
        .collect::<String>();
    if !list.is_empty() {
        git.run(
            &["add", "--force", "--pathspec-from-file=-", "--pathspec-file-nul"],
            true,
            Some(list.as_bytes()),
        )?;
    }
    Ok(())
}

/// The split commit as it was replayed, saved beside the rebase state so Git deletes it too.
fn whole_path(git: &Git, oid: &str) -> Result<PathBuf> {
    Ok(git_path(git, &format!("rebase-merge/vijigit-messages/whole-{oid}"))?.0)
}

/// Call after a rebase step succeeded. If it paused at a split, uncommit the changes.
pub fn start_split(git: &Git) -> Result<()> {
    while let Some(oid) = git.status(false)?.split {
        let base = split_base(git, &oid)?;
        let revisions = git.text(
            &["rev-parse", "HEAD", "HEAD^{tree}", &format!("{base}^{{tree}}")],
            false,
        )?;
        let revisions = revisions.lines().collect::<Vec<_>>();
        if revisions[1] == revisions[2] {
            // The commit is empty or was skipped, so there is nothing to split.
            run_integration(git, &["rebase", "--continue"])?;
            continue;
        }
        let whole = revisions[0];
        let added = added_files(git, &base, whole)?;
        fs::write(whole_path(git, &oid)?, whole)?;
        git.run(
            &["reset", "--mixed", "--quiet", "--no-recurse-submodules", &base, "--"],
            true,
            None,
        )?;
        // New files are untracked now. Ignored ones would not be listed, and so be lost: stage them.
        let listed = git.status(false)?.files;
        let hidden = added
            .into_iter()
            .filter(|path| !listed.iter().any(|file| file.path.trim_end_matches('/') == path))
            .collect::<Vec<_>>();
        return stage(git, &hidden);
    }
    Ok(())
}

/// Check or prepare a step of a rebase that is paused at a split.
pub fn split_step(git: &Git, oid: &str, status: &Status, step: IntegrationStep) -> Result<()> {
    match step {
        IntegrationStep::Continue if !status.files.is_empty() => Err(AppError::new(
            "dirty",
            "Commit or discard the remaining changes before continuing.",
        )),
        IntegrationStep::Continue if status.head == split_base(git, oid)? => Err(AppError::new(
            "split",
            "Commit at least one part before continuing, or abort the rebase.",
        )),
        IntegrationStep::Continue => Ok(()),
        IntegrationStep::Skip => Err(AppError::new(
            "split",
            "Commit the parts and continue, or abort the rebase.",
        )),
        IntegrationStep::Abort => {
            // Git refuses to abort over untracked files, and the split left new files untracked.
            match fs::read_to_string(whole_path(git, oid)?) {
                Ok(whole) => {
                    validate_oid(&whole)?;
                    stage(git, &added_files(git, &split_base(git, oid)?, &whole)?)
                }
                Err(_) => Ok(()),
            }
        }
    }
}

/// Parts of a split keep the author and date of the original commit, as the rest of a rebase does.
pub fn keep_author(git: &Git, oid: &str, command: &mut Command) -> Result<()> {
    let text = git.text(&["show", "-s", "--format=%an%x00%ae%x00%aI", oid, "--"], false)?;
    if let [name, email, date] = text.trim_end().split('\0').collect::<Vec<_>>()[..]
        && !name.is_empty()
        && !email.is_empty()
    {
        command.args([format!("--author={name} <{email}>"), format!("--date={date}")]);
    }
    Ok(())
}

fn current(git: &Git, head: &str, branch: Option<&str>) -> Result<Status> {
    validate_oid(head)?;
    let status = git.status(false)?;
    if status.head != head || branch.is_some_and(|name| name != status.branch) {
        return Err(AppError::new(
            "stale",
            "The current branch or tip changed. Refresh and try again.",
        ));
    }
    Ok(status)
}

fn range(git: &Git, head: &str, start: &str) -> Result<(Vec<Commit>, Option<String>)> {
    validate_oid(start)?;
    let mut commits = git.log(&["--first-parent", head], 0, "", None)?;
    let index = commits.iter().position(|c| c.oid == start).ok_or_else(|| {
        AppError::new(
            "rebase",
            "Select one of the last 100 commits on the current branch’s first-parent history.",
        )
    })?;
    commits.truncate(index + 1);
    if commits.iter().any(|commit| commit.parents.len() > 1) {
        return Err(AppError::new(
            "rebase",
            "Select a linear range after the most recent merge commit.",
        ));
    }
    commits.reverse();
    let base = commits[0].parents.first().cloned();
    Ok((commits, base))
}

pub fn plan(git: &Git, head: &str, start: &str) -> Result<RebasePlan> {
    let status = current(git, head, None)?;
    if status.branch == "(detached)" {
        return Err(AppError::new(
            "branch",
            "Check out a local branch before rewriting history.",
        ));
    }
    let (commits, _) = range(git, head, start)?;
    let count = format!("--max-count={}", commits.len());
    let text = git.text(
        &["log", "--first-parent", "--format=%B", "-z", &count, head, "--"],
        false,
    )?;
    let messages = text
        .split_terminator('\0')
        .rev()
        .map(|msg| msg.trim_end_matches('\n').into())
        .collect::<Vec<_>>();
    if messages.len() != commits.len() {
        return Err(AppError::new(
            "rebase",
            "Git returned an incomplete commit message list.",
        ));
    }
    Ok(RebasePlan {
        head: head.into(),
        branch: status.branch,
        start: start.into(),
        commits,
        messages,
    })
}

fn valid_message(message: &str) -> bool {
    !message.trim().is_empty() && !message.contains('\0') && message.len() <= 1024 * 1024
}

struct EditDirectory(PathBuf);

impl Drop for EditDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn interactive(git: &Git, head: &str, branch: &str, start: &str, edits: &[RebaseEdit]) -> Result<()> {
    let status = current(git, head, Some(branch))?;
    if status.branch == "(detached)" {
        return Err(AppError::new(
            "branch",
            "Check out a local branch before rewriting history.",
        ));
    }
    require_clean(&status)?;
    let (commits, base) = range(git, head, start)?;
    let expected = commits.iter().map(|c| c.oid.as_str()).collect::<HashSet<_>>();
    let submitted = edits.iter().map(|edit| edit.oid.as_str()).collect::<HashSet<_>>();
    if edits.len() != commits.len() || expected != submitted {
        return Err(AppError::new(
            "rebase",
            "The plan must contain each commit in the selected range once.",
        ));
    }
    let Some(first) = edits.iter().find(|edit| edit.action != RebaseAction::Drop) else {
        return Err(AppError::new(
            "rebase",
            "Keep at least one commit. To remove them all, reset the branch to an earlier commit.",
        ));
    };
    if first.action.melds() {
        return Err(AppError::new(
            "rebase",
            "The first kept commit must use Pick, Reword or Split.",
        ));
    }
    if base.is_none() && first.action == RebaseAction::Split {
        return Err(AppError::new(
            "rebase",
            "The first commit of the repository cannot be split.",
        ));
    }
    if edits
        .iter()
        .any(|edit| edit.action == RebaseAction::Reword && !valid_message(&edit.message))
    {
        return Err(AppError::new(
            "message",
            "Each Reword needs a nonempty message up to 1 MiB.",
        ));
    }

    let (path, input) = git_path(git, &format!("vijigit-rebase-{}", Uuid::new_v4()))?;
    fs::create_dir(&path)?;
    let input_dir = EditDirectory(path);
    let messages = input_dir.0.join("messages");
    fs::create_dir(&messages)?;
    let mut todo = String::new();
    for edit in edits {
        let action = match edit.action {
            RebaseAction::Pick => "pick",
            RebaseAction::Reword => {
                fs::write(messages.join(&edit.oid), &edit.message)?;
                "reword"
            }
            RebaseAction::Squash => "squash",
            RebaseAction::Fixup => "fixup",
            RebaseAction::Split => {
                todo.push_str(&format!("label {SPLIT_LABEL}{0}\npick {0}\nbreak\n", edit.oid));
                continue;
            }
            RebaseAction::Drop => "drop",
        };
        todo.push_str(&format!("{action} {}\n", edit.oid));
    }
    fs::write(input_dir.0.join("todo"), todo)?;
    save_recovery_ref(git, "interactive-rebase", head)?;
    let (_, state) = git_path(git, "rebase-merge")?;
    let mut command = git.command(true);
    command
        .env("GIT_SEQUENCE_EDITOR", SEQUENCE_EDITOR)
        .env("GIT_EDITOR", MESSAGE_EDITOR)
        .env("VIJIGIT_REBASE_INPUT", input)
        .env("VIJIGIT_REBASE_STATE", state)
        .args([
            "rebase",
            "--interactive",
            "--no-autostash",
            "--no-update-refs",
            "--no-rebase-merges",
            "--no-autosquash",
            "--no-fork-point",
            "--keep-empty",
        ]);
    match &base {
        Some(oid) => {
            command.args(["--", oid]);
        }
        None => {
            command.arg("--root");
        }
    }
    run_integration_command(git, command)?;
    start_split(git)
}

pub fn amend(git: &Git, head: &str, branch: &str, message: &str) -> Result<()> {
    let status = current(git, head, Some(branch))?;
    if status.operation.is_some() || status.files.iter().any(|file| file.conflict) {
        return Err(AppError::new(
            "operation",
            "Finish the current operation before amending.",
        ));
    }
    if !valid_message(message) {
        return Err(AppError::new("message", "Enter a nonempty commit message up to 1 MiB."));
    }
    save_recovery_ref(git, "amend", head)?;
    git.run(
        &["commit", "--amend", "--cleanup=verbatim", "-F", "-"],
        true,
        Some(message.as_bytes()),
    )?;
    crate::undo::record_head(git, HeadChange::Amend, &status);
    Ok(())
}

pub fn apply_commit(
    git: &Git,
    kind: Integration,
    oid: &str,
    head: &str,
    branch: &str,
    mainline: Option<u32>,
) -> Result<()> {
    if !matches!(kind, Integration::CherryPick | Integration::Revert) {
        return Err(AppError::new("operation", "Select Cherry-pick or Revert for a commit."));
    }
    validate_oid(oid)?;
    require_clean(&current(git, head, Some(branch))?)?;
    let parents = git.text(&["rev-list", "--parents", "-n", "1", oid, "--"], false)?;
    let count = parents.split_whitespace().count().saturating_sub(1);
    let mut command = git.command(true);
    command.env("GIT_EDITOR", ":").args([kind.command(), "--no-edit"]);
    match mainline {
        Some(i) if count > 1 && i > 0 && i as usize <= count => {
            command.args(["--mainline", &i.to_string()]);
        }
        None if count <= 1 => {}
        _ => {
            return Err(AppError::new(
                "commit",
                "Select the mainline parent for this merge commit.",
            ));
        }
    }
    command.args(["--", oid]);
    run_integration_command(git, command)
}
