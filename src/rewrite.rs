use crate::{
    git::{Git, validate_oid},
    model::*,
    operations::{require_clean, run_integration_command, save_recovery_ref},
};
use std::{collections::HashSet, fs, path::PathBuf, process::Command};
use uuid::Uuid;

// Git appends the editor filename as an argument. Plans and commit messages are files,
// and their paths enter the fixed scripts through quoted environment variables.
const SEQUENCE_EDITOR: &str = r#"sh -c 'cp -R -- "$VIJIGIT_REBASE_INPUT/messages" "${1%/*}/vijigit-messages" && cat -- "$VIJIGIT_REBASE_INPUT/todo" > "$1"' --"#;
const MESSAGE_EDITOR: &str = r#"sh -c 'set -f; read -r action oid rest <<EOF
$(tail -n 1 -- "$VIJIGIT_REBASE_STATE/done")
EOF
case "$action" in reword|r) case "$oid" in ""|*[!a-fA-F0-9]*) exit 1;; esac; cat -- "$VIJIGIT_REBASE_STATE/vijigit-messages/$oid" > "$1";; esac' --"#;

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
    if matches!(edits[0].action, RebaseAction::Squash | RebaseAction::Fixup) {
        return Err(AppError::new("rebase", "The first commit must use Pick or Reword."));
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
    run_integration_command(git, command)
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
