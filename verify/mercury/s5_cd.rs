use super::*;
use crate::mcp::Mcp;
use serde_json::{Value, json};
use std::io::{BufRead, Write};
use std::path::PathBuf;

const WANTED: [&str; 4] = [
    "whiteboard_list",
    "whiteboard_read",
    "whiteboard_propose",
    "whiteboard_create",
];

struct Route {
    short: &'static str,
    full: String,
    index: usize,
}

fn fail(reason: &str, errors: &[String]) -> ! {
    eprintln!("s5_cd: {reason}");
    for error in errors {
        eprintln!("s5_cd error: {error}");
    }
    std::process::exit(3)
}

fn find_routes(live: &[Mcp]) -> Vec<Route> {
    let mut routes = Vec::new();
    for short in WANTED {
        let found = live.iter().enumerate().find_map(|(index, server)| {
            server.specs().iter().find_map(|spec| {
                let full = spec["function"]["name"].as_str()?;
                full.ends_with(short).then(|| Route {
                    short,
                    full: full.to_owned(),
                    index,
                })
            })
        });
        routes.extend(found);
    }
    routes
}

fn tool_reply(text: &str, is_error: bool) -> Value {
    json!({"content": [{"type": "text", "text": text}], "isError": is_error})
}

// The text and the isError flag of Mercury pass through unchanged.
fn shape(value: &Value) -> Value {
    match value["content"][0]["text"].as_str() {
        Some(text) => tool_reply(text, value["isError"].as_bool().is_some_and(|flag| flag)),
        None => tool_reply(&value.to_string(), true),
    }
}

// Built by hand: a JSON map can sort its keys, and "jsonrpc" must come first.
fn envelope(id: &Value, outcome: Result<Value, (i64, String)>) -> String {
    match outcome {
        Ok(result) => format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{result}}}"),
        Err((code, message)) => {
            let error = json!({"code": code, "message": message});
            format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"error\":{error}}}")
        }
    }
}

async fn call_tool(
    live: &mut [Mcp],
    routes: &[Route],
    params: &Value,
) -> Result<Value, (i64, String)> {
    let name = params["name"].as_str().map_or("", |name| name);
    let Some(route) = routes.iter().find(|route| route.short == name) else {
        return Err((-32602, format!("Unknown tool: {name}")));
    };
    let arguments = match params.get("arguments") {
        None | Some(Value::Null) => json!({}),
        Some(other) => other.clone(),
    };
    if !arguments.is_object() {
        return Ok(tool_reply("The arguments must be a JSON object.", true));
    }
    let Some(server) = live.get_mut(route.index) else {
        return Ok(tool_reply("Bridge error: the connection is absent.", true));
    };
    Ok(match server.call(&route.full, &arguments).await {
        Ok(value) => shape(&value),
        Err(error) => tool_reply(&format!("{error:#}"), true),
    })
}

async fn handle(live: &mut [Mcp], routes: &[Route], message: &Value) -> Option<String> {
    let id = message.get("id")?;
    let params = message.get("params").cloned().unwrap_or(Value::Null);
    let outcome = match message["method"].as_str().map_or("", |method| method) {
        "initialize" => Ok(json!({
            "protocolVersion": "2025-06-18",
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "mercury-cd-bridge", "version": "0"}
        })),
        "ping" => Ok(json!({})),
        "tools/list" => {
            let tools: Vec<Value> = routes
                .iter()
                .map(|route| json!({"name": route.short, "description": "bridge", "inputSchema": {"type": "object"}}))
                .collect();
            Ok(json!({"tools": tools}))
        }
        "tools/call" => call_tool(live, routes, &params).await,
        other => Err((-32601, format!("Method not found: {other}"))),
    };
    Some(envelope(id, outcome))
}

fn emit(line: &str) -> std::io::Result<()> {
    let mut out = std::io::stdout().lock();
    writeln!(out, "{line}")?;
    out.flush()
}

async fn serve(live: &mut [Mcp], routes: &[Route]) {
    let (sender, mut receiver) = tokio::sync::mpsc::channel(16);
    let reader = std::thread::Builder::new().spawn(move || {
        let mut input = std::io::stdin().lock();
        loop {
            let mut raw = Vec::new();
            let item = match input.read_until(b'\n', &mut raw) {
                Ok(0) => break,
                Ok(_) => Ok(raw),
                Err(error) => Err(error),
            };
            let failed = item.is_err();
            if sender.blocking_send(item).is_err() || failed {
                break;
            }
        }
    });
    if let Err(error) = reader {
        eprintln!("s5_cd: stdin error: {error}");
        return;
    }
    while let Some(item) = receiver.recv().await {
        let raw = match item {
            Ok(raw) => raw,
            Err(error) => {
                eprintln!("s5_cd: stdin error: {error}");
                break;
            }
        };
        let line = String::from_utf8_lossy(&raw);
        let Ok(message) = serde_json::from_str::<Value>(line.trim()) else {
            continue;
        };
        if !message.is_object() {
            continue;
        }
        let Some(answer) = handle(live, routes, &message).await else {
            continue;
        };
        if let Err(error) = emit(&answer) {
            eprintln!("s5_cd: stdout error: {error}");
            break;
        }
    }
}

async fn close_all(live: Vec<Mcp>) {
    for mut server in live {
        server.close().await;
    }
}

#[tokio::test]
async fn s5_cd_bridge() {
    let Some(package) = std::env::var_os("S5_CD_PACKAGE").map(PathBuf::from) else {
        return;
    };
    let Some(root) = std::env::var_os("HERMES_HOME").map(PathBuf::from) else {
        fail("HERMES_HOME is not set", &[])
    };
    if let Err(error) = std::fs::create_dir_all(&root) {
        fail(&format!("cannot create the profile root: {error}"), &[]);
    }
    let Some(name) = package
        .file_name()
        .and_then(|part| part.to_str())
        .map(str::to_owned)
    else {
        fail("the package path has no folder name", &[])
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
        fail(&format!("install failed: {error:#}"), &[]);
    }
    let (mut live, errors) = connect_all(&root).await;
    let routes = find_routes(&live);
    if routes.len() < WANTED.len() {
        let reason = format!(
            "{} live connection(s), {} of {} tools found",
            live.len(),
            routes.len(),
            WANTED.len()
        );
        close_all(live).await;
        fail(&reason, &errors);
    }
    if let Err(error) = emit("") {
        fail(&format!("cannot write to stdout: {error}"), &[]);
    }
    serve(&mut live, &routes).await;
    close_all(live).await;
}
