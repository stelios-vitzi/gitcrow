use crate::{
    git::Git,
    model::{AppError, IdentityProfile, Result},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ConfigKey {
    DefaultBranch,
    PullRebase,
    PullFastForward,
    PullAutostash,
    AutoCrlf,
    Proxy,
    DiffTool,
    MergeTool,
    SignCommits,
    SigningFormat,
    SigningKey,
    AllowedSigners,
}

impl ConfigKey {
    pub const ALL: [Self; 12] = [
        Self::DefaultBranch,
        Self::PullRebase,
        Self::PullFastForward,
        Self::PullAutostash,
        Self::AutoCrlf,
        Self::Proxy,
        Self::DiffTool,
        Self::MergeTool,
        Self::SignCommits,
        Self::SigningFormat,
        Self::SigningKey,
        Self::AllowedSigners,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::DefaultBranch => "init.defaultBranch",
            Self::PullRebase => "pull.rebase",
            Self::PullFastForward => "pull.ff",
            Self::PullAutostash => "pull.autoStash",
            Self::AutoCrlf => "core.autocrlf",
            Self::Proxy => "http.proxy",
            Self::DiffTool => "diff.tool",
            Self::MergeTool => "merge.tool",
            Self::SignCommits => "commit.gpgsign",
            Self::SigningFormat => "gpg.format",
            Self::SigningKey => "user.signingKey",
            Self::AllowedSigners => "gpg.ssh.allowedSignersFile",
        }
    }

    pub fn choices(self) -> &'static [&'static str] {
        match self {
            Self::PullRebase => &["true", "false", "merges", "interactive"],
            Self::PullFastForward => &["true", "false", "only"],
            Self::PullAutostash | Self::SignCommits => &["true", "false"],
            Self::AutoCrlf => &["true", "false", "input"],
            Self::SigningFormat => &["openpgp", "ssh", "x509"],
            _ => &[],
        }
    }

    pub(crate) fn write(self, git: &Git, scope: &str, value: Option<&str>) -> Result<()> {
        if let Some(value) = value {
            if value.contains(['\r', '\n', '\0']) || (!self.choices().is_empty() && !self.choices().contains(&value)) {
                return Err(AppError::new("config", "Enter a supported value on a single line."));
            }
            if self == Self::DefaultBranch {
                git.run(&["check-ref-format", "--branch", value], false, None)?;
            }
        }
        write(git, scope, self.name(), value)
    }
}

pub(crate) fn read(git: &Git, scope: &str, key: &str) -> Result<Option<String>> {
    match git.text(&["config", scope, "--null", "--get", key], false) {
        Ok(value) => Ok(Some(value.trim_end_matches('\0').to_owned())),
        Err(error) if error.code == "git" && error.message.is_empty() => Ok(None),
        Err(error) => Err(error),
    }
}

fn write(git: &Git, scope: &str, key: &str, value: Option<&str>) -> Result<()> {
    if let Some(value) = value {
        git.run(&["config", scope, "--replace-all", "--", key, value], true, None)?;
    } else if read(git, scope, key)?.is_some() {
        git.run(&["config", scope, "--unset-all", "--", key], true, None)?;
    }
    Ok(())
}

pub fn validate_identity(name: &str, email: &str, signing_key: &str) -> Result<()> {
    if name.trim().is_empty()
        || !email.contains('@')
        || [name, email, signing_key]
            .iter()
            .any(|value| value.contains(['\n', '\r', '\0']))
    {
        return Err(AppError::new("identity", "Enter a name and valid email address."));
    }
    Ok(())
}

pub(crate) fn set_identity(git: &Git, name: &str, email: &str, profile: Option<&IdentityProfile>) -> Result<()> {
    validate_identity(name, email, profile.map_or("", |profile| &profile.signing_key))?;
    // Publish the identity with Git's config lock. Use one config key at a time, and restore
    // successfully changed values if Git rejects a later write.
    let mut changes = vec![("user.name", Some(name)), ("user.email", Some(email))];
    if let Some(profile) = profile {
        changes.push((
            "user.signingKey",
            Some(profile.signing_key.as_str()).filter(|key| !key.is_empty()),
        ));
    }
    let previous = changes
        .iter()
        .map(|(key, _)| read(git, "--local", key))
        .collect::<Result<Vec<_>>>()?;
    for (index, (key, value)) in changes.iter().enumerate() {
        if let Err(error) = write(git, "--local", key, *value) {
            // A cancelled request also needs to be able to undo completed writes.
            let rollback = Git::new(git.executable.clone(), git.cwd.clone());
            for ((key, _), value) in changes.iter().zip(previous.iter()).take(index).rev() {
                if write(&rollback, "--local", key, value.as_deref()).is_err() {
                    return Err(AppError::new(
                        "identity",
                        "Git could not finish or restore the identity. Check local Git config.",
                    ));
                }
            }
            return Err(error);
        }
    }
    Ok(())
}

pub(crate) fn signature(git: &Git, oid: &str, trusted: bool) -> Result<&'static str> {
    if !trusted {
        let object = git.run(&["cat-file", "commit", oid], false, None)?;
        return Ok(
            if object
                .split(|byte| *byte == b'\n')
                .take_while(|line| !line.is_empty())
                .any(|line| line.starts_with(b"gpgsig ") || line.starts_with(b"gpgsig-sha256 "))
            {
                "Signed · trust repository to verify"
            } else {
                "Unsigned"
            },
        );
    }
    let status = git.text(&["show", "-s", "--no-notes", "--format=%G?", oid, "--"], true)?;
    Ok(match status.trim() {
        "G" => "Valid signature",
        "B" => "Bad signature",
        "U" => "Valid signature · unknown trust",
        "X" => "Expired signature",
        "Y" => "Signature key expired",
        "R" => "Signature key revoked",
        "N" => "Unsigned",
        _ => "Signature could not be verified",
    })
}
