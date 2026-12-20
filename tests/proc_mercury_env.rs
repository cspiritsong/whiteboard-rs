use std::fs;
use std::io::Write;
use std::process::{Command, Stdio};
use tempfile::tempdir;

const CREATE: &str = concat!(
    r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"whiteboard_create","arguments":{"name":"Plan","layout":"route","sections":[{"title":"A","notes":[{"text":"hello"}]},{"title":"B"}]}}}"#,
    "\n"
);

#[test]
fn literal_override_is_ignored() {
    let hermes = tempdir().unwrap();
    let cwd = tempdir().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_whiteboard-rs"))
        .env_clear()
        .env("TZ", "UTC")
        .env("HERMES_HOME", hermes.path())
        .env("WHITEBOARD_DATA_DIR", "${WHITEBOARD_DATA_DIR}")
        .current_dir(cwd.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(CREATE.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{}: {text}", out.status);
    let inbox = hermes.path().join("plugin-data/whiteboard/inbox");
    assert!(fs::read_dir(&inbox).unwrap().next().is_some(), "{text}");
    assert!(!cwd.path().join("${WHITEBOARD_DATA_DIR}").exists());
    assert_eq!(fs::read_dir(cwd.path()).unwrap().count(), 0);
}
