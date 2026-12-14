#![cfg(feature = "desktop")]
use gitcrow_lib::askpass::Bridge;
use std::{
    io::Write,
    process::{Command, Stdio},
    sync::{Arc, atomic::AtomicBool},
};

#[test]
#[ignore = "requires a running OS keychain"]
fn https_keychain_helper_is_scoped_and_ignores_git_approval_and_rejection() {
    use gitcrow_lib::credentials;

    let directory = tempfile::TempDir::new().unwrap();
    let executable = env!("CARGO_BIN_EXE_gitcrow").replace('\\', "/").replace('\'', "'\\''");
    let host = format!("{}.invalid", uuid::Uuid::new_v4());
    let helper = format!("credential.https://{host}.helper");
    struct Removal<'a>(&'a str);
    impl Drop for Removal<'_> {
        fn drop(&mut self) {
            let _ = credentials::remove(self.0);
        }
    }
    let _cleanup = Removal(&host);
    credentials::save(&host, "fixture-user".into(), "fixture-token".into()).unwrap();
    let git = gitcrow_lib::git::Git::new("git".into(), directory.path().to_owned());
    let request = format!("protocol=https\nhost={host}\n\n");
    let command = |action: &str, input: &str| {
        git.run(
            &[
                "-c",
                "credential.helper=",
                "-c",
                "credential.helper=!f() { printf 'username=other\\npassword=other\\n'; }; f",
                "-c",
                &format!("{helper}="),
                "-c",
                &format!("{helper}=!'{executable}' --gitcrow-credential"),
                "credential",
                action,
            ],
            true,
            Some(input.as_bytes()),
        )
        .map(|output| String::from_utf8(output).unwrap())
    };
    assert!(command("fill", &request).unwrap().contains("password=fixture-token"));
    assert!(
        command("fill", &format!("protocol=https\nhost={host}:443\n\n"))
            .unwrap()
            .contains("password=fixture-token")
    );
    assert!(
        command("fill", "protocol=https\nhost=elsewhere.invalid\n\n")
            .unwrap()
            .contains("password=other")
    );
    command(
        "approve",
        &format!("protocol=https\nhost={host}\nusername=fixture-user\npassword=replacement\n\n"),
    )
    .unwrap();
    command("reject", &request).unwrap();
    assert!(command("fill", &request).unwrap().contains("password=fixture-token"));
}

#[test]
fn openssh_uses_askpass_for_encrypted_key_generation() {
    let directory = tempfile::TempDir::new().unwrap();
    let key = directory.path().join("fixture key");
    let executable = env!("CARGO_BIN_EXE_gitcrow");
    let bridge = Bridge::start(
        Arc::new(|prompt, _| {
            assert!(prompt.to_ascii_lowercase().contains("passphrase"));
            Ok("fixture-passphrase".into())
        }),
        Arc::new(AtomicBool::new(false)),
    )
    .unwrap();
    let output = Command::new("ssh-keygen")
        .args(["-q", "-t", "ed25519", "-f"])
        .arg(&key)
        .env("SSH_ASKPASS", executable)
        .env("SSH_ASKPASS_REQUIRE", "force")
        .env("DISPLAY", "gitcrow:0")
        .env("GITCROW_ASKPASS_ENDPOINT", &bridge.endpoint)
        .env("GITCROW_ASKPASS_TOKEN", &bridge.token)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let empty = Command::new("ssh-keygen")
        .args(["-y", "-P", "", "-f"])
        .arg(&key)
        .output()
        .unwrap();
    assert!(!empty.status.success(), "the generated key must require a passphrase");
    assert!(gitcrow_lib::ssh::public_key(&key).unwrap().starts_with("ssh-ed25519 "));
}

#[test]
fn git_can_invoke_the_packaged_helper_from_a_path_with_spaces() {
    let directory = tempfile::TempDir::new().unwrap();
    let executable = directory.path().join(if cfg!(windows) {
        "helper with spaces.exe"
    } else {
        "helper with spaces"
    });
    std::fs::copy(env!("CARGO_BIN_EXE_gitcrow"), &executable).unwrap();
    let bridge = Bridge::start(
        Arc::new(|prompt, _| {
            Ok(if prompt.contains("Username") {
                "fixture-user"
            } else {
                "fixture-secret"
            }
            .into())
        }),
        Arc::new(AtomicBool::new(false)),
    )
    .unwrap();
    let mut command = Command::new("git");
    command
        .current_dir(directory.path())
        .args(["-c", "credential.helper=", "credential", "fill"])
        .env("GIT_ASKPASS", executable.to_string_lossy().replace('\\', "/"))
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GITCROW_ASKPASS_ENDPOINT", &bridge.endpoint)
        .env("GITCROW_ASKPASS_TOKEN", &bridge.token)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    gitcrow_lib::git::hidden(&mut command);
    let mut child = command.spawn().unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"protocol=https\nhost=fixture.invalid\n\n")
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let response = String::from_utf8_lossy(&output.stdout);
    assert!(response.contains("username=fixture-user"));
    assert!(response.contains("password=fixture-secret"));
}
