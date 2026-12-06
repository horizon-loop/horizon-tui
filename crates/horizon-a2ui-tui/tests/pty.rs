//! The binary in a real pseudo-terminal: A2UI piped on stdin, the pane drawn on /dev/tty, keys read from /dev/tty,
//! lines on stdout, the terminal given back on quit.

use std::io::{Read, Write};
use std::path::Path;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use portable_pty::{CommandBuilder, PtySize, native_pty_system};

fn quote(p: &Path) -> String {
    format!("'{}'", p.to_string_lossy().replace('\'', "'\\''"))
}

#[test]
fn draws_on_the_tty_takes_keys_there_and_answers_on_stdout() {
    let bin = Path::new(env!("CARGO_BIN_EXE_horizon-a2ui-tui"));
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/feed/options.jsonl");
    let out = std::env::temp_dir().join(format!("hz-a2ui-tui-pty-{}.jsonl", std::process::id()));
    // stdin stays open (sleep) so only the q key ends the pane
    let script = format!(
        "(cat {}; sleep 20) | {} --data-changes --color 256 --theme dark --caps half > {}",
        quote(&fixture),
        quote(bin),
        quote(&out)
    );
    let pty = native_pty_system().openpty(PtySize { rows: 34, cols: 100, pixel_width: 0, pixel_height: 0 }).unwrap();
    let mut cmd = CommandBuilder::new("sh");
    cmd.args(["-c", &script]);
    cmd.env("TERM", "xterm-256color");
    let mut child = pty.slave.spawn_command(cmd).unwrap();
    drop(pty.slave);
    let mut reader = pty.master.try_clone_reader().unwrap();
    let mut writer = pty.master.take_writer().unwrap();
    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    std::thread::spawn(move || {
        let mut buf = [0u8; 8192];
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let mut seen = Vec::new();
    let wait_for = |seen: &mut Vec<u8>, what: &str| {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(10) {
            if let Ok(chunk) = rx.recv_timeout(Duration::from_millis(100)) {
                seen.extend(chunk);
            }
            if String::from_utf8_lossy(seen).contains(what) {
                return true;
            }
        }
        false
    };
    assert!(wait_for(&mut seen, "\x1b[?1049h"), "the pane takes the alternate screen");
    assert!(wait_for(&mut seen, "Recommended"), "the card is drawn on the tty:\n{}", String::from_utf8_lossy(&seen));
    // Space picks the focused option; q closes
    writer.write_all(b" ").unwrap();
    writer.flush().unwrap();
    std::thread::sleep(Duration::from_millis(300));
    writer.write_all(b"q").unwrap();
    writer.flush().unwrap();
    assert!(wait_for(&mut seen, "\x1b[?1049l"), "the terminal is given back");
    // the pane wrote close and quit; the shell still waits on the sleeping writer, so stop it
    let start = Instant::now();
    while !std::fs::read_to_string(&out).unwrap_or_default().contains("close")
        && start.elapsed() < Duration::from_secs(10)
    {
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = child.kill();
    let lines = std::fs::read_to_string(&out).unwrap_or_default();
    let _ = std::fs::remove_file(&out);
    let lines: Vec<serde_json::Value> = lines.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(
        lines.first().map(|l| &l["dataModelChanged"]["path"]),
        Some(&serde_json::json!("/a/value")),
        "{lines:?}"
    );
    assert_eq!(lines.last(), Some(&serde_json::json!({"version": "1.0", "close": {}})), "{lines:?}");
}
