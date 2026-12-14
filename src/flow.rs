//! Git Flow, built on ordinary merges, tags and branches. Settings live in the
//! `gitflow.*` keys the git-flow CLI reads, so either tool can be used on a repository.
//!
//! A finish is a list of idempotent steps saved in the Git directory before each one
//! runs. When a merge stops on conflicts, the user resolves and continues it like any
//! other merge, then resumes the finish from the step that paused.
use crate::{
    git::Git,
    model::*,
    operations::{require_no_operation, run_integration},
};
use std::fs;

const STATE: &str = "gitcrow-flow.json";

/// Where a `gitflow.*` key lives in [`FlowConfig`].
type Field = fn(&mut FlowConfig) -> &mut String;

const KEYS: [(&str, Field); 8] = [
    ("gitflow.branch.master", |c| &mut c.main),
    ("gitflow.branch.develop", |c| &mut c.develop),
    ("gitflow.prefix.feature", |c| &mut c.feature),
    ("gitflow.prefix.bugfix", |c| &mut c.bugfix),
    ("gitflow.prefix.release", |c| &mut c.release),
    ("gitflow.prefix.hotfix", |c| &mut c.hotfix),
    ("gitflow.prefix.support", |c| &mut c.support),
    ("gitflow.prefix.versiontag", |c| &mut c.version_tag),
];

/// The configured flow, if both of its long-lived branches are named.
pub fn config(git: &Git) -> Result<Option<FlowConfig>> {
    // Exit status 1 means no matching keys.
    let Ok(text) = git.text(&["config", "--null", "--get-regexp", r"^gitflow\."], false) else {
        return Ok(None);
    };
    let mut values = std::collections::HashMap::new();
    for entry in text.split_terminator('\0') {
        let (key, value) = entry.split_once('\n').unwrap_or((entry, ""));
        values.insert(key.to_ascii_lowercase(), value.to_owned());
    }
    if !values.contains_key("gitflow.branch.master") || !values.contains_key("gitflow.branch.develop") {
        return Ok(None);
    }
    let mut config = FlowConfig::default();
    for (key, field) in KEYS {
        if let Some(value) = values.get(key) {
            *field(&mut config) = value.clone();
        }
    }
    Ok(Some(config))
}

pub fn status(git: &Git) -> Result<FlowStatus> {
    Ok(FlowStatus {
        config: config(git)?,
        // An unreadable state still shows as paused so it can be abandoned.
        pending: load(git).unwrap_or_else(|_| {
            Some(FlowProgress {
                kind: FlowKind::Feature,
                name: String::new(),
                branch: "(unreadable state)".into(),
                steps: Vec::new(),
                next: 0,
            })
        }),
    })
}

fn require_config(git: &Git) -> Result<FlowConfig> {
    config(git)?.ok_or_else(|| AppError::new("flow", "Initialize Git Flow for this repository first."))
}

fn branch_exists(git: &Git, name: &str) -> bool {
    git.run(
        &["show-ref", "--verify", "--quiet", "--", &format!("refs/heads/{name}")],
        false,
        None,
    )
    .is_ok()
}

fn validate(git: &Git, config: &FlowConfig) -> Result<()> {
    let invalid = |what: &str| AppError::new("flow", format!("Enter a valid {what}."));
    for (name, what) in [(&config.main, "main branch"), (&config.develop, "develop branch")] {
        if name.is_empty() || name.starts_with('-') {
            return Err(invalid(what));
        }
        git.run(&["check-ref-format", "--branch", name], false, None)
            .map_err(|_| invalid(what))?;
    }
    if config.main == config.develop {
        return Err(AppError::new("flow", "Main and develop must be different branches."));
    }
    let prefixes = [
        (&config.feature, "feature prefix"),
        (&config.bugfix, "bugfix prefix"),
        (&config.release, "release prefix"),
        (&config.hotfix, "hotfix prefix"),
        (&config.support, "support prefix"),
    ];
    for (prefix, what) in prefixes {
        if prefix.is_empty() || prefix.starts_with('-') {
            return Err(invalid(what));
        }
        git.run(&["check-ref-format", "--branch", &format!("{prefix}name")], false, None)
            .map_err(|_| invalid(what))?;
    }
    for (i, (a, _)) in prefixes.iter().enumerate() {
        if prefixes[i + 1..].iter().any(|(b, _)| a == b) {
            return Err(AppError::new("flow", "Each branch type needs its own prefix."));
        }
    }
    if config.version_tag.starts_with('-') || config.version_tag.contains(char::is_whitespace) {
        return Err(invalid("version tag prefix"));
    }
    git.run(
        &["check-ref-format", &format!("refs/tags/{}1.0", config.version_tag)],
        false,
        None,
    )
    .map_err(|_| invalid("version tag prefix"))?;
    Ok(())
}

pub fn init(git: &Git, config: &FlowConfig) -> Result<()> {
    validate(git, config)?;
    if !branch_exists(git, &config.main) {
        return Err(AppError::new(
            "flow",
            format!(
                "The main branch {} does not exist. Create the first commit on it first.",
                config.main
            ),
        ));
    }
    if !branch_exists(git, &config.develop) {
        git.run(
            &["branch", "--no-track", "--", &config.develop, &config.main],
            true,
            None,
        )?;
    }
    for (key, field) in KEYS {
        let value = field(&mut config.clone()).clone();
        git.run(&["config", "--local", key, &value], true, None)?;
    }
    Ok(())
}

fn full_name(config: &FlowConfig, kind: FlowKind, name: &str) -> String {
    format!("{}{name}", config.prefix(kind))
}

pub fn start(git: &Git, kind: FlowKind, name: &str, base: &str) -> Result<()> {
    let config = require_config(git)?;
    let name = name.trim();
    if name.is_empty() || name.starts_with('-') {
        return Err(AppError::new("flow", format!("Enter a {} name.", kind.name())));
    }
    let branch = full_name(&config, kind, name);
    git.run(&["check-ref-format", "--branch", &branch], false, None)
        .map_err(|_| AppError::new("flow", format!("“{branch}” is not a valid branch name.")))?;
    if branch_exists(git, &branch) {
        return Err(AppError::new("flow", format!("The branch {branch} already exists.")));
    }
    if kind.tags() {
        let prefix = format!("refs/heads/{}", config.prefix(kind));
        let existing = git.text(&["for-each-ref", "--format=%(refname:short)", &prefix], false)?;
        if let Some(other) = existing.lines().next() {
            return Err(AppError::new(
                "flow",
                format!("Finish {other} before starting another {}.", kind.name()),
            ));
        }
        let tag = format!("refs/tags/{}{name}", config.version_tag);
        if git
            .run(&["show-ref", "--verify", "--quiet", "--", &tag], false, None)
            .is_ok()
        {
            return Err(AppError::new(
                "flow",
                format!("The tag {}{name} already exists.", config.version_tag),
            ));
        }
    }
    let start = if !base.is_empty() {
        crate::git::validate_oid(base)?;
        base.to_owned()
    } else if kind == FlowKind::Support {
        return Err(AppError::new(
            "flow",
            "Select the commit or tag a support branch starts from.",
        ));
    } else {
        let from = if kind == FlowKind::Hotfix {
            &config.main
        } else {
            &config.develop
        };
        if !branch_exists(git, from) {
            return Err(AppError::new("flow", format!("The branch {from} does not exist.")));
        }
        format!("refs/heads/{from}")
    };
    git.run(&["switch", "--no-track", "-c", &branch, &start], true, None)?;
    Ok(())
}

fn plan(
    git: &Git,
    config: &FlowConfig,
    kind: FlowKind,
    name: &str,
    options: &FlowFinishOptions,
) -> Result<FlowProgress> {
    if !kind.finishes() {
        return Err(AppError::new("flow", "Support branches stay open and have no finish."));
    }
    let branch = full_name(config, kind, name);
    for required in [&branch, &config.main, &config.develop] {
        if !branch_exists(git, required) {
            return Err(AppError::new("flow", format!("The branch {required} does not exist.")));
        }
    }
    let source = format!("refs/heads/{branch}");
    let merge = |into: &str, source: &str, label: &str| FlowStep::Merge {
        source: source.into(),
        message: format!("Merge {label} into {into}"),
    };
    let mut steps = Vec::new();
    let mut pushed = Vec::new();
    if kind.tags() {
        let tag = format!("{}{name}", config.version_tag);
        if tag.is_empty()
            || git
                .run(&["check-ref-format", &format!("refs/tags/{tag}")], false, None)
                .is_err()
        {
            return Err(AppError::new("flow", "The version tag name is not valid."));
        }
        let message = if options.tag_message.trim().is_empty() {
            format!("{} {name}", kind.title())
        } else {
            options.tag_message.trim().to_owned()
        };
        let label = format!("{} branch '{branch}'", kind.name());
        steps.push(FlowStep::Checkout {
            branch: config.main.clone(),
        });
        steps.push(merge(&config.main, &source, &label));
        steps.push(FlowStep::Tag {
            name: tag.clone(),
            message,
        });
        steps.push(FlowStep::Checkout {
            branch: config.develop.clone(),
        });
        steps.push(merge(
            &config.develop,
            &format!("refs/tags/{tag}"),
            &format!("tag '{tag}'"),
        ));
        pushed.extend([
            format!("refs/heads/{}", config.main),
            format!("refs/heads/{}", config.develop),
            format!("refs/tags/{tag}"),
        ]);
    } else {
        steps.push(FlowStep::Checkout {
            branch: config.develop.clone(),
        });
        steps.push(merge(&config.develop, &source, &format!("branch '{branch}'")));
        pushed.push(format!("refs/heads/{}", config.develop));
    }
    if !options.keep_branch {
        steps.push(FlowStep::Delete { branch: branch.clone() });
    }
    if let Some(remote) = options.push_remote.as_ref().filter(|r| !r.is_empty()) {
        if !git.text(&["remote"], false)?.lines().any(|r| r == remote) {
            return Err(AppError::new("remote", "Select a configured remote."));
        }
        steps.push(FlowStep::Push {
            remote: remote.clone(),
            refs: pushed,
        });
    }
    Ok(FlowProgress {
        kind,
        name: name.into(),
        branch,
        steps,
        next: 0,
    })
}

pub fn finish(git: &Git, kind: FlowKind, name: &str, options: &FlowFinishOptions) -> Result<()> {
    let config = require_config(git)?;
    if load(git)?.is_some() {
        return Err(AppError::new(
            "flow",
            "Another Git Flow finish is paused. Continue or abandon it first.",
        ));
    }
    let status = git.status(false)?;
    require_no_operation(&status)?;
    if status.files.iter().any(|f| f.index != "?") {
        return Err(AppError::new(
            "dirty",
            "Commit or stash local changes before finishing.",
        ));
    }
    let progress = plan(git, &config, kind, name.trim(), options)?;
    run(git, progress)
}

pub fn resume(git: &Git, abandon: bool) -> Result<()> {
    if abandon {
        // Also clears a state file that can no longer be read.
        return clear(git);
    }
    let Some(progress) = load(git)? else {
        return Err(AppError::new("flow", "There is no paused Git Flow finish."));
    };
    let status = git.status(false)?;
    if status.operation.is_some() || status.files.iter().any(|f| f.conflict) {
        return Err(AppError::new(
            "operation",
            "Resolve the conflicts and continue the merge, then resume the finish.",
        ));
    }
    if status.files.iter().any(|f| f.index != "?") {
        return Err(AppError::new("dirty", "Commit or stash local changes before resuming."));
    }
    run(git, progress)
}

fn run(git: &Git, mut progress: FlowProgress) -> Result<()> {
    while let Some(step) = progress.steps.get(progress.next).cloned() {
        save(git, &progress)?;
        run_step(git, &step)?;
        progress.next += 1;
    }
    clear(git)
}

fn run_step(git: &Git, step: &FlowStep) -> Result<()> {
    match step {
        FlowStep::Checkout { branch } => {
            if git.status(false)?.branch != *branch {
                git.run(&["switch", "--no-guess", "--", branch], true, None)?;
            }
        }
        FlowStep::Merge { source, message } => {
            let source_oid = git.text(
                &[
                    "rev-parse",
                    "--verify",
                    "--end-of-options",
                    &format!("{source}^{{commit}}"),
                ],
                false,
            )?;
            // Already merged, for example by a continued merge before resuming.
            let merged = git
                .run(&["merge-base", "--is-ancestor", source_oid.trim(), "HEAD"], false, None)
                .is_ok();
            if !merged {
                run_integration(
                    git,
                    &[
                        "merge",
                        "--no-ff",
                        "--no-autostash",
                        "-m",
                        message,
                        "--",
                        source_oid.trim(),
                    ],
                )?;
            }
        }
        FlowStep::Tag { name, message } => {
            let tag = format!("refs/tags/{name}");
            let existing = git.text(
                &["rev-parse", "--verify", "--quiet", &format!("{tag}^{{commit}}")],
                false,
            );
            let head = git.text(&["rev-parse", "HEAD"], false)?;
            match existing {
                Ok(oid) if oid.trim() == head.trim() => {}
                Ok(_) => {
                    return Err(AppError::new(
                        "flow",
                        format!("The tag {name} already exists on another commit."),
                    ));
                }
                Err(_) => {
                    git.run(&["tag", "-a", "-m", message, "--", name], true, None)?;
                }
            }
        }
        FlowStep::Delete { branch } => {
            if branch_exists(git, branch) {
                git.run(&["branch", "-d", "--", branch], true, None)?;
            }
        }
        FlowStep::Push { remote, refs } => {
            let config = format!("remote.{remote}.mirror=false");
            let mut args = vec![
                "-c".to_owned(),
                config,
                "push".into(),
                "--progress".into(),
                "--no-follow-tags".into(),
                "--recurse-submodules=no".into(),
                "--".into(),
                remote.clone(),
            ];
            args.extend(refs.iter().map(|r| format!("{r}:{r}")));
            git.run(&args.iter().map(String::as_str).collect::<Vec<_>>(), true, None)?;
        }
    }
    Ok(())
}

fn state_path(git: &Git) -> Result<std::path::PathBuf> {
    let path = git.text(&["rev-parse", "--git-path", STATE], false)?;
    Ok(git.cwd.join(path.trim_end_matches(['\r', '\n'])))
}

fn load(git: &Git) -> Result<Option<FlowProgress>> {
    let path = state_path(git)?;
    match fs::symlink_metadata(&path) {
        Ok(meta) if meta.is_file() && meta.len() <= 64 * 1024 => {}
        Ok(_) => return Err(AppError::new("flow", "The saved Git Flow state is not a regular file.")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    }
    let text = fs::read(path)?;
    serde_json::from_slice(&text).map(Some).map_err(|_| {
        AppError::new(
            "flow",
            "The saved Git Flow state is unreadable. Abandon it to continue.",
        )
    })
}

fn save(git: &Git, progress: &FlowProgress) -> Result<()> {
    let json = serde_json::to_vec(progress).map_err(|e| AppError::new("flow", e.to_string()))?;
    fs::write(state_path(git)?, json)?;
    Ok(())
}

fn clear(git: &Git) -> Result<()> {
    match fs::remove_file(state_path(git)?) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}
