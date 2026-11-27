use crate::{
    git::{Git, validate_oid, validate_path},
    model::{AppError, BlameLine, ChangedFile, Comparison, Result},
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

pub fn blame(git: &Git, oid: &str, path: &str) -> Result<Vec<BlameLine>> {
    validate_oid(oid)?;
    validate_path(path)?;
    let object = format!("{oid}:{path}");
    let size = git.text(&["cat-file", "-s", &object], false)?;
    let too_large = size.trim().parse::<usize>().unwrap_or(usize::MAX) > 1024 * 1024;
    if too_large {
        return Err(AppError::new("blame", "Blame supports text files up to 1 MiB."));
    }
    let source = git.run(&["cat-file", "blob", &object], false, None)?;
    if source.contains(&0) || std::str::from_utf8(&source).is_err() {
        return Err(AppError::new("blame", "Blame requires a UTF-8 text file."));
    }
    let text = git.text(&["blame", "--no-textconv", "--porcelain", oid, "--", path], false)?;
    let mut authors = HashMap::new();
    let mut commit = "";
    let mut result = Vec::new();
    for line in text.split_terminator('\n') {
        if let Some(content) = line.strip_prefix('\t') {
            result.push(BlameLine {
                oid: commit.into(),
                author: authors.get(commit).copied().unwrap_or("").into(),
                text: content.trim_end_matches('\r').into(),
            });
        } else if let Some(author) = line.strip_prefix("author ") {
            authors.insert(commit, author);
        } else if let Some((oid, numbers)) = line.split_once(' ')
            && validate_oid(oid).is_ok()
            && numbers.starts_with(|c: char| c.is_ascii_digit())
        {
            commit = oid;
        }
    }
    Ok(result)
}
