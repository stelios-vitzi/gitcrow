use crate::model::*;
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

pub type Progress = Arc<dyn Fn(String) + Send + Sync>;
#[derive(Clone)]
pub struct Git {
    pub executable: String,
    pub cwd: PathBuf,
    pub cancelled: Arc<AtomicBool>,
    pub progress: Progress,
    pub prompt: Option<crate::askpass::Prompt>,
    pub https_hosts: Vec<String>,
    pub ssh_keys: std::collections::BTreeMap<String, String>,
}
pub fn hidden(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}
pub fn redact(text: &str) -> String {
    // Git diagnostics may contain remote URLs with embedded credentials.
    text.split_whitespace()
        .map(|word| {
            if let Some(scheme) = word.find("://")
                && let Some(at) = word[scheme + 3..].find('@')
            {
                return format!("{}[redacted]@{}", &word[..scheme + 3], &word[scheme + 3 + at + 1..]);
            }
            word.to_owned()
        })
        .collect::<Vec<_>>()
        .join(" ")
}
impl Git {
    pub fn new(executable: String, cwd: PathBuf) -> Self {
        Self {
            executable,
            cwd,
            cancelled: Arc::new(AtomicBool::new(false)),
            progress: Arc::new(|_| {}),
            prompt: None,
            https_hosts: Vec::new(),
            ssh_keys: Default::default(),
        }
    }
    pub fn command(&self, trusted: bool) -> Command {
        let mut c = Command::new(&self.executable);
        hidden(&mut c);
        c.current_dir(&self.cwd)
            .args(["--no-pager", "--literal-pathspecs"])
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_PAGER", "cat")
            .env("LC_ALL", "C");
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            c.process_group(0);
        }
        if !trusted {
            c.args([
                "-c",
                "core.fsmonitor=false",
                "-c",
                "log.showSignature=false",
                "-c",
                "status.submoduleSummary=false",
                "-c",
                "core.hooksPath=/dev/null",
                "-c",
                "core.untrackedCache=false",
                "-c",
                "diff.external=",
                "-c",
                "core.pager=cat",
            ])
            .env("GIT_OPTIONAL_LOCKS", "0")
            .env("GIT_NO_LAZY_FETCH", "1");
        }
        c
    }
    pub fn run(&self, args: &[&str], trusted: bool, input: Option<&[u8]>) -> Result<Vec<u8>> {
        self.run_with_prompt(args, trusted, input, true)
    }
    pub(crate) fn fetch(&self, remote: &str, automatic: bool) -> Result<()> {
        self.run_with_prompt(
            &[
                "fetch",
                "--progress",
                "--prune",
                "--no-prune-tags",
                "--no-recurse-submodules",
                "--",
                remote,
            ],
            true,
            None,
            !automatic,
        )?;
        Ok(())
    }
    fn run_with_prompt(
        &self,
        args: &[&str],
        trusted: bool,
        input: Option<&[u8]>,
        interactive: bool,
    ) -> Result<Vec<u8>> {
        let mut command = self.command(trusted);
        let mut invocation = args;
        while invocation.first() == Some(&"-c") && invocation.len() > 2 {
            invocation = &invocation[2..];
        }
        let network = trusted
            && match invocation.first() {
                Some(&("fetch" | "pull" | "push" | "clone")) => true,
                Some(&"submodule") => matches!(invocation.get(1), Some(&("update" | "add"))),
                Some(&"lfs") => matches!(invocation.get(1), Some(&("fetch" | "pull" | "push"))),
                _ => false,
            };
        if network {
            self.configure_credentials(&mut command)?;
            if !interactive {
                command
                    .args(["-c", "credential.interactive=false", "-c", "core.askPass="])
                    .env("GCM_INTERACTIVE", "Never")
                    .env_remove("GIT_ASKPASS")
                    .env_remove("SSH_ASKPASS")
                    .env("SSH_ASKPASS_REQUIRE", "never");
            }
            if let Some(key) = crate::ssh::transport_key(self, invocation) {
                let key = crate::credentials::shell_quote(key);
                let batch = if interactive { "" } else { " -o BatchMode=yes" };
                command.env("GIT_SSH_COMMAND", format!("ssh -i {key} -o IdentitiesOnly=yes{batch}"));
                command.env("GIT_SSH_VARIANT", "ssh");
            } else if !interactive
                && ["GIT_SSH_COMMAND", "GIT_SSH", "GIT_SSH_VARIANT"]
                    .iter()
                    .all(|name| std::env::var_os(name).is_none())
                && self.text(&["config", "--get", "core.sshCommand"], false).is_err()
                && self.text(&["config", "--get", "ssh.variant"], false).is_err()
            {
                command.env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes");
            }
        }
        command.args(args);
        let _bridge = if network
            && interactive
            && let Some(prompt) = &self.prompt
        {
            let bridge = crate::askpass::Bridge::start(prompt.clone(), self.cancelled.clone())?;
            bridge.configure(&mut command)?;
            Some(bridge)
        } else {
            None
        };
        self.run_command(command, input)
    }
    fn configure_credentials(&self, command: &mut Command) -> Result<()> {
        if self.https_hosts.is_empty() {
            return Ok(());
        }
        let exe = std::env::current_exe()?.to_string_lossy().replace('\\', "/");
        let helper = format!("!{} --gitcrow-credential", crate::credentials::shell_quote(&exe));
        for host in &self.https_hosts {
            let host = crate::credentials::https_host(host)?;
            let config = format!("credential.https://{host}.helper");
            // Clear other helpers for this host so Git never asks them to persist our token.
            command.args(["-c", &format!("{config}="), "-c", &format!("{config}={helper}")]);
        }
        Ok(())
    }
    pub fn run_command(&self, mut command: Command, input: Option<&[u8]>) -> Result<Vec<u8>> {
        if self.cancelled.load(Ordering::Relaxed) {
            return Err(AppError::new("cancelled", "Operation cancelled."));
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| {
                AppError::new(
                    "gitUnavailable",
                    format!("Cannot start Git: {e}. Set the Git executable in Settings."),
                )
            })?;
        let stdout = child.stdout.take().unwrap();
        let stderr = child.stderr.take().unwrap();
        let out = thread::spawn(move || read_bounded(stdout, 32 * 1024 * 1024));
        let progress = self.progress.clone();
        let err = thread::spawn(move || {
            let mut reader = stderr;
            let mut result = Vec::new();
            let mut buffer = [0; 2048];
            while let Ok(n) = reader.read(&mut buffer) {
                if n == 0 {
                    break;
                }
                progress(redact(&String::from_utf8_lossy(&buffer[..n])));
                if result.len() < 128 * 1024 {
                    result.extend_from_slice(&buffer[..n]);
                }
            }
            result
        });
        let mut stdin = child.stdin.take().unwrap();
        let bytes = input.unwrap_or_default().to_vec();
        let writer = thread::spawn(move || {
            let _ = stdin.write_all(&bytes);
        });
        let status = loop {
            if self.cancelled.load(Ordering::Relaxed) {
                #[cfg(windows)]
                {
                    let mut killer = Command::new("taskkill.exe");
                    hidden(&mut killer);
                    let _ = killer
                        .args(["/PID", &child.id().to_string(), "/T", "/F"])
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .status();
                }
                #[cfg(unix)]
                {
                    let _ = Command::new("kill")
                        .args(["-TERM", "--", &format!("-{}", child.id())])
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .status();
                }
                let _ = child.kill();
            }
            if let Some(s) = child.try_wait()? {
                break s;
            }
            thread::sleep(Duration::from_millis(30));
        };
        let _ = writer.join();
        let output = out
            .join()
            .map_err(|_| AppError::new("git", "Git output reader stopped."))??;
        let errors = err.join().unwrap_or_default();
        if self.cancelled.load(Ordering::Relaxed) {
            return Err(AppError::new(
                "cancelled",
                "Operation cancelled. Refresh the repository before retrying.",
            ));
        }
        if !status.success() {
            let message = redact(&String::from_utf8_lossy(&errors));
            let code = if message.contains("REMOTE HOST IDENTIFICATION HAS CHANGED") {
                return Err(AppError::new(
                    "sshHostKey",
                    format!(
                        "SSH rejected a changed host key. Verify the new fingerprint with the server administrator before updating known_hosts.\n\n{message}"
                    ),
                ));
            } else if message.contains("index.lock") {
                "locked"
            } else if message.contains("identity unknown") || message.contains("unable to auto-detect email") {
                "identity"
            } else if message.contains("fast-forward") {
                "diverged"
            } else if message.contains("Authentication") || message.contains("could not read Username") {
                "authentication"
            } else {
                "git"
            };
            return Err(AppError::new(code, message));
        }
        Ok(output)
    }
    pub fn text(&self, args: &[&str], trusted: bool) -> Result<String> {
        Ok(String::from_utf8_lossy(&self.run(args, trusted, None)?).into_owned())
    }
    pub fn status(&self, bare: bool) -> Result<Status> {
        if bare {
            return Ok(Status {
                head: String::new(),
                branch: "Bare repository".into(),
                upstream: None,
                ahead: 0,
                behind: 0,
                files: vec![],
                operation: None,
                operation_progress: None,
                split: None,
            });
        }
        let data = self.run(
            &["status", "--porcelain=v2", "--branch", "-z", "--untracked-files=all"],
            false,
            None,
        )?;
        let mut status = parse_status(&data)?;
        let markers = [
            ("rebase-merge", "Rebase in progress"),
            ("rebase-apply/applying", "Patch application in progress"),
            ("rebase-apply", "Rebase in progress"),
            ("MERGE_HEAD", "Merge in progress"),
            ("CHERRY_PICK_HEAD", "Cherry-pick in progress"),
            ("REVERT_HEAD", "Revert in progress"),
            ("sequencer", "Commit sequence in progress"),
            ("BISECT_LOG", "Bisect in progress"),
        ];
        let args = ["rev-parse"]
            .into_iter()
            .chain(markers.iter().flat_map(|(file, _)| ["--git-path", file]))
            .collect::<Vec<_>>();
        let paths = self.text(&args, false)?;
        for (path, (marker, label)) in paths.lines().zip(markers) {
            let path = self.cwd.join(path);
            if path.exists() {
                status.operation = Some(label.into());
                if marker == "rebase-merge" {
                    status.split = crate::rewrite::splitting(&path);
                }
                let step_paths = match marker {
                    "rebase-merge" => Some(("msgnum", "end")),
                    "rebase-apply" => Some(("next", "last")),
                    _ => None,
                };
                if let Some((current, total)) = step_paths
                    && path.symlink_metadata().is_ok_and(|meta| meta.is_dir())
                {
                    let read = |file| -> Option<u32> {
                        let file = path.join(file);
                        if !file.symlink_metadata().ok()?.is_file() {
                            return None;
                        }
                        let mut number = String::new();
                        std::fs::File::open(file)
                            .ok()?
                            .take(32)
                            .read_to_string(&mut number)
                            .ok()?;
                        number.trim().parse().ok()
                    };
                    status.operation_progress = read(current).zip(read(total));
                }
                break;
            }
        }
        Ok(status)
    }
    pub fn history(&self, skip: u32, search: &str, filter: &HistoryFilter) -> Result<Vec<Commit>> {
        self.log_filtered(&["--exclude=refs/gitcrow/recovery/*", "--all"], skip, search, filter)
    }
    pub fn commit_message(&self, oid: &str) -> Result<String> {
        validate_oid(oid)?;
        self.text(&["show", "-s", "--format=%B", oid, "--"], false)
    }
    pub fn log(&self, revisions: &[&str], skip: u32, search: &str, follow: Option<&str>) -> Result<Vec<Commit>> {
        let args = log_args(revisions, skip, search, &HistoryFilter::default(), follow)?;
        let bytes = self.run(&args.iter().map(String::as_str).collect::<Vec<_>>(), false, None)?;
        Ok(parse_commits(&bytes))
    }
    pub fn log_filtered(
        &self,
        revisions: &[&str],
        skip: u32,
        search: &str,
        filter: &HistoryFilter,
    ) -> Result<Vec<Commit>> {
        let args = log_args(revisions, skip, search, filter, None)?;
        let bytes = self.run(&args.iter().map(String::as_str).collect::<Vec<_>>(), false, None)?;
        Ok(parse_commits(&bytes))
    }
    pub fn refs(&self) -> Result<Vec<GitRef>> {
        let text = self.text(
            &[
                "for-each-ref",
                "--format=%(refname)%00%(refname:short)%00%(HEAD)%00%(upstream:short)%00%(objectname)%00%(symref)%00%(upstream:track,nobracket)%00%(upstream:remotename)%00%(upstream:remoteref)%00%(*objectname)%00%(upstream)",
                "refs/heads",
                "refs/remotes",
                "refs/tags",
            ],
            false,
        )?;
        Ok(text
            .lines()
            .filter_map(|l| {
                let fields = l.split('\0').collect::<Vec<_>>();
                if fields.len() != 11 || !fields[5].is_empty() {
                    return None;
                }
                let track = |word: &str| {
                    fields[6]
                        .split(", ")
                        .find_map(|part| part.strip_prefix(word))
                        .and_then(|n| n.trim().parse().ok())
                        .unwrap_or(0)
                };
                Some(GitRef {
                    full_name: fields[0].into(),
                    name: fields[1].into(),
                    current: fields[2] == "*",
                    upstream: fields[3].into(),
                    upstream_full: fields[10].into(),
                    upstream_remote: fields[7].into(),
                    upstream_ref: fields[8].into(),
                    oid: fields[4].into(),
                    peeled_oid: fields[9].into(),
                    ahead: track("ahead "),
                    behind: track("behind "),
                    kind: if fields[0].starts_with("refs/heads/") {
                        "local"
                    } else if fields[0].starts_with("refs/remotes/") {
                        "remote"
                    } else {
                        "tag"
                    }
                    .into(),
                })
            })
            .collect())
    }
    pub fn diff(&self, path: &str, staged: bool, oid: Option<&str>) -> Result<Diff> {
        self.diff_with(path, staged, oid, DiffOptions::default())
    }
    pub fn diff_with(&self, path: &str, staged: bool, oid: Option<&str>, options: DiffOptions) -> Result<Diff> {
        self.diff_between(path, staged, oid, None, options)
    }
    pub fn compare_diff(&self, path: &str, base: &str, target: &str, options: DiffOptions) -> Result<Diff> {
        validate_oid(base)?;
        validate_oid(target)?;
        self.diff_between(path, false, Some(target), Some(base), options)
    }
    fn diff_between(
        &self,
        path: &str,
        staged: bool,
        oid: Option<&str>,
        base: Option<&str>,
        options: DiffOptions,
    ) -> Result<Diff> {
        validate_path(path)?;
        // `git apply` needs at least one line of context to place a hunk.
        let context = format!("--unified={}", options.context.clamp(1, DiffOptions::WHOLE_FILE));
        let mut args = vec![
            "diff",
            "--no-ext-diff",
            "--no-textconv",
            "--no-color",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            &context,
        ];
        if options.ignore_whitespace {
            args.push("--ignore-all-space");
        }
        let parent;
        let empty_tree;
        if let Some(base) = base {
            args.extend(["--no-renames", base, oid.unwrap()]);
        } else if let Some(oid) = oid {
            validate_oid(oid)?;
            parent = self.text(&["rev-list", "--parents", "-n", "1", oid], false)?;
            if let Some(p) = parent.split_whitespace().nth(1) {
                args.push(p);
            } else {
                empty_tree = self.text(&["hash-object", "-t", "tree", "--stdin"], false)?;
                args.push(empty_tree.trim());
            }
            args.push(oid);
        } else if staged {
            args.push("--cached");
        }
        args.extend(["--", path]);
        let bytes = self.run(&args, false, None)?;
        let valid_text = std::str::from_utf8(&bytes).is_ok();
        let mut text = String::from_utf8_lossy(&bytes).into_owned();
        if text.is_empty() && oid.is_none() && !staged {
            let untracked = self.run(
                &["ls-files", "--others", "--exclude-standard", "-z", "--", path],
                false,
                None,
            )?;
            if !untracked.is_empty() {
                let bytes = read_worktree(&self.cwd, path)?;
                text = if bytes.contains(&0) {
                    "Binary file (untracked)".into()
                } else {
                    let content = String::from_utf8_lossy(&bytes);
                    format!(
                        "--- /dev/null\n+++ b/{path}\n@@ -0,0 +1,{} @@\n{}",
                        content.lines().count(),
                        content.lines().map(|l| format!("+{l}\n")).collect::<String>()
                    )
                };
            }
        }
        let mut diff = parse_diff(text);
        diff.partial &= valid_text && !options.ignore_whitespace;
        diff.ignore_whitespace = options.ignore_whitespace;
        Ok(diff)
    }
}
/// Fields of [`Commit`] in `git log --format`, each NUL-terminated.
pub const COMMIT_FORMAT: &str = "%H%x00%P%x00%s%x00%an%x00%ae%x00%aI%x00%D%x00";

fn log_args(
    revisions: &[&str],
    skip: u32,
    search: &str,
    filter: &HistoryFilter,
    follow: Option<&str>,
) -> Result<Vec<String>> {
    let invalid = |label: &str| AppError::new("filter", format!("The {label} filter cannot contain line breaks."));
    for (label, value) in [
        ("message", search),
        ("author", &filter.author),
        ("date", &filter.since),
        ("date", &filter.until),
        ("content", &filter.content),
    ] {
        if value.contains(['\0', '\r', '\n']) {
            return Err(invalid(label));
        }
    }
    let mut args: Vec<String> = [
        "log",
        "--topo-order",
        "--date=iso-strict",
        "-100",
        &format!("--skip={skip}"),
        &format!("--format={COMMIT_FORMAT}"),
        "-z",
    ]
    .map(str::to_owned)
    .into();
    let (author, search) = (filter.author.trim(), search.trim());
    if !search.is_empty() || !author.is_empty() {
        // Fixed strings apply to both --grep and --author.
        args.extend(["--fixed-strings".into(), "--regexp-ignore-case".into()]);
    }
    if !search.is_empty() {
        args.push(format!("--grep={search}"));
    }
    if !author.is_empty() {
        args.push(format!("--author={author}"));
    }
    for (flag, value) in [("--since", &filter.since), ("--until", &filter.until)] {
        if !value.trim().is_empty() {
            args.push(format!("{flag}={}", value.trim()));
        }
    }
    if !filter.content.is_empty() {
        args.push(format!(
            "{}{}",
            if filter.content_regex { "-G" } else { "-S" },
            filter.content
        ));
        args.extend(["--no-ext-diff".into(), "--no-textconv".into()]);
    }
    if follow.is_some() {
        args.push("--follow".into());
    }
    args.extend(revisions.iter().map(|r| (*r).to_owned()));
    args.push("--".into());
    let path = filter.path.trim().trim_matches('/');
    if !path.is_empty() {
        validate_path(path)?;
        args.push(path.into());
    } else if let Some(path) = follow {
        args.push(path.into());
    }
    Ok(args)
}

/// Commits from `git log -z --format=COMMIT_FORMAT`.
pub fn parse_commits(bytes: &[u8]) -> Vec<Commit> {
    let fields = bytes.split(|b| *b == 0).collect::<Vec<_>>();
    let mut commits = Vec::new();
    for row in fields.chunks(8) {
        if let Some(commit) = commit_fields(row) {
            commits.push(commit);
        }
    }
    commits
}

/// One commit from the first seven fields of [`COMMIT_FORMAT`].
pub fn commit_fields(row: &[&[u8]]) -> Option<Commit> {
    if row.len() < 7 || row[0].is_empty() {
        return None;
    }
    let f = |i: usize| String::from_utf8_lossy(row[i]).trim_start_matches('\n').to_string();
    Some(Commit {
        oid: f(0),
        parents: f(1).split_whitespace().map(str::to_owned).collect(),
        subject: f(2),
        author: f(3),
        email: f(4),
        date: f(5),
        refs: f(6),
    })
}

fn read_bounded(mut r: impl Read, limit: usize) -> Result<Vec<u8>> {
    let mut result = Vec::new();
    let mut buffer = [0; 8192];
    let mut exceeded = false;
    loop {
        let n = r.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        if result.len() + n <= limit {
            result.extend_from_slice(&buffer[..n]);
        } else {
            exceeded = true;
        }
    }
    if exceeded {
        return Err(AppError::new(
            "tooLarge",
            "Output exceeds the 32 MiB viewer limit. Narrow the selection or use an external editor.",
        ));
    }
    Ok(result)
}
pub fn validate_oid(oid: &str) -> Result<()> {
    if ![40, 64].contains(&oid.len()) || !oid.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(AppError::new("invalidOid", "Select a valid commit."));
    }
    Ok(())
}
pub fn validate_path(path: &str) -> Result<()> {
    if path.is_empty()
        || path.contains('\0')
        || path.contains('\\')
        || path.split('/').any(|c| c == "." || c == ".." || c.is_empty())
        || path.contains(':')
        || Path::new(path).components().any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err(AppError::new("invalidPath", "Expected a relative repository path."));
    }
    if Path::new(path)
        .components()
        .any(|c| c.as_os_str().to_string_lossy().eq_ignore_ascii_case(".git"))
    {
        return Err(AppError::new(
            "invalidPath",
            "Git internals are not editable through this operation.",
        ));
    }
    Ok(())
}

/// Patch floors from Git's November 10, 2026 security release (six CVEs, including
/// code execution on recursive clone; every version back to 2.27 was affected). Only
/// 2.50 and newer received fixes. This is a diagnostic, not a guarantee.
pub fn version_warning(version: &str) -> Option<String> {
    // Output varies by platform: a trailing newline, "2.43.0.windows.1",
    // "2.39.5 (Apple Git-154)". Read the leading digits of the first three parts.
    let numbers: Vec<u32> = version
        .trim()
        .trim_start_matches("git version ")
        .split('.')
        .take(3)
        .map_while(|part| {
            let digits: String = part.chars().take_while(char::is_ascii_digit).collect();
            digits.parse().ok()
        })
        .collect();
    // Git answered with a version we cannot read: not worth a warning. Only a
    // missing Git is, and the caller reports that as an error.
    if numbers.len() < 2 {
        return None;
    }
    let (major, minor, patch) = (numbers[0], numbers[1], numbers.get(2).copied().unwrap_or(0));
    let patched = major > 2
        || (major == 2
            && (minor > 56
                || match minor {
                    52..=56 => patch >= 1,
                    51 => patch >= 3,
                    50 => patch >= 2,
                    _ => false,
                }));
    if patched {
        None
    } else {
        Some(format!(
            "{} is affected by known Git advisories. Install the latest stable Git and select its executable in Preferences. See docs/security.md.",
            version.trim()
        ))
    }
}
/// Remote names in `git remote -v` order, and the host each fetch URL points at.
/// Only hostnames leave this function: credentials, ports and paths are dropped.
pub fn parse_remotes(listing: &str) -> (Vec<String>, std::collections::BTreeMap<String, String>) {
    let mut names: Vec<String> = Vec::new();
    let mut hosts = std::collections::BTreeMap::new();
    for line in listing.lines() {
        let (name, rest) = line.split_once('\t').unwrap_or((line, ""));
        let name = name.trim();
        if name.is_empty() {
            continue;
        }
        if !names.iter().any(|n| n == name) {
            names.push(name.to_owned());
        }
        let url = rest.strip_suffix(" (fetch)").or_else(|| rest.strip_suffix(" (push)"));
        if let Some(host) = url.and_then(remote_host)
            && !hosts.contains_key(name)
        {
            hosts.insert(name.to_owned(), host);
        }
    }
    (names, hosts)
}

/// The lowercase host a remote URL points at; `None` for local paths and `file://` URLs.
pub fn remote_host(url: &str) -> Option<String> {
    let url = url.trim();
    let host = match url.split_once("://") {
        Some((scheme, _)) if scheme.eq_ignore_ascii_case("file") => return None,
        Some((_, rest)) => {
            let authority = rest.split(['/', '?', '#']).next()?;
            crate::credentials::host(authority.rsplit('@').next()?).ok()?
        }
        None => crate::ssh::ssh_host(url)?,
    };
    Some(match host.rsplit_once(':') {
        Some((name, port)) if port.bytes().all(|b| b.is_ascii_digit()) => name.to_owned(),
        _ => host,
    })
}

pub fn read_worktree(root: &Path, path: &str) -> Result<Vec<u8>> {
    read_worktree_limited(root, path, 4 * 1024 * 1024)
}
/// [`read_worktree`] with an explicit size limit.
pub fn read_worktree_limited(root: &Path, path: &str, limit: usize) -> Result<Vec<u8>> {
    validate_path(path)?;
    let resolved = root.join(path).canonicalize()?;
    if !resolved.starts_with(root.canonicalize()?) {
        return Err(AppError::new("invalidPath", "File resolves outside the repository."));
    }
    let file = std::fs::File::open(resolved)?;
    read_bounded(file, limit)
}
pub fn parse_status(data: &[u8]) -> Result<Status> {
    let mut s = Status {
        head: String::new(),
        branch: "Unborn branch".into(),
        upstream: None,
        ahead: 0,
        behind: 0,
        files: vec![],
        operation: None,
        operation_progress: None,
        split: None,
    };
    let mut rows = data.split(|b| *b == 0);
    while let Some(row) = rows.next() {
        let line = std::str::from_utf8(row).map_err(|_| {
            AppError::new(
                "encoding",
                "A filename is not UTF-8. Use the terminal to handle this file.",
            )
        })?;
        if let Some(v) = line.strip_prefix("# branch.oid ") {
            s.head = v.into();
        } else if let Some(v) = line.strip_prefix("# branch.head ") {
            s.branch = v.into();
        } else if let Some(v) = line.strip_prefix("# branch.upstream ") {
            s.upstream = Some(v.into());
        } else if let Some(v) = line.strip_prefix("# branch.ab ") {
            let mut parts = v.split_whitespace();
            s.ahead = parts
                .next()
                .unwrap_or("+0")
                .trim_start_matches('+')
                .parse()
                .unwrap_or(0);
            s.behind = parts
                .next()
                .unwrap_or("-0")
                .trim_start_matches('-')
                .parse()
                .unwrap_or(0);
        } else if let Some(path) = line.strip_prefix("? ") {
            s.files.push(FileChange {
                path: path.into(),
                old_path: None,
                index: "?".into(),
                worktree: "?".into(),
                conflict: false,
                submodule: false,
            });
        } else if matches!(line.as_bytes().first(), Some(b'1' | b'2' | b'u')) {
            let kind = line.as_bytes()[0];
            let fields = line
                .splitn(
                    if kind == b'1' {
                        9
                    } else if kind == b'2' {
                        10
                    } else {
                        11
                    },
                    ' ',
                )
                .collect::<Vec<_>>();
            if fields.len() < 9 {
                continue;
            }
            let xy = fields[1].as_bytes();
            let old = if kind == b'2' {
                Some(String::from_utf8_lossy(rows.next().unwrap_or_default()).into_owned())
            } else {
                None
            };
            s.files.push(FileChange {
                path: fields.last().unwrap().to_string(),
                old_path: old,
                index: (xy[0] as char).to_string(),
                worktree: (xy[1] as char).to_string(),
                conflict: kind == b'u',
                submodule: fields[2].starts_with('S'),
            });
        }
    }
    Ok(s)
}
pub fn parse_diff(text: String) -> Diff {
    let fingerprint = Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let binary = text.contains("Binary files ") || text.starts_with("Binary file") || text.contains("GIT binary patch");
    let partial = !binary
        && text.starts_with("diff --git ")
        && !text.contains("rename from ")
        && !text.contains("new file mode ")
        && !text.contains("deleted file mode ");
    let mut hunks: Vec<Hunk> = Vec::new();
    for line in text.split_inclusive('\n') {
        if line.starts_with("@@ ") {
            hunks.push(Hunk {
                index: hunks.len() as u32,
                header: line.trim_end().into(),
                text: line.into(),
            });
        } else if let Some(hunk) = hunks.last_mut() {
            hunk.text.push_str(line);
        }
    }
    Diff {
        text,
        fingerprint,
        hunks,
        partial,
        binary,
        ignore_whitespace: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_hosts_drop_credentials_ports_and_paths() {
        assert_eq!(
            remote_host("https://user:token@GitHub.com/a/b.git").as_deref(),
            Some("github.com")
        );
        assert_eq!(
            remote_host("ssh://git@gitlab.example.com:2222/x/y.git").as_deref(),
            Some("gitlab.example.com")
        );
        assert_eq!(
            remote_host("git@bitbucket.org:team/repo.git").as_deref(),
            Some("bitbucket.org")
        );
        assert_eq!(remote_host("https://[::1]:8443/repo").as_deref(), Some("[::1]"));
        assert_eq!(remote_host("file:///srv/repo.git"), None);
        assert_eq!(remote_host("/srv/repo.git"), None);
        assert_eq!(remote_host("../sibling"), None);
    }

    #[test]
    fn parses_remote_listing_in_order() {
        let listing = "nourl\t\norigin\thttps://u:t@github.com/a/b.git (fetch)\norigin\thttps://u:t@github.com/a/b.git (push)\nup\tgit@gitlab.com:x/y.git (fetch)\nup\tgit@gitlab.com:x/y.git (push)\n";
        let (names, hosts) = parse_remotes(listing);
        assert_eq!(names, ["nourl", "origin", "up"]);
        assert_eq!(hosts.get("origin").map(String::as_str), Some("github.com"));
        assert_eq!(hosts.get("up").map(String::as_str), Some("gitlab.com"));
        assert!(!hosts.contains_key("nourl"));
    }
}
