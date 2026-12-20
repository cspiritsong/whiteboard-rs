use serde_json::{json, Value};

fn plugin() -> Value {
    json!({"$schema":"https://agent-plugins.org/schemas/1.0.0/plugin.schema.json","name":"whiteboard-rs","version":"0.1.0","license":"MIT","description":"Rust MCP server with the four Whiteboard agent tools.","author":{"name":"cspiritsong"},"keywords":["whiteboard","mcp","rust"]})
}
fn mcp() -> Value {
    json!({"$schema":"https://agent-plugins.org/schemas/1.0.0/mcp.schema.json","mcpServers":{"whiteboard-rs":{"type":"stdio","command":"./bin/whiteboard-rs","args":[],"env":{"WHITEBOARD_DATA_DIR":"${WHITEBOARD_DATA_DIR}"}}}})
}

// Exact v1 package contract: recursive object key sets and every field value.
fn checker(value: &Value, expected: &Value, at: &str) -> Vec<String> {
    let mut problems = Vec::new();
    match (value.as_object(), expected.as_object()) {
        (Some(got), Some(want)) => {
            if got.keys().collect::<Vec<_>>() != want.keys().collect::<Vec<_>>() {
                // Key order is not a package validity requirement.
                let mut a = got.keys().collect::<Vec<_>>();
                let mut b = want.keys().collect::<Vec<_>>();
                a.sort();
                b.sort();
                if a != b {
                    problems.push(format!("{at}: unexpected or missing fields"));
                }
            }
            for (key, target) in want {
                problems.extend(checker(
                    got.get(key).unwrap_or(&Value::Null),
                    target,
                    &format!("{at}.{key}"),
                ));
            }
        }
        _ if value != expected => problems.push(format!("{at}: wrong value or type")),
        _ => {}
    }
    problems
}

fn print_rules(value: &Value, at: &str) {
    if let Some(obj) = value.as_object() {
        println!("PASS {at}: exact allowed field set");
        for (key, v) in obj {
            print_rules(v, &format!("{at}.{key}"));
        }
    } else {
        println!("PASS {at}: exact value and type");
    }
}

#[test]
fn real_package() {
    let real: Value = serde_json::from_str(include_str!("../plugin.json")).unwrap();
    assert!(checker(&real, &plugin(), "plugin").is_empty());
    print_rules(&plugin(), "plugin");
    let real: Value = serde_json::from_str(include_str!("../mcp.json")).unwrap();
    assert!(checker(&real, &mcp(), "mcp").is_empty());
    print_rules(&mcp(), "mcp");
}

#[test]
fn rejects_six_bad_plugins() {
    for (path, bad, label) in [
        ("/name", json!("white--board"), "double-hyphen name"),
        ("/name", json!("Whiteboard"), "upper-case name"),
        ("/extra", json!(true), "extra field"),
        ("/$schema", json!("wrong"), "wrong schema"),
        ("/keywords", json!(1), "keywords type"),
        ("/license", Value::Null, "missing license"),
    ] {
        let mut value = plugin();
        value
            .as_object_mut()
            .unwrap()
            .insert(path.trim_start_matches('/').into(), bad);
        assert!(!checker(&value, &plugin(), "plugin").is_empty(), "{label}");
        println!("PASS rejects plugin: {label}");
    }
}

#[test]
fn rejects_six_bad_mcp_values() {
    let paths = [
        "/mcpServers/whiteboard-rs/command",
        "/mcpServers/whiteboard-rs/env/WHITEBOARD_DATA_DIR",
        "/$schema",
        "/mcpServers/whiteboard-rs/type",
        "/mcpServers/whiteboard-rs/args",
        "/mcpServers/whiteboard-rs/env",
    ];
    let bad = [
        json!("bin/x"),
        json!(7),
        json!("wrong"),
        json!("http"),
        json!(["x"]),
        json!({"WHITEBOARD_DATA_DIR":"${WHITEBOARD_DATA_DIR}","EXTRA":"oops"}),
    ];
    let labels = [
        "command missing dot slash",
        "non-string env value",
        "wrong schema",
        "non-stdio type",
        "nonempty args",
        "wrong env field set",
    ];
    for ((path, bad), label) in paths.into_iter().zip(bad).zip(labels) {
        let mut value = mcp();
        *value.pointer_mut(path).unwrap() = bad;
        assert!(!checker(&value, &mcp(), "mcp").is_empty(), "{label}");
        println!("PASS rejects mcp: {label}");
    }
}
