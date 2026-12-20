use serde_json::Value;
use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use tempfile::tempdir;

fn process(root: &Path, input: &str, env: &[(&str, &Path)]) -> (Vec<Value>, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_whiteboard-rs"));
    cmd.env_clear()
        .env("TZ", "UTC")
        .env("WHITEBOARD_DATA_DIR", root);
    for (key, value) in env {
        cmd.env(key, value);
    }
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut out = child.stdout.take().unwrap();
    let mut err = child.stderr.take().unwrap();
    let stdout = std::thread::spawn(move || {
        let mut s = String::new();
        out.read_to_string(&mut s).unwrap();
        s
    });
    let stderr = std::thread::spawn(move || {
        let mut s = String::new();
        err.read_to_string(&mut s).unwrap();
        s
    });
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() >= deadline {
            child.kill().unwrap();
            panic!("server timed out");
        }
        std::thread::sleep(Duration::from_millis(2));
    };
    let stderr = stderr.join().unwrap();
    assert!(status.success(), "{status}: {stderr}");
    (
        stdout
            .join()
            .unwrap()
            .lines()
            .map(|s| serde_json::from_str(s).unwrap())
            .collect(),
        stderr,
    )
}

const BOARD: &str = r#"{"id":"plan1","name":"Plan","layout":"route","updatedAt":1700000000999,"sections":[{"title":"A"},{"title":"B"}],"notes":[{"id":"n1","text":"hello"}]}"#;
const LIST: &str = concat!(
    r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"whiteboard_list","arguments":{}}}"#,
    "\n"
);

fn updated_in(zone: &str) -> String {
    let dir = tempdir().unwrap();
    fs::create_dir_all(dir.path().join("boards")).unwrap();
    fs::write(dir.path().join("boards/plan1.json"), BOARD).unwrap();
    let (replies, _) = process(dir.path(), LIST, &[("TZ", Path::new(zone))]);
    let text = replies[0]["result"]["content"][0]["text"].as_str().unwrap();
    let body: Value = serde_json::from_str(text).unwrap();
    body["boards"][0]["updated"].as_str().unwrap().to_string()
}

#[test]
fn updated_follows_tz() {
    for (zone, want) in [
        ("Asia/Kuala_Lumpur", "2023-11-15 06:13"),
        ("America/New_York", "2023-11-14 17:13"),
        ("UTC", "2023-11-14 22:13"),
    ] {
        assert_eq!(updated_in(zone), want, "{zone}");
    }
}
