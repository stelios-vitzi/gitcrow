//! Git credential protocol adapter for the platform keychain.
use crate::model::{AppError, Result};
use serde::{Deserialize, Serialize};
use std::io::{self, BufRead, Write};

#[derive(Serialize, Deserialize)]
struct Credential {
    username: String,
    token: String,
}

pub fn host(value: &str) -> Result<String> {
    let invalid = || AppError::new("host", "Enter a hostname or host:port without a URL or username.");
    let value = value.trim();
    let (name, port) = if let Some(address) = value.strip_prefix('[') {
        let (ip, suffix) = address.split_once(']').ok_or_else(invalid)?;
        let ip: std::net::Ipv6Addr = ip.parse().map_err(|_| invalid())?;
        (format!("[{ip}]"), suffix)
    } else {
        let end = value.find(':').unwrap_or(value.len());
        let (name, suffix) = value.split_at(end);
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b)) {
            return Err(invalid());
        }
        (name.to_ascii_lowercase(), suffix)
    };
    if port.is_empty() {
        return Ok(name);
    }
    let port: u16 = port
        .strip_prefix(':')
        .ok_or_else(invalid)?
        .parse()
        .map_err(|_| invalid())?;
    if port == 0 {
        return Err(invalid());
    }
    Ok(format!("{name}:{port}"))
}

pub fn https_host(value: &str) -> Result<String> {
    let authority = host(value)?;
    Ok(authority.strip_suffix(":443").unwrap_or(&authority).to_owned())
}

#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
fn entry(host: &str) -> Result<keyring::Entry> {
    keyring::Entry::new("dev.vijigit.desktop.https", host).map_err(keychain_error)
}

#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
fn keychain_error(_: keyring::Error) -> AppError {
    AppError::new(
        "keychain",
        "Could not access the OS keychain. Check that it is available and unlocked.",
    )
}

pub fn save(authority: &str, username: String, token: String) -> Result<()> {
    if [&username, &token]
        .iter()
        .any(|v| v.is_empty() || v.contains(['\r', '\n', '\0']))
    {
        return Err(AppError::new(
            "credential",
            "Enter a username and token on a single line.",
        ));
    }
    let credential = serde_json::to_string(&Credential { username, token })
        .map_err(|_| AppError::new("credential", "Could not encode the credential."))?;
    entry(&https_host(authority)?)?
        .set_password(&credential)
        .map_err(keychain_error)
}

pub fn remove(authority: &str) -> Result<()> {
    match entry(&https_host(authority)?)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(error) => Err(keychain_error(error)),
    }
}

pub(crate) fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

pub fn handle_helper() -> bool {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some("--vijigit-credential") {
        return false;
    }
    if args.next().as_deref() == Some("get") {
        let mut stdout = io::stdout().lock();
        let _ = reply(io::stdin().lock(), &mut stdout);
    }
    true
}

fn reply(input: impl BufRead, mut output: impl Write) -> io::Result<()> {
    let mut protocol = None;
    let mut authority = None;
    let mut username = None;
    for line in input.lines() {
        let line = line?;
        if line.is_empty() {
            break;
        }
        if let Some((key, value)) = line.split_once('=') {
            match key {
                "protocol" => protocol = Some(value.to_owned()),
                "host" => authority = https_host(value).ok(),
                "username" => username = Some(value.to_owned()),
                _ => {}
            }
        }
    }
    if protocol.as_deref() == Some("https")
        && let Some(authority) = authority
        && let Ok(entry) = entry(&authority)
        && let Ok(password) = entry.get_password()
        && let Ok(credential) = serde_json::from_str::<Credential>(&password)
        && username.is_none_or(|name| name == credential.username)
    {
        writeln!(
            output,
            "username={}\npassword={}\n",
            credential.username, credential.token
        )?;
    }
    Ok(())
}
