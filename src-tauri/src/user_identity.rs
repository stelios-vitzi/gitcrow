//! Resolved author for Git commits, hosted-account matching on `origin`, and SSH URL helpers.

use crate::db;
use git2::{Repository, Signature};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

pub const META_USER_NAME: &str = "user.name";
pub const META_USER_EMAIL: &str = "user.email";
pub const META_GIT_ACCOUNTS: &str = "git.accounts";
pub const META_LOCAL_ACCOUNTS: &str = "user.local_accounts";
pub const META_ACTIVE_LOCAL_ACCOUNT_ID: &str = "user.active_local_account_id";

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredGitAccount {
    #[allow(dead_code)]
    id: String,
    provider: String,
    host: String,
    username: String,
    email: Option<String>,
    #[serde(default)]
    auth_method: String,
    #[serde(default)]
    secret_stored: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredLocalAccount {
    id: String,
    name: String,
    email: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitIdentityPreview {
    pub name: String,
    pub email: String,
    /// `app` | `app_derived` | `account` | `repo_config` | `default`
    pub source: String,
    pub origin_url: Option<String>,
    pub matched_account_host: Option<String>,
}

/// Display name for this machine (never read from Git `user.name`).
pub fn machine_display_name() -> String {
    hostname::get()
        .ok()
        .and_then(|h| h.into_string().ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown-host".to_string())
}

fn derived_placeholder_email(name: &str) -> String {
    let slug: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .trim_matches('-')
        .chars()
        .take(48)
        .collect();
    let local = if slug.is_empty() { "user" } else { slug.as_str() };
    format!("{local}@users.noreply.gitcrow.local")
}

fn normalize_host(h: &str) -> String {
    let t = h.trim().trim_end_matches('.');
    strip_host_leading_www(t).to_lowercase()
}

fn account_matches_host(acc: &StoredGitAccount, host: &str) -> bool {
    let ah = normalize_host(acc.host.as_str());
    let oh = normalize_host(host);
    !ah.is_empty() && ah == oh
}

fn load_accounts(conn: &Connection) -> Result<Vec<StoredGitAccount>, String> {
    let raw = db::get_meta(conn, META_GIT_ACCOUNTS).map_err(|e| e.to_string())?;
    match raw {
        None => Ok(Vec::new()),
        Some(s) if s.trim().is_empty() => Ok(Vec::new()),
        Some(s) => serde_json::from_str(&s).map_err(|e| e.to_string()),
    }
}

fn find_account_for_host<'a>(
    accounts: &'a [StoredGitAccount],
    host: &str,
) -> Option<&'a StoredGitAccount> {
    accounts.iter().find(|a| account_matches_host(a, host))
}

fn load_local_accounts(conn: &Connection) -> Result<Vec<StoredLocalAccount>, String> {
    let raw = db::get_meta(conn, META_LOCAL_ACCOUNTS).map_err(|e| e.to_string())?;
    match raw {
        None => Ok(Vec::new()),
        Some(s) if s.trim().is_empty() => Ok(Vec::new()),
        Some(s) => serde_json::from_str(&s).map_err(|e| e.to_string()),
    }
}

fn active_local_account(conn: &Connection) -> Result<Option<StoredLocalAccount>, String> {
    let active_id = db::get_meta(conn, META_ACTIVE_LOCAL_ACCOUNT_ID)
        .map_err(|e| e.to_string())?
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let accounts = load_local_accounts(conn)?;
    if accounts.is_empty() {
        return Ok(None);
    }
    if let Some(id) = active_id {
        if let Some(acc) = accounts.into_iter().find(|a| a.id.trim() == id) {
            return Ok(Some(acc));
        }
        return Ok(None);
    }
    Ok(None)
}

/// When the account has no explicit email, use provider / host heuristics for a noreply address.
fn resolve_account_email(acc: &StoredGitAccount) -> String {
    if let Some(e) = &acc.email {
        let t = e.trim();
        if !t.is_empty() {
            return t.to_string();
        }
    }
    let user = acc.username.trim();
    let host = acc.host.trim().to_lowercase();
    match acc.provider.as_str() {
        "github" => format!("{user}@users.noreply.github.com"),
        "gitlab" => format!("{user}@users.noreply.gitlab.com"),
        "bitbucket" => format!("{user}@bitbucket.org"),
        _ => {
            if host.contains("bitbucket.org") {
                format!("{user}@bitbucket.org")
            } else if !host.is_empty() {
                format!("{user}@{host}")
            } else {
                format!("{user}@users.noreply.gitcrow.local")
            }
        }
    }
}

/// Public URL for `origin` (fetch), if present.
pub fn origin_fetch_url(repo: &Repository) -> Option<String> {
    repo.find_remote("origin").ok().and_then(|r| r.url().map(|s| s.to_string()))
}

/// Extract host (lowercase) from common Git remote URL forms.
pub fn host_from_remote_url(url: &str) -> Option<String> {
    let u = url.trim();
    if u.is_empty() {
        return None;
    }

    if u.starts_with("https://") || u.starts_with("http://") {
        let rest = u.split("://").nth(1)?;
        let host = rest.split('/').next()?;
        return Some(normalize_host(host));
    }

    if let Some(i) = u.find('@') {
        if u.starts_with("git@") || (!u.contains("://") && i > 0) {
            let after_at = &u[i + 1..];
            let host_part = if let Some((h, _)) = after_at.split_once(':') {
                h
            } else {
                after_at.split('/').next().unwrap_or(after_at)
            };
            return Some(normalize_host(host_part));
        }
    }

    if let Some(rest) = u.strip_prefix("ssh://") {
        let mut r = rest;
        if let Some(idx) = r.find('@') {
            r = &r[idx + 1..];
        }
        let host = r.split('/').next().and_then(|x| x.split(':').next())?;
        return Some(normalize_host(host));
    }

    if let Some(rest) = u.strip_prefix("git://") {
        let host = rest.split('/').next()?;
        return Some(normalize_host(host));
    }

    None
}

/// Resolved name, email, provenance, and optional `origin` / matched account metadata.
pub fn resolve_commit_identity(conn: &Connection, repo: &Repository) -> Result<CommitIdentityPreview, String> {
    if let Some(local) = active_local_account(conn)? {
        let n = local.name.trim().to_string();
        if !n.is_empty() {
            let email = local
                .email
                .as_ref()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| derived_placeholder_email(&n));
            return Ok(CommitIdentityPreview {
                name: n,
                email,
                source: "local_account".to_string(),
                origin_url: origin_fetch_url(repo),
                matched_account_host: None,
            });
        }
    }

    let accounts = load_accounts(conn)?;
    let origin_url = origin_fetch_url(repo);
    let origin_host = origin_url
        .as_deref()
        .and_then(host_from_remote_url);

    let app_name = db::get_meta(conn, META_USER_NAME)
        .map_err(|e| e.to_string())?
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let app_email = db::get_meta(conn, META_USER_EMAIL)
        .map_err(|e| e.to_string())?
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    if let (Some(n), Some(e)) = (app_name.clone(), app_email) {
        if !n.is_empty() && !e.is_empty() {
            return Ok(CommitIdentityPreview {
                name: n,
                email: e,
                source: "app".to_string(),
                origin_url: origin_url.clone(),
                matched_account_host: None,
            });
        }
    }

    if let Some(n) = app_name.clone() {
        if !n.is_empty() {
            if let Some(ref oh) = origin_host {
                if let Some(acc) = find_account_for_host(&accounts, oh) {
                    if !acc.username.trim().is_empty() {
                        let em = resolve_account_email(acc);
                        return Ok(CommitIdentityPreview {
                            name: n,
                            email: em,
                            source: "account".to_string(),
                            origin_url: origin_url.clone(),
                            matched_account_host: Some(acc.host.trim().to_string()),
                        });
                    }
                }
            }
            let e = derived_placeholder_email(&n);
            return Ok(CommitIdentityPreview {
                name: n,
                email: e,
                source: "app_derived".to_string(),
                origin_url: origin_url.clone(),
                matched_account_host: None,
            });
        }
    }

    if let Some(ref oh) = origin_host {
        if let Some(acc) = find_account_for_host(&accounts, oh) {
            if !acc.username.trim().is_empty() {
                let name = acc.username.trim().to_string();
                let email = resolve_account_email(acc);
                return Ok(CommitIdentityPreview {
                    name,
                    email,
                    source: "account".to_string(),
                    origin_url: origin_url.clone(),
                    matched_account_host: Some(acc.host.trim().to_string()),
                });
            }
        }
    }

    if let Ok(cfg) = repo.config() {
        if let Ok(email) = cfg.get_string("user.email") {
            let e = email.trim();
            if !e.is_empty() {
                let name = machine_display_name();
                return Ok(CommitIdentityPreview {
                    name,
                    email: e.to_string(),
                    source: "repo_config".to_string(),
                    origin_url: origin_url.clone(),
                    matched_account_host: None,
                });
            }
        }
    }

    let name = machine_display_name();
    let email = derived_placeholder_email(&name);
    Ok(CommitIdentityPreview {
        name,
        email,
        source: "default".to_string(),
        origin_url: origin_url.clone(),
        matched_account_host: None,
    })
}

/// Author signature for commits (same rules as [`resolve_commit_identity`]).
pub fn resolve_commit_signature(conn: &Connection, repo: &Repository) -> Result<Signature<'static>, String> {
    let id = resolve_commit_identity(conn, repo)?;
    Signature::now(&id.name, &id.email).map_err(|e| e.to_string())
}

fn strip_git_suffix(path: &str) -> &str {
    path.trim_end_matches('/').trim_end_matches(".git")
}

fn strip_host_leading_www(host: &str) -> &str {
    host.strip_prefix("www.").unwrap_or(host)
}

/// If `url` is an HTTPS (or HTTP) Git remote, return the usual `git@host:path.git` SSH form.
pub fn suggest_ssh_url(url: &str) -> Option<String> {
    let u = url.trim();
    if u.is_empty() {
        return None;
    }
    let lower = u.to_lowercase();
    if lower.starts_with("git@") {
        return Some(u.to_string());
    }
    if lower.starts_with("ssh://") {
        return Some(u.to_string());
    }

    for host in ["github.com", "gitlab.com", "bitbucket.org"] {
        if let Some(path) = path_after_https_host(u, host) {
            let path = strip_git_suffix(path);
            if !path.is_empty() {
                return Some(format!("git@{host}:{path}.git"));
            }
        }
    }

    generic_https_to_ssh(u)
}

fn path_after_https_host<'a>(url: &'a str, host: &str) -> Option<&'a str> {
    let u = url.trim();
    for prefix in [
        format!("https://{host}/"),
        format!("https://www.{host}/"),
        format!("http://{host}/"),
        format!("http://www.{host}/"),
    ] {
        if let Some(rest) = u.strip_prefix(&prefix) {
            return Some(rest);
        }
    }
    None
}

fn generic_https_to_ssh(url: &str) -> Option<String> {
    let u = url.trim();
    let rest = u
        .strip_prefix("https://")
        .or_else(|| u.strip_prefix("http://"))?;
    let (host_part, path_part) = rest.split_once('/')?;
    let host = strip_host_leading_www(host_part);
    if host.is_empty() {
        return None;
    }
    let path = strip_git_suffix(path_part);
    if path.is_empty() {
        return None;
    }
    Some(format!("git@{host}:{path}.git"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggest_github_https() {
        assert_eq!(
            suggest_ssh_url("https://github.com/org/repo").as_deref(),
            Some("git@github.com:org/repo.git")
        );
    }

    #[test]
    fn suggest_gitlab_https() {
        assert_eq!(
            suggest_ssh_url("https://gitlab.com/group/subgroup/project").as_deref(),
            Some("git@gitlab.com:group/subgroup/project.git")
        );
    }

    #[test]
    fn suggest_passthrough_git_at() {
        let s = "git@github.com:org/repo.git";
        assert_eq!(suggest_ssh_url(s).as_deref(), Some(s));
    }

    #[test]
    fn host_https_github() {
        assert_eq!(
            host_from_remote_url("https://github.com/org/repo.git").as_deref(),
            Some("github.com")
        );
    }

    #[test]
    fn host_git_at() {
        assert_eq!(
            host_from_remote_url("git@github.com:org/repo.git").as_deref(),
            Some("github.com")
        );
    }

    #[test]
    fn host_ssh_scheme() {
        assert_eq!(
            host_from_remote_url("ssh://git@gitlab.com/group/repo.git").as_deref(),
            Some("gitlab.com")
        );
    }
}
