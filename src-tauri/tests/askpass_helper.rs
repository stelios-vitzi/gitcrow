#![cfg(feature = "desktop")]
use std::{
    io::Write,
    process::{Command, Stdio},
    sync::{Arc, atomic::AtomicBool},
};
use vijigit_lib::askpass::Bridge;

#[test]
fn git_can_invoke_the_packaged_helper_from_a_path_with_spaces() {
    let directory = tempfile::TempDir::new().unwrap();
    let executable = directory.path().join(if cfg!(windows) {
        "helper with spaces.exe"
    } else {
        "helper with spaces"
    });
    std::fs::copy(env!("CARGO_BIN_EXE_vijigit"), &executable).unwrap();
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
        .env(
            "GIT_ASKPASS",
            executable.to_string_lossy().replace('\\', "/"),
        )
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("VIJIGIT_ASKPASS_ENDPOINT", &bridge.endpoint)
        .env("VIJIGIT_ASKPASS_TOKEN", &bridge.token)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    vijigit_lib::git::hidden(&mut command);
    let mut child = command.spawn().unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"protocol=https\nhost=fixture.invalid\n\n")
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let response = String::from_utf8_lossy(&output.stdout);
    assert!(response.contains("username=fixture-user"));
    assert!(response.contains("password=fixture-secret"));
}
