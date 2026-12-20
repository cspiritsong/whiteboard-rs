use super::*;
use crate::{Config, Event, Session};
use serde_json::Value;
use std::path::PathBuf;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

const PROMPT: &str = "Use the whiteboard tools: list the boards, read board plan1, send one proposal to plan1, then create a board named Retro. Then say you are done.";
const LIMIT: Duration = Duration::from_secs(240);

fn fail(code: i32, reason: &str) -> ! {
    eprintln!("s5_t2: {reason}");
    std::process::exit(code)
}

#[derive(Default)]
struct Seen {
    events: usize,
    approvals: usize,
    text: String,
    last: Option<Value>,
}

async fn collect(receiver: async_channel::Receiver<Event>) -> Seen {
    let mut seen = Seen::default();
    while let Ok(event) = receiver.recv().await {
        seen.events += 1;
        match event {
            Event::Snapshot(history) => seen.last = serde_json::to_value(history).ok(),
            Event::Text(text) => seen.text.push_str(&text),
            Event::Warning(text) => eprintln!("s5_t2: warning: {text}"),
            Event::Approval { call, answer } => {
                seen.approvals += 1;
                eprintln!("s5_t2: approval asked, answer yes: {call:?}");
                if answer.send(true).await.is_err() {
                    eprintln!("s5_t2: the approval channel is closed");
                }
            }
            Event::Clarification {
                question, answer, ..
            } => {
                eprintln!("s5_t2: clarification asked, answer empty: {question}");
                if answer.send(String::new()).await.is_err() {
                    eprintln!("s5_t2: the clarification channel is closed");
                }
            }
            _ => {}
        }
    }
    seen
}

// Collect the tool names and the assistant texts of a serialised history.
fn walk(value: &Value, names: &mut Vec<String>, texts: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            let assistant = map.get("role").and_then(Value::as_str) == Some("assistant");
            if let Some(text) = map.get("text").and_then(Value::as_str)
                && assistant
                && !text.is_empty()
            {
                texts.push(text.to_owned());
            }
            if let Some(name) = map.get("name").and_then(Value::as_str)
                && !names.iter().any(|known| known == name)
            {
                names.push(name.to_owned());
            }
            for child in map.values() {
                walk(child, names, texts);
            }
        }
        Value::Array(items) => {
            for item in items {
                walk(item, names, texts);
            }
        }
        _ => {}
    }
}

fn scan(seen: &Seen) -> (Vec<String>, Vec<String>) {
    let mut names = Vec::new();
    let mut texts = Vec::new();
    if let Some(last) = &seen.last {
        walk(last, &mut names, &mut texts);
    }
    (names, texts)
}

fn one_line(text: &str) -> String {
    text.replace(['\r', '\n'], " ").trim().to_owned()
}

#[tokio::test]
async fn s5_t2_chat() {
    let Some(package) = std::env::var_os("S5_T2_PACKAGE").map(PathBuf::from) else {
        return;
    };
    let Ok(base_url) = std::env::var("S5_T2_BASE_URL") else {
        fail(2, "S5_T2_BASE_URL is not set")
    };
    let Some(root) = std::env::var_os("HERMES_HOME").map(PathBuf::from) else {
        fail(2, "HERMES_HOME is not set")
    };
    if let Err(error) = std::fs::create_dir_all(&root) {
        fail(2, &format!("cannot create the profile root: {error}"));
    }
    let Some(name) = package
        .file_name()
        .and_then(|part| part.to_str())
        .map(str::to_owned)
    else {
        fail(2, "the package path has no folder name")
    };
    let entry = CatalogEntry {
        name: name.clone(),
        repo: format!("https://example.test/fixtures/{name}"),
        sha: "a".repeat(40),
        ..Default::default()
    };
    if let Err(error) =
        install_checkout_with_enabled(&root, &entry, &package, None, Some(true), |_, _| Ok(()))
    {
        fail(3, &format!("install failed: {error:#}"));
    }
    let mut session = match Session::open(&root) {
        Ok(session) => session,
        Err(error) => fail(5, &format!("cannot open the session: {error:#}")),
    };
    let config = Config {
        base_url,
        model: "mock-model".to_owned(),
        api_key: "mock-key".to_owned(),
        ..Default::default()
    };
    let (sender, receiver) = async_channel::unbounded::<Event>();
    let work = tokio::time::timeout(
        LIMIT,
        session.turn(config, PROMPT.to_owned(), sender, CancellationToken::new()),
    );
    let (outcome, seen) = tokio::join!(work, collect(receiver));
    if let Some(runtime) = session.plugin_runtime.take()
        && let Err(error) = runtime.close().await
    {
        eprintln!("s5_t2: warning: {error}");
    }
    drop(session);
    match outcome {
        Err(_) => fail(4, "the turn did not end in the time limit"),
        Ok(Err(error)) => fail(4, &format!("the turn failed: {error:#}")),
        Ok(Ok(())) => {}
    }
    let (names, texts) = scan(&seen);
    let text = texts.last().cloned().unwrap_or_else(|| seen.text.clone());
    if text != seen.text {
        eprintln!(
            "s5_t2: the Text events hold {:?}, the last snapshot holds {text:?}",
            seen.text
        );
    }
    eprintln!("s5_t2: approvals answered yes: {}", seen.approvals);
    let tools = if names.is_empty() {
        "none".to_owned()
    } else {
        names.join(" ")
    };
    // The empty line ends the harness text "test ... " on the same line.
    println!();
    println!("S5T2 FINAL {}", one_line(&text));
    println!("S5T2 EVENTS {}", seen.events);
    println!("S5T2 TOOLS {tools}");
}
