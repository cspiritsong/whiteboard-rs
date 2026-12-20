use crate::propose::whiteboard_propose;
use crate::schemas::tools_list;
use crate::store::data_dir;
use crate::tools::{whiteboard_create, whiteboard_list, whiteboard_read};
use crate::Raised;
use serde_json::{json, Map, Value};
use std::io::{BufRead, Write};
use std::path::Path;

type Tool = fn(&Map<String, Value>, &Path) -> Result<String, Raised>;

pub fn run(input: impl BufRead, mut output: impl Write) {
    for line in input.split(b'\n') {
        let line = match line {
            Ok(line) => line,
            Err(e) => {
                eprintln!("stdin: {e}");
                break;
            }
        };
        let line = String::from_utf8_lossy(&line);
        if crate::pystr::py_strip(&line).is_empty() {
            continue;
        }
        let request: Value = match serde_json::from_str(&line) {
            Ok(Value::Object(o)) => Value::Object(o),
            _ => {
                eprintln!("invalid JSON-RPC message");
                continue;
            }
        };
        if let Some(reply) = dispatch(&request) {
            if serde_json::to_writer(&mut output, &reply).is_err()
                || writeln!(output).is_err()
                || output.flush().is_err()
            {
                eprintln!("stdout write failed");
                break;
            }
        }
    }
}

fn dispatch(request: &Value) -> Option<Value> {
    let id = request.get("id")?;
    let method = request.get("method").and_then(Value::as_str).unwrap_or("");
    let result = match method {
        "initialize" => initialize(request.get("params").unwrap_or(&Value::Null)),
        "ping" => json!({}),
        "tools/list" => json!({"tools":tools_list()}),
        "tools/call" => return Some(call(id, request.get("params").unwrap_or(&Value::Null))),
        _ => return Some(error(id, -32601, "Method not found")),
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}

fn initialize(params: &Value) -> Value {
    let version = params
        .get("protocolVersion")
        .and_then(Value::as_str)
        .unwrap_or("");
    let version = if ["2025-06-18", "2025-03-26", "2024-11-05"].contains(&version) {
        version
    } else {
        "2025-06-18"
    };
    json!({"protocolVersion":version,"capabilities":{"tools":{}},"serverInfo":{"name":"whiteboard-rs","version":env!("CARGO_PKG_VERSION")}})
}

fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}

fn call(id: &Value, params: &Value) -> Value {
    let name = params.get("name").and_then(Value::as_str).unwrap_or("");
    let tool: Tool = match name {
        "whiteboard_list" => whiteboard_list,
        "whiteboard_read" => whiteboard_read,
        "whiteboard_propose" => whiteboard_propose,
        "whiteboard_create" => whiteboard_create,
        _ => return error(id, -32602, &format!("Unknown tool: {name}")),
    };
    let empty = Map::new();
    let args = match params.get("arguments") {
        None | Some(Value::Null) => Ok(&empty),
        Some(Value::Object(args)) => Ok(args),
        _ => Err(Raised("arguments must be an object".into())),
    };
    let root = data_dir(&|key| std::env::var(key).ok());
    let result = args.and_then(|args| tool(args, &root));
    let (text, is_error) = match result {
        Ok(text) => (text, false),
        Err(e) => (format!("{name} failed: {e}"), true),
    };
    json!({"jsonrpc":"2.0","id":id,"result":{"content":[{"type":"text","text":text}],"isError":is_error}})
}
