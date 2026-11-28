use crate::{
    git::{COMMIT_FORMAT, Git, commit_fields, read_worktree, validate_oid, validate_path},
    model::{AppError, BlameLine, BlameOptions, ChangedFile, Comparison, FileRevision, LineRevision, Result},
};
use std::collections::HashMap;

pub fn changed_files(git: &Git, revisions: &[&str]) -> Result<Vec<ChangedFile>> {
    let tree = |format| {
        let mut args = vec![
            "diff-tree",
            "--root",
            "--no-commit-id",
            "--no-renames",
            "--no-ext-diff",
            "--no-textconv",
            format,
            "-r",
            "-z",
        ];
        args.extend_from_slice(revisions);
        args.push("--");
        git.run(&args, false, None)
    };
    let data = tree("--name-status")?;
    let fields = data.split(|b| *b == 0).collect::<Vec<_>>();
    let (pairs, _) = fields.as_chunks::<2>();
    let mut changes = pairs
        .iter()
        .map(|[status, path]| ChangedFile {
            status: String::from_utf8_lossy(status).into_owned(),
            path: String::from_utf8_lossy(path).into_owned(),
            additions: None,
            deletions: None,
        })
        .collect::<Vec<_>>();
    let index = changes
        .iter()
        .enumerate()
        .map(|(i, c)| (c.path.clone(), i))
        .collect::<HashMap<_, _>>();
    for row in tree("--numstat")?.split(|b| *b == 0) {
        let row = String::from_utf8_lossy(row);
        let mut parts = row.splitn(3, '\t');
        let (Some(add), Some(del), Some(path)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        if let Some(&i) = index.get(path) {
            changes[i].additions = add.parse().ok();
            changes[i].deletions = del.parse().ok();
        }
    }
    Ok(changes)
}

pub fn compare(git: &Git, base: &str, target: &str) -> Result<Comparison> {
    validate_oid(base)?;
    validate_oid(target)?;
    let counts = git.text(
        &[
            "rev-list",
            "--left-right",
            "--count",
            &format!("{base}...{target}"),
            "--",
        ],
        false,
    )?;
    let mut counts = counts.split_whitespace().filter_map(|n| n.parse().ok());
    let base_count = counts.next().unwrap_or(0);
    let target_count = counts.next().unwrap_or(0);
    Ok(Comparison {
        base_count,
        target_count,
        base_only: git.log(&[&format!("{target}..{base}")], 0, "", None)?,
        target_only: git.log(&[&format!("{base}..{target}")], 0, "", None)?,
        files: changed_files(git, &[base, target])?,
    })
}

/// Blame `path` at `oid`, or the working copy when `oid` is empty.
pub fn blame(git: &Git, oid: &str, path: &str, options: BlameOptions) -> Result<Vec<BlameLine>> {
    validate_path(path)?;
    let source = if oid.is_empty() {
        read_worktree(&git.cwd, path)?
    } else {
        validate_oid(oid)?;
        let object = format!("{oid}:{path}");
        let size = git.text(&["cat-file", "-s", &object], false)?;
        if size.trim().parse::<usize>().unwrap_or(usize::MAX) > 1024 * 1024 {
            return Err(AppError::new("blame", "Blame supports text files up to 1 MiB."));
        }
        git.run(&["cat-file", "blob", &object], false, None)?
    };
    if source.len() > 1024 * 1024 {
        return Err(AppError::new("blame", "Blame supports text files up to 1 MiB."));
    }
    if source.contains(&0) || std::str::from_utf8(&source).is_err() {
        return Err(AppError::new("blame", "Blame requires a UTF-8 text file."));
    }
    let mut args = vec!["blame", "--no-textconv", "--porcelain"];
    if options.ignore_whitespace {
        args.push("-w");
    }
    if options.moves {
        args.push("-M");
    }
    if options.copies {
        args.push("-C");
    }
    if !oid.is_empty() {
        args.push(oid);
    }
    args.extend(["--", path]);
    // Blaming the working copy reads the file through Git's clean filters; callers require trust.
    let text = git.text(&args, oid.is_empty())?;
    Ok(parse_blame(&text))
}

fn parse_blame(text: &str) -> Vec<BlameLine> {
    let mut authors = HashMap::new();
    let mut previous: HashMap<&str, (String, String)> = HashMap::new();
    let mut commit = "";
    let mut result = Vec::new();
    for line in text.split_terminator('\n') {
        if let Some(content) = line.strip_prefix('\t') {
            result.push(BlameLine {
                oid: commit.into(),
                author: authors.get(commit).copied().unwrap_or("").into(),
                text: content.trim_end_matches('\r').into(),
                previous: previous.get(commit).cloned(),
            });
        } else if let Some(author) = line.strip_prefix("author ") {
            authors.insert(commit, author);
        } else if let Some(rest) = line.strip_prefix("previous ")
            && let Some((oid, path)) = rest.split_once(' ')
            && validate_oid(oid).is_ok()
        {
            previous.insert(commit, (oid.into(), path.into()));
        } else if let Some((oid, numbers)) = line.split_once(' ')
            && validate_oid(oid).is_ok()
            && numbers.starts_with(|c: char| c.is_ascii_digit())
        {
            commit = oid;
        }
    }
    result
}

/// Commits that changed `path` up to `oid`, following renames, with the path at each commit.
pub fn file_history(git: &Git, oid: &str, path: &str, skip: u32) -> Result<Vec<FileRevision>> {
    validate_oid(oid)?;
    validate_path(path)?;
    let skip = format!("--skip={skip}");
    let format = format!("--format=%x01{COMMIT_FORMAT}");
    let bytes = git.run(
        &[
            "log",
            "--follow",
            "--topo-order",
            "-100",
            &skip,
            &format,
            "-z",
            "--name-status",
            oid,
            "--",
            path,
        ],
        false,
        None,
    )?;
    let mut revisions = Vec::new();
    for record in bytes.split(|b| *b == 1).filter(|r| !r.is_empty()) {
        let fields = record.split(|b| *b == 0).collect::<Vec<_>>();
        let Some(commit) = commit_fields(&fields) else {
            continue;
        };
        // After the commit fields: status, then one path (two for a rename or copy).
        let names = fields[7..]
            .iter()
            .map(|f| String::from_utf8_lossy(f).trim().to_owned())
            .filter(|f| !f.is_empty())
            .collect::<Vec<_>>();
        let status = names.first().cloned().unwrap_or_default();
        let file = names
            .last()
            .filter(|_| names.len() > 1)
            .cloned()
            .unwrap_or_else(|| path.into());
        revisions.push(FileRevision {
            commit,
            path: file,
            status: status.chars().next().map(String::from).unwrap_or_default(),
        });
    }
    Ok(revisions)
}

/// The commits that changed lines `start..=end` of `path` as of `oid`, newest first,
/// each with the diff of that range (`git log -L`).
pub fn line_history(git: &Git, oid: &str, path: &str, start: u32, end: u32) -> Result<Vec<LineRevision>> {
    validate_oid(oid)?;
    validate_path(path)?;
    if start == 0 || end < start {
        return Err(AppError::new("lines", "Select a line range to follow."));
    }
    let range = format!("-L{start},{end}:{path}");
    let format = format!("--format=%x01{COMMIT_FORMAT}");
    let bytes = git.run(
        &[
            "log",
            "--topo-order",
            "--max-count=100",
            "--no-ext-diff",
            "--no-textconv",
            "--no-color",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            &format,
            &range,
            oid,
            "--",
        ],
        false,
        None,
    )?;
    let mut revisions = Vec::new();
    for record in bytes.split(|b| *b == 1).filter(|r| !r.is_empty()) {
        let mut fields = record.splitn(8, |b| *b == 0);
        let head = fields.by_ref().take(7).collect::<Vec<_>>();
        let Some(commit) = commit_fields(&head) else {
            continue;
        };
        let diff = String::from_utf8_lossy(fields.next().unwrap_or_default())
            .trim_start_matches('\n')
            .to_owned();
        revisions.push(LineRevision { commit, diff });
    }
    Ok(revisions)
}

/// Replace the index and working copy of `path` with its version at `oid`.
pub fn restore_file(git: &Git, oid: &str, path: &str, discard_changes: bool) -> Result<()> {
    validate_oid(oid)?;
    validate_path(path)?;
    if git
        .run(&["cat-file", "-e", &format!("{oid}:{path}")], false, None)
        .is_err()
    {
        return Err(AppError::new(
            "restore",
            "This file does not exist at the selected commit.",
        ));
    }
    let status = git.status(false)?;
    if status.files.iter().any(|f| f.conflict && f.path == path) {
        return Err(AppError::new("conflict", "Resolve the conflict in this file first."));
    }
    let dirty = status
        .files
        .iter()
        .any(|f| f.index != "?" && (f.path == path || f.old_path.as_deref() == Some(path)));
    if dirty && !discard_changes {
        return Err(AppError::new(
            "dirty",
            "This file has uncommitted changes. Confirm that they may be replaced.",
        ));
    }
    let source = format!("--source={oid}");
    git.run(
        &[
            "restore",
            &source,
            "--staged",
            "--worktree",
            "--no-recurse-submodules",
            "--",
            path,
        ],
        true,
        None,
    )?;
    Ok(())
}
