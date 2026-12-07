//! The binary in a real pseudo-terminal: A2UI piped on stdin, the pane drawn on /dev/tty, keys read from /dev/tty,
//! lines on stdout, the terminal given back on quit.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use portable_pty::{Child, CommandBuilder, PtySize, native_pty_system};
use serde_json::{Value, json};

fn quote(p: &Path) -> String {
    format!("'{}'", p.to_string_lossy().replace('\'', "'\\''"))
}

/// The pane running in a pseudo-terminal, fed `input` on stdin, its stdout going to a file.
struct Pane {
    writer: Box<dyn Write + Send>,
    rx: mpsc::Receiver<Vec<u8>>,
    seen: Vec<u8>,
    child: Box<dyn Child + Send + Sync>,
    out: PathBuf,
}

impl Pane {
    fn start(name: &str, input: &Path) -> Pane {
        let bin = Path::new(env!("CARGO_BIN_EXE_horizon-a2ui-tui"));
        let out = std::env::temp_dir().join(format!("hz-a2ui-tui-pty-{name}-{}.jsonl", std::process::id()));
        // stdin stays open (sleep) so only the q key ends the pane
        let script = format!(
            "(cat {}; sleep 20) | {} --data-changes --color 256 --theme dark --caps half > {}",
            quote(input),
            quote(bin),
            quote(&out)
        );
        let pty =
            native_pty_system().openpty(PtySize { rows: 34, cols: 100, pixel_width: 0, pixel_height: 0 }).unwrap();
        let mut cmd = CommandBuilder::new("sh");
        cmd.args(["-c", &script]);
        cmd.env("TERM", "xterm-256color");
        let child = pty.slave.spawn_command(cmd).unwrap();
        drop(pty.slave);
        let mut reader = pty.master.try_clone_reader().unwrap();
        let writer = pty.master.take_writer().unwrap();
        let (tx, rx) = mpsc::channel::<Vec<u8>>();
        std::thread::spawn(move || {
            let mut buf = [0u8; 8192];
            while let Ok(n) = reader.read(&mut buf) {
                if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                    break;
                }
            }
        });
        Pane { writer, rx, seen: Vec::new(), child, out }
    }

    fn wait_for(&mut self, what: &str) -> bool {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(10) {
            if let Ok(chunk) = self.rx.recv_timeout(Duration::from_millis(100)) {
                self.seen.extend(chunk);
            }
            if String::from_utf8_lossy(&self.seen).contains(what) {
                return true;
            }
        }
        false
    }

    /// Bytes in one write, as a terminal sends a paste or a burst of keys.
    fn send(&mut self, bytes: &[u8]) {
        self.writer.write_all(bytes).unwrap();
        self.writer.flush().unwrap();
        std::thread::sleep(Duration::from_millis(300));
    }

    /// Quits with q and returns the lines the pane wrote.
    fn quit(mut self) -> Vec<Value> {
        self.send(b"q");
        assert!(self.wait_for("\x1b[?1049l"), "the terminal is given back");
        // the pane wrote close and quit; the shell still waits on the sleeping writer, so stop it
        let start = Instant::now();
        while !std::fs::read_to_string(&self.out).unwrap_or_default().contains("close")
            && start.elapsed() < Duration::from_secs(10)
        {
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = self.child.kill();
        let lines = std::fs::read_to_string(&self.out).unwrap_or_default();
        let _ = std::fs::remove_file(&self.out);
        lines.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }
}

#[test]
fn draws_on_the_tty_takes_keys_there_and_answers_on_stdout() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/feed/options.jsonl");
    let mut p = Pane::start("options", &fixture);
    assert!(p.wait_for("\x1b[?1049h"), "the pane takes the alternate screen");
    // (Recommended is drawn letter by letter in the gradient, so the needle is plain text)
    assert!(p.wait_for("Tell me more"), "the card is drawn on the tty:\n{}", String::from_utf8_lossy(&p.seen));
    // Space picks the focused option; q closes
    p.send(b" ");
    let lines = p.quit();
    assert_eq!(lines.first().map(|l| &l["dataModelChanged"]["path"]), Some(&json!("/a/value")), "{lines:?}");
    assert_eq!(lines.last(), Some(&json!({"version": "1.0", "close": {}})), "{lines:?}");
}

#[test]
fn keys_and_a_paste_in_one_read_all_reach_the_field() {
    let input = std::env::temp_dir().join(format!("hz-a2ui-tui-pty-field-input-{}.jsonl", std::process::id()));
    let messages = [
        json!({"version": "1.0", "createSurface": {"surfaceId": "s", "catalogId": "https://horizonui.dev/a2ui/v1/catalog.json"}}),
        json!({"version": "1.0", "updateComponents": {"surfaceId": "s", "components": [
            {"id": "root", "component": "TextField", "label": "Name", "value": {"@path": "/f/name"}}
        ]}}),
        json!({"version": "1.0", "updateDataModel": {"surfaceId": "s", "path": "/", "value": {"f": {"name": ""}}}}),
    ];
    std::fs::write(&input, messages.iter().map(|m| m.to_string() + "\n").collect::<String>()).unwrap();
    let mut p = Pane::start("field", &input);
    assert!(p.wait_for("Name"), "the field is drawn:\n{}", String::from_utf8_lossy(&p.seen));
    p.send(b"\r"); // Enter starts editing
    // typed keys, a bracketed paste and more keys, all in one write
    p.send(b"abc\x1b[200~ pasted, text\x1b[201~ ghi");
    p.send(b"\x1b"); // Esc leaves the field, so q quits
    let lines = p.quit();
    let _ = std::fs::remove_file(&input);
    let last = lines.iter().rev().find_map(|l| l.get("dataModelChanged")).expect("the field wrote its value");
    assert_eq!(last["value"], "abc pasted, text ghi", "{lines:?}");
}
