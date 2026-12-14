//! Submodules, Git LFS, bisect, patches, and handing a file to an external diff or
//! merge tool. Everything here drives the ordinary `git` binary (and `git lfs`).
use crate::{
    git::{Git, hidden, validate_oid, validate_path},
    model::*,
};
use std::path::Path;

/// A file's bytes before and after a change; `None` where it does not exist.
pub type Versions = (Option<Vec<u8>>, Option<Vec<u8>>);

/// Network-facing submodule commands never fall back to the `ext::` transport.
const NO_EXT: [&str; 2] = ["-c", "protocol.ext.allow=never"];

// ── Submodules ───────────────────────────────────────────────────────

pub fn submodules(git: &Git) -> Result<Vec<Submodule>> {
    let listing = git.text(&["submodule", "status"], false)?;
    let urls = gitmodules(git, "url");
    let branches = gitmodules(git, "branch");
    let names = gitmodules(git, "path")
        .into_iter()
        .map(|(name, path)| (path, name))
        .collect::<std::collections::HashMap<_, _>>();
    Ok(listing
        .lines()
        .filter_map(parse_submodule)
        .map(|mut module| {
            if let Some(name) = names.get(&module.path) {
                module.name = name.clone();
                module.url = urls.get(name).cloned().unwrap_or_default();
                module.branch = branches.get(name).cloned().unwrap_or_default();
            }
            module
        })
        .collect())
}

/// `submodule.<name>.<key>` values from `.gitmodules`, keyed by submodule name.
fn gitmodules(git: &Git, key: &str) -> std::collections::HashMap<String, String> {
    let pattern = format!("^submodule\\..*\\.{key}$");
    let Ok(data) = git.run(
        &["config", "--file", ".gitmodules", "--null", "--get-regexp", &pattern],
        false,
        None,
    ) else {
        return Default::default();
    };
    data.split(|b| *b == 0)
        .filter_map(|entry| {
            let entry = String::from_utf8_lossy(entry);
            let (name, value) = entry.split_once('\n')?;
            let name = name.strip_prefix("submodule.")?.strip_suffix(&format!(".{key}"))?;
            Some((name.to_owned(), value.to_owned()))
        })
        .collect()
}

/// One line of `git submodule status`: a state character, the commit, the path, and
/// an optional `(describe)` suffix.
pub fn parse_submodule(line: &str) -> Option<Submodule> {
    let mut chars = line.chars();
    let state = match chars.next()? {
        ' ' => SubmoduleState::Current,
        '-' => SubmoduleState::Uninitialized,
        '+' => SubmoduleState::Modified,
        'U' => SubmoduleState::Conflict,
        _ => return None,
    };
    let rest = chars.as_str();
    let (oid, rest) = rest.split_once(' ')?;
    validate_oid(oid).ok()?;
    let (path, describe) = match rest.rfind(" (").filter(|_| rest.ends_with(')')) {
        Some(at) => (&rest[..at], rest[at + 2..rest.len() - 1].to_owned()),
        None => (rest, String::new()),
    };
    Some(Submodule {
        name: path.to_owned(),
        path: path.to_owned(),
        oid: oid.to_owned(),
        state,
        describe,
        url: String::new(),
        branch: String::new(),
    })
}

pub fn submodule_action(git: &Git, action: SubmoduleAction, paths: &[String]) -> Result<()> {
    for path in paths {
        validate_path(path)?;
    }
    let mut args: Vec<&str> = NO_EXT.to_vec();
    args.push("submodule");
    match action {
        SubmoduleAction::Init => args.push("init"),
        SubmoduleAction::Update { recursive } => {
            args.extend(["update", "--init", "--progress"]);
            if recursive {
                args.push("--recursive");
            }
        }
        SubmoduleAction::Sync { recursive } => {
            args.push("sync");
            if recursive {
                args.push("--recursive");
            }
        }
        SubmoduleAction::Deinit { force } => {
            if paths.is_empty() {
                return Err(AppError::new("submodule", "Select the submodules to deinitialize."));
            }
            args.push("deinit");
            if force {
                args.push("--force");
            }
        }
    }
    args.push("--");
    args.extend(paths.iter().map(String::as_str));
    git.run(&args, true, None)?;
    Ok(())
}

pub fn add_submodule(git: &Git, url: &str, path: &str) -> Result<()> {
    validate_path(path)?;
    if git.cwd.join(path).exists() {
        return Err(AppError::new(
            "submodule",
            "That path already exists in the working tree.",
        ));
    }
    let mut args: Vec<&str> = NO_EXT.to_vec();
    args.extend(["submodule", "add", "--progress", "--", url, path]);
    git.run(&args, true, None)?;
    Ok(())
}

// ── Git LFS ──────────────────────────────────────────────────────────

pub fn lfs(git: &Git) -> Result<LfsStatus> {
    let Ok(version) = git.text(&["lfs", "version"], false) else {
        return Ok(LfsStatus::default());
    };
    let installed = git
        .text(&["config", "--get", "filter.lfs.process"], false)
        .is_ok_and(|v| !v.trim().is_empty());
    let patterns = git
        .text(&["lfs", "track"], false)
        .map(|text| parse_lfs_patterns(&text))
        .unwrap_or_default();
    let files = git
        .text(&["lfs", "ls-files", "--long"], false)
        .map(|text| text.lines().filter_map(parse_lfs_file).collect())
        .unwrap_or_default();
    Ok(LfsStatus {
        available: true,
        version: version.trim().to_owned(),
        installed,
        patterns,
        files,
    })
}

/// Patterns from `git lfs track`, listed under "Listing tracked patterns" as
/// `    *.psd (.gitattributes)`; excluded patterns follow under their own heading.
pub fn parse_lfs_patterns(text: &str) -> Vec<LfsPattern> {
    let mut tracked = false;
    let mut patterns = Vec::new();
    for line in text.lines() {
        if !line.starts_with(char::is_whitespace) {
            tracked = line.starts_with("Listing tracked");
            continue;
        }
        let line = line.trim();
        if !tracked || line.is_empty() {
            continue;
        }
        let (pattern, source) = match line.rfind(" (").filter(|_| line.ends_with(')')) {
            Some(at) => (&line[..at], &line[at + 2..line.len() - 1]),
            None => (line, ""),
        };
        let lockable = pattern.ends_with(" [lockable]");
        patterns.push(LfsPattern {
            pattern: pattern.trim_end_matches(" [lockable]").to_owned(),
            source: source.to_owned(),
            lockable,
        });
    }
    patterns
}

/// `<oid> <*|-> <path>`: `*` means the object is downloaded, `-` that only the pointer is.
pub fn parse_lfs_file(line: &str) -> Option<LfsFile> {
    let (oid, rest) = line.split_once(' ')?;
    let (mark, path) = rest.split_once(' ')?;
    if oid.is_empty() || !oid.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some(LfsFile {
        oid: oid.to_owned(),
        downloaded: mark == "*",
        path: path.to_owned(),
    })
}

pub fn lfs_action(git: &Git, action: &LfsAction) -> Result<String> {
    let run = |args: &[&str]| git.text(args, true);
    let output = match action {
        LfsAction::Install => run(&["lfs", "install", "--local"])?,
        LfsAction::Track(pattern) | LfsAction::Untrack(pattern) => {
            let pattern = pattern.trim();
            if pattern.is_empty() || pattern.starts_with('-') || pattern.contains(['\0', '\n', '\r']) {
                return Err(AppError::new("lfs", "Enter a file pattern such as *.psd."));
            }
            let verb = if matches!(action, LfsAction::Track(_)) {
                "track"
            } else {
                "untrack"
            };
            run(&["lfs", verb, "--", pattern])?
        }
        LfsAction::Fetch => run(&["lfs", "fetch"])?,
        LfsAction::Pull => run(&["lfs", "pull"])?,
        LfsAction::Prune => run(&["lfs", "prune"])?,
    };
    Ok(output.trim().to_owned())
}

// ── Bisect ───────────────────────────────────────────────────────────

pub fn bisect(git: &Git) -> Result<BisectState> {
    let log_path = git.text(&["rev-parse", "--git-path", "BISECT_LOG"], false)?;
    if !git.cwd.join(log_path.trim()).is_file() {
        return Ok(BisectState::default());
    }
    let refs = git.text(
        &["for-each-ref", "--format=%(refname)%00%(objectname)", "refs/bisect/"],
        false,
    )?;
    let mut state = BisectState {
        active: true,
        ..Default::default()
    };
    for line in refs.lines() {
        let Some((name, oid)) = line.split_once('\0') else {
            continue;
        };
        match name.strip_prefix("refs/bisect/") {
            Some("bad") => state.bad = Some(oid.to_owned()),
            Some(other) if other.starts_with("good-") => state.good.push(oid.to_owned()),
            Some(other) if other.starts_with("skip-") => state.skipped.push(oid.to_owned()),
            _ => {}
        }
    }
    state.log = git.text(&["bisect", "log"], false).unwrap_or_default();
    state.first_bad = first_bad(&state.log);
    Ok(state)
}

/// The culprit recorded by `git bisect log` once the search has finished.
/// Newer Git versions quote the term: `# first 'bad' commit: [`.
fn first_bad(log: &str) -> Option<String> {
    log.lines()
        .filter_map(|line| {
            line.strip_prefix("# first bad commit: [")
                .or_else(|| line.strip_prefix("# first 'bad' commit: ["))?
                .split(']')
                .next()
        })
        .find(|oid| validate_oid(oid).is_ok())
        .map(str::to_owned)
}

pub fn bisect_action(git: &Git, action: &BisectAction) -> Result<String> {
    let output = match action {
        BisectAction::Start { bad, good } => {
            validate_oid(bad)?;
            if good.is_empty() {
                return Err(AppError::new("bisect", "Choose at least one good commit."));
            }
            for oid in good {
                validate_oid(oid)?;
            }
            let status = git.status(false)?;
            if status.operation.is_some() {
                return Err(AppError::new(
                    "operation",
                    "Finish the current operation before bisecting.",
                ));
            }
            let mut args = vec!["bisect", "start", bad.as_str()];
            args.extend(good.iter().map(String::as_str));
            args.push("--");
            git.text(&args, true)?
        }
        BisectAction::Mark { verdict, oid } => {
            let verb = match verdict {
                BisectVerdict::Good => "good",
                BisectVerdict::Bad => "bad",
                BisectVerdict::Skip => "skip",
            };
            let mut args = vec!["bisect", verb];
            if let Some(oid) = oid {
                validate_oid(oid)?;
                args.push(oid);
            }
            git.text(&args, true)?
        }
        BisectAction::Reset => git.text(&["bisect", "reset"], true)?,
    };
    Ok(output.trim().to_owned())
}

// ── Patches ──────────────────────────────────────────────────────────

const PATCH_LIMIT: u64 = 64 * 1024 * 1024;

fn validate_file(path: &str) -> Result<&Path> {
    let file = Path::new(path);
    if !file.is_absolute() || path.contains('\0') {
        return Err(AppError::new("patch", "Choose an absolute file path."));
    }
    Ok(file)
}

/// Write commits as mailbox patches: the `count` commits ending at `oid`.
pub fn format_patch(git: &Git, oid: &str, count: u32, directory: &str) -> Result<Vec<String>> {
    validate_oid(oid)?;
    let dir = validate_file(directory)?;
    if !dir.is_dir() {
        return Err(AppError::new("patch", "Choose an existing folder for the patch files."));
    }
    let count = format!("-{}", count.clamp(1, 1000));
    let listing = git.text(
        &["format-patch", "--output-directory", directory, &count, oid, "--"],
        false,
    )?;
    Ok(listing.lines().map(str::to_owned).filter(|l| !l.is_empty()).collect())
}

/// Save the staged or unstaged changes as one patch file.
pub fn diff_patch(git: &Git, staged: bool, file: &str) -> Result<usize> {
    let target = validate_file(file)?;
    let mut args = vec!["diff", "--binary", "--no-color", "--no-ext-diff"];
    if staged {
        args.push("--cached");
    }
    let data = git.run(&args, false, None)?;
    if data.is_empty() {
        return Err(AppError::new("patch", "There are no changes to save."));
    }
    std::fs::write(target, &data)?;
    Ok(data.len())
}

fn read_patch(file: &str) -> Result<&Path> {
    let path = validate_file(file)?;
    let meta = std::fs::metadata(path)?;
    if !meta.is_file() {
        return Err(AppError::new("patch", "Choose a patch file."));
    }
    if meta.len() > PATCH_LIMIT {
        return Err(AppError::new("patch", "Patches larger than 64 MiB are not supported."));
    }
    Ok(path)
}

/// What a patch changes, whether it applies, and whether it is a mailbox from
/// `git format-patch` (which `git am` turns back into commits).
pub fn preview_patch(git: &Git, file: &str) -> Result<PatchPreview> {
    let path = read_patch(file)?;
    let mut head = Vec::new();
    use std::io::Read;
    std::fs::File::open(path)?.take(4096).read_to_end(&mut head)?;
    let head = String::from_utf8_lossy(&head);
    let mailbox = head.starts_with("From ") && head.contains("\nSubject:");
    let stat = git.text(&["apply", "--stat", "--summary", "--", file], false)?;
    let check = git.text(&["apply", "--check", "--", file], false);
    Ok(PatchPreview {
        stat: stat.trim_end().to_owned(),
        applies: check.is_ok(),
        error: check.err().map(|e| e.message.trim().to_owned()),
        mailbox,
    })
}

pub fn apply_patch(git: &Git, file: &str, mode: PatchMode) -> Result<()> {
    read_patch(file)?;
    let status = git.status(false)?;
    if status.operation.is_some() {
        return Err(AppError::new(
            "operation",
            "Finish the current operation before applying a patch.",
        ));
    }
    let args: &[&str] = match mode {
        PatchMode::WorkingTree => &["apply", "--"],
        PatchMode::Index => &["apply", "--index", "--"],
        PatchMode::ThreeWay => &["apply", "--3way", "--"],
        PatchMode::Mailbox => &["am", "--3way", "--keep-cr", "--"],
    };
    let mut command = git.command(true);
    command.env("GIT_EDITOR", ":").args(args).arg(file);
    crate::operations::run_integration_command(git, command)
}

// ── File versions (image diffs) ──────────────────────────────────────

/// Largest file version read for an image comparison.
pub const VERSION_LIMIT: u64 = 16 * 1024 * 1024;

fn blob(git: &Git, spec: &str) -> Result<Option<Vec<u8>>> {
    let Ok(size) = git.text(&["cat-file", "-s", spec], false) else {
        return Ok(None);
    };
    if size.trim().parse::<u64>().unwrap_or(u64::MAX) > VERSION_LIMIT {
        return Err(AppError::new("tooLarge", "The file exceeds the 16 MiB preview limit."));
    }
    Ok(Some(git.run(&["cat-file", "blob", spec], false, None)?))
}

/// The version of `path` before and after a change: a commit against its first
/// parent (`oid`), the index against HEAD (`staged`), or the working copy against
/// the index.
pub fn file_versions(git: &Git, path: &str, staged: bool, oid: Option<&str>) -> Result<Versions> {
    validate_path(path)?;
    match oid {
        Some(oid) => {
            validate_oid(oid)?;
            Ok((
                blob(git, &format!("{oid}^:{path}"))?,
                blob(git, &format!("{oid}:{path}"))?,
            ))
        }
        None if staged => Ok((blob(git, &format!("HEAD:{path}"))?, blob(git, &format!(":{path}"))?)),
        None => {
            let old = match blob(git, &format!(":{path}"))? {
                Some(bytes) => Some(bytes),
                None => blob(git, &format!("HEAD:{path}"))?,
            };
            let file = git.cwd.join(path);
            let new = match std::fs::symlink_metadata(&file) {
                Ok(meta) if meta.is_file() => {
                    if meta.len() > VERSION_LIMIT {
                        return Err(AppError::new("tooLarge", "The file exceeds the 16 MiB preview limit."));
                    }
                    Some(crate::git::read_worktree_limited(
                        &git.cwd,
                        path,
                        VERSION_LIMIT as usize,
                    )?)
                }
                _ => None,
            };
            Ok((old, new))
        }
    }
}

// ── External tools ───────────────────────────────────────────────────

/// Launch the configured `diff.tool` or `merge.tool` for one file and return at once;
/// the repository refresh picks up whatever the tool changes.
pub fn external_tool(git: &Git, merge: bool, path: &str, staged: bool, oid: Option<&str>) -> Result<()> {
    validate_path(path)?;
    let (key, gui_key) = if merge {
        ("merge.tool", "merge.guitool")
    } else {
        ("diff.tool", "diff.guitool")
    };
    let configured = [gui_key, key].into_iter().any(|k| {
        git.text(&["config", "--get", k], false)
            .is_ok_and(|v| !v.trim().is_empty())
    });
    if !configured {
        return Err(AppError::new(
            "tool",
            format!(
                "Choose an external {} tool in Git settings first.",
                if merge { "merge" } else { "diff" }
            ),
        ));
    }
    let mut command = git.command(true);
    if merge {
        command.args(["-c", "mergetool.keepBackup=false", "mergetool", "--no-prompt", "--"]);
    } else {
        command.args(["difftool", "--no-prompt"]);
        match oid {
            Some(oid) => {
                validate_oid(oid)?;
                let parent = format!("{oid}^");
                if git.text(&["rev-parse", "--verify", "--quiet", &parent], false).is_ok() {
                    command.args([parent.as_str(), oid]);
                } else {
                    command.args(["--root", oid]);
                }
            }
            None if staged => {
                command.arg("--cached");
            }
            None => {}
        }
        command.arg("--");
    }
    command.arg(path);
    hidden(&mut command);
    command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| AppError::new("tool", format!("Could not start the external tool: {e}")))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_submodule_status_lines() {
        let oid = "a".repeat(40);
        let module = parse_submodule(&format!("+{oid} libs/core (v1.2-3-gabc)")).unwrap();
        assert_eq!(module.state, SubmoduleState::Modified);
        assert_eq!(module.path, "libs/core");
        assert_eq!(module.describe, "v1.2-3-gabc");
        let module = parse_submodule(&format!("-{oid} vendor/a b")).unwrap();
        assert_eq!(module.state, SubmoduleState::Uninitialized);
        assert_eq!(module.path, "vendor/a b");
        assert!(parse_submodule("garbage").is_none());
    }

    #[test]
    fn parses_lfs_listings() {
        let text = "Listing tracked patterns\n    *.psd (.gitattributes)\n    *.bin [lockable] (sub/.gitattributes)\nListing excluded patterns\n    *.txt (.gitattributes)\n";
        let patterns = parse_lfs_patterns(text);
        assert_eq!(patterns.len(), 2);
        assert_eq!(patterns[0].pattern, "*.psd");
        assert!(patterns[1].lockable);
        assert_eq!(patterns[1].source, "sub/.gitattributes");
        let file =
            parse_lfs_file("4d7a214614ab2935c943f9e0ff69d22eadbb8f32b1258daaa5e2ca24d17e2393 * art/logo big.psd")
                .unwrap();
        assert!(file.downloaded);
        assert_eq!(file.path, "art/logo big.psd");
        assert!(!parse_lfs_file("4d7a - x.bin").unwrap().downloaded);
    }

    #[test]
    fn finds_first_bad_commit_in_log() {
        let oid = "b".repeat(40);
        for label in ["first bad commit", "first 'bad' commit"] {
            let log = format!("git bisect start\n# {label}: [{oid}] Break things\n");
            assert_eq!(first_bad(&log), Some(oid.clone()));
        }
        assert_eq!(first_bad("git bisect start\n"), None);
    }
}
