use serde_json::Value;

pub fn is_py_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

pub fn py_strip(s: &str) -> &str {
    s.trim_matches(is_py_space)
}

pub fn cut(s: &str, limit: usize) -> String {
    s.chars().take(limit).collect()
}

pub fn clean(v: Option<&Value>, limit: usize) -> String {
    cut(
        &str_or_empty(v)
            .split(is_py_space)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" "),
        limit,
    )
}

pub fn py_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|n| n != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

pub fn str_or_empty(v: Option<&Value>) -> String {
    v.filter(|v| py_truthy(v)).map(py_str).unwrap_or_default()
}

pub fn py_str(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        _ => py_repr(v),
    }
}

pub fn py_repr(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => py_repr_str(s),
        Value::Array(a) => format!("[{}]", a.iter().map(py_repr).collect::<Vec<_>>().join(", ")),
        Value::Object(o) => format!(
            "{{{}}}",
            o.iter()
                .map(|(k, v)| format!("{}: {}", py_repr_str(k), py_repr(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

pub fn py_repr_str(s: &str) -> String {
    let quote = if s.contains('\'') && !s.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::new();
    out.push(quote);
    for c in s.chars() {
        out.push_str(&repr_char(c, quote));
    }
    out.push(quote);
    out
}

fn repr_char(c: char, quote: char) -> String {
    match c {
        '\\' => "\\\\".into(),
        '\n' => "\\n".into(),
        '\r' => "\\r".into(),
        '\t' => "\\t".into(),
        c if c == quote => format!("\\{c}"),
        c if c.is_control() || (is_py_space(c) && c != ' ') => {
            let n = c as u32;
            if n <= 0xff {
                format!("\\x{n:02x}")
            } else {
                format!("\\u{n:04x}")
            }
        }
        _ => c.to_string(),
    }
}

pub fn floor_seconds(ms: f64) -> i64 {
    (ms / 1000.0).floor() as i64
}

pub fn format_minute(secs: i64, zone: &impl chrono::TimeZone) -> Option<String> {
    let moment = zone.timestamp_opt(secs, 0).single()?;
    let shift = chrono::Offset::fix(moment.offset());
    let local = moment.naive_utc().checked_add_offset(shift)?;
    Some(local.format("%Y-%m-%d %H:%M").to_string())
}
