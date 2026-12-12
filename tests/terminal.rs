use std::{
    io::Write,
    sync::{Arc, mpsc},
    time::Duration,
};

/// The echoed command also contains the marker, so only accept it at the start of a line.
/// Bash can first turn off bracketed paste, which ends in a carriage return.
fn has_output_line(output: &str) -> bool {
    output.contains("\nVIJIGIT_PTY_OK") || output.contains("\x1b[?2004l\rVIJIGIT_PTY_OK")
}

#[test]
fn terminal_input_resize_output_and_cleanup() {
    let dir = tempfile::TempDir::new().unwrap();
    let (sender, receiver) = mpsc::channel();
    let terminal = vijigit_lib::terminal::start(
        dir.path(),
        "",
        Arc::new(move |bytes| {
            let _ = sender.send(bytes);
        }),
    )
    .unwrap();
    {
        let t = terminal.lock().unwrap();
        t.master
            .resize(portable_pty::PtySize {
                rows: 30,
                cols: 110,
                pixel_width: 0,
                pixel_height: 0,
            })
            .unwrap();
    }
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    let mut output = String::new();
    let mut sent = false;
    while std::time::Instant::now() < deadline {
        if let Ok(bytes) = receiver.recv_timeout(Duration::from_millis(250)) {
            output.push_str(&String::from_utf8_lossy(&bytes));
            if output.contains("\x1b[6n") && !sent {
                let mut t = terminal.lock().unwrap();
                t.writer.write_all(b"\x1b[1;1R").unwrap();
                t.writer.flush().unwrap();
                std::thread::sleep(Duration::from_millis(150));
            }
            if !sent {
                let mut t = terminal.lock().unwrap();
                t.writer.write_all(b"echo VIJIGIT_PTY_OK\r").unwrap();
                t.writer.flush().unwrap();
                sent = true;
            }
            if has_output_line(&output) {
                break;
            }
        }
    }
    assert!(has_output_line(&output), "Terminal did not produce output: {output}");
    drop(terminal);
}
