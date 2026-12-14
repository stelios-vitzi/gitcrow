use crate::{
    askpass::Bridge,
    credentials,
    git::{Git, hidden},
    model::{AppError, Result},
};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

pub(crate) fn transport_key<'a>(git: &'a Git, args: &[&str]) -> Option<&'a str> {
    if git.ssh_keys.is_empty() {
        return None;
    }
    let target = args.iter().position(|arg| *arg == "--").and_then(|i| args.get(i + 1));
    let urls = match *args.first()? {
        "clone" => git.text(&["ls-remote", "--get-url", "--", target?], false).ok()?,
        "fetch" => git.text(&["remote", "get-url", "--", target?], false).ok()?,
        "push" => git
            .text(&["remote", "get-url", "--push", "--all", "--", target?], false)
            .ok()?,
        "pull" => git.text(&["ls-remote", "--get-url"], false).ok()?,
        _ => return None,
    };
    let mut keys = urls.lines().map(|url| {
        let host = ssh_host(url)?;
        git.ssh_keys.get(&host).map(String::as_str)
    });
    let key = keys.next()??;
    keys.all(|other| other == Some(key)).then_some(key)
}

pub(crate) fn ssh_host(url: &str) -> Option<String> {
    if let Some(rest) = url.strip_prefix("ssh://") {
        let authority = rest.split('/').next()?;
        return credentials::host(authority.rsplit('@').next()?).ok();
    }
    if url.contains("://") {
        return None;
    }
    let (prefix, _) = url.split_once(':')?;
    if prefix.contains(['/', '\\']) || (cfg!(windows) && prefix.len() == 1) {
        return None;
    }
    let host = if prefix.ends_with('[') {
        url.split_once("]:").map(|(bracketed, _)| &url[..bracketed.len() + 1])?
    } else {
        prefix
    };
    credentials::host(host.rsplit('@').next()?).ok()
}

pub fn key_path(value: &str) -> Result<PathBuf> {
    let path = Path::new(value);
    if !path.is_absolute() || !path.is_file() || value.contains(['\r', '\n', '\0']) {
        return Err(AppError::new("sshKey", "Select an existing SSH private key file."));
    }
    Ok(path.to_owned())
}

pub fn public_key(private: &Path) -> Result<String> {
    let mut path = private.as_os_str().to_owned();
    path.push(".pub");
    let public = fs::read_to_string(path)?;
    let mut fields = public.split_whitespace();
    if !fields
        .next()
        .is_some_and(|kind| kind.starts_with("ssh-") || kind.starts_with("ecdsa-") || kind.starts_with("sk-"))
        || fields.next().is_none()
        || public.trim().lines().count() != 1
    {
        return Err(AppError::new(
            "sshKey",
            "The companion .pub file is not an OpenSSH public key.",
        ));
    }
    Ok(public.trim().to_owned())
}

pub fn agent_status() -> Result<&'static str> {
    let mut cmd = Command::new("ssh-add");
    hidden(&mut cmd);
    match cmd
        .arg("-l")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?
        .code()
    {
        Some(0) => Ok("SSH agent has keys loaded."),
        Some(1) => Ok("SSH agent has no keys loaded."),
        Some(2) => Ok("SSH agent is unavailable."),
        _ => Err(AppError::new("sshAgent", "Could not check the SSH agent.")),
    }
}

pub fn generate_key(git: &Git) -> Result<(PathBuf, String)> {
    let prompt = git
        .prompt
        .clone()
        .ok_or_else(|| AppError::new("sshKey", "A passphrase prompt is required."))?;
    let answers = Arc::new(AtomicUsize::new(0));
    let count = answers.clone();
    let bridge = Bridge::start(
        Arc::new(move |text, cancel| {
            let answer = prompt(text, cancel);
            if answer.as_ref().is_ok_and(|value| !value.is_empty()) {
                count.fetch_add(1, Ordering::Relaxed);
            } else {
                count.store(0, Ordering::Relaxed);
            }
            answer
        }),
        git.cancelled.clone(),
    )?;
    let directory = dirs::home_dir()
        .ok_or_else(|| AppError::new("sshKey", "Could not locate your home folder."))?
        .join(".ssh");
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(&directory)?;
    let private = directory.join(format!("gitcrow-{}", uuid::Uuid::new_v4()));
    let mut cmd = Command::new("ssh-keygen");
    hidden(&mut cmd);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    bridge.configure(&mut cmd)?;
    cmd.env("SSH_ASKPASS_REQUIRE", "force")
        .args(["-q", "-t", "ed25519", "-f"])
        .arg(&private);
    let status = git.run_command(cmd, None);
    if status.is_err() || answers.load(Ordering::Relaxed) < 2 {
        let _ = fs::remove_file(&private);
        let _ = fs::remove_file(private.with_extension("pub"));
        status?;
        return Err(AppError::new(
            "sshKey",
            "Key generation requires a nonempty passphrase.",
        ));
    }
    let public = public_key(&private)?;
    Ok((private, public))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transport_key_follows_fetch_push_and_clone_urls() {
        let dir = tempfile::tempdir().unwrap();
        let mut git = Git::new("git".into(), dir.path().into());
        git.run(&["init", "-b", "main"], true, None).unwrap();
        git.run(&["remote", "add", "origin", "git@fetch.invalid:project"], true, None)
            .unwrap();
        git.run(
            &[
                "remote",
                "set-url",
                "--push",
                "origin",
                "ssh://git@push.invalid:2222/project",
            ],
            true,
            None,
        )
        .unwrap();
        git.run(&["config", "branch.main.remote", "origin"], true, None)
            .unwrap();
        git.ssh_keys.insert("fetch.invalid".into(), "fetch-key".into());
        git.ssh_keys.insert("push.invalid:2222".into(), "push-key".into());
        assert_eq!(transport_key(&git, &["fetch", "--", "origin"]), Some("fetch-key"));
        assert_eq!(transport_key(&git, &["pull"]), Some("fetch-key"));
        assert_eq!(transport_key(&git, &["push", "--", "origin", "main"]), Some("push-key"));
        assert_eq!(
            transport_key(&git, &["clone", "--", "git@FETCH.invalid:project", "destination"]),
            Some("fetch-key")
        );
        assert_eq!(
            transport_key(&git, &["clone", "--", "https://fetch.invalid/project", "destination"]),
            None
        );
        assert_eq!(ssh_host("git@[::1]:path").as_deref(), Some("[::1]"));
    }
}
