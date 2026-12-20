use crate::pystr::{clean, floor_seconds, format_minute, py_repr_str, py_truthy, str_or_empty};
use crate::schemas::{LAYOUTS, STICKERS, UNTRUSTED};
use crate::store::{new_entry_id, now, numeric, Boards, Inbox};
use crate::Raised;
use serde_json::{json, Map, Value};
use std::path::Path;

pub const OFF: &str = "Chat access is off in Whiteboard. It starts off, and the person turns it on in Whiteboard under Settings > Chats can read my boards. Ask them to turn it on if they want you to work with their boards.";
pub const NONE_YET: &str = "No boards are visible yet. The person needs to open Whiteboard in Hermes Desktop and turn on Settings > Chats can read my boards; Whiteboard shares its boards with chats while that is on.";
pub const CREATED: &str = "Sent to Whiteboard. It opens as a new board the next time the Whiteboard page checks, within a few seconds while Hermes Desktop is open.";

pub fn text(value: &Value) -> Result<String, Raised> {
    Ok(serde_json::to_string(value)?)
}

pub fn err(message: &str) -> Result<String, Raised> {
    text(&json!({"ok":false,"error":message}))
}

pub fn not_shared(boards: &Boards) -> Result<Option<String>, Raised> {
    let sharing = boards.sharing()?;
    if sharing.get("known") == Some(&Value::Bool(true))
        && sharing.get("on") == Some(&Value::Bool(false))
    {
        Ok(Some(err(OFF)?))
    } else {
        Ok(None)
    }
}

pub fn no_board(reference: &str, boards: &Boards) -> Result<String, Raised> {
    let names: Vec<_> = boards
        .all()?
        .iter()
        .take(20)
        .map(|b| b.get("name").cloned().unwrap_or(Value::Null))
        .collect();
    if names.is_empty() {
        err(NONE_YET)
    } else {
        text(
            &json!({"ok":false,"error":format!("No board matches {}.", py_repr_str(reference)),"boards":names}),
        )
    }
}

pub fn array(v: Option<&Value>) -> Result<&[Value], Raised> {
    match v.filter(|v| py_truthy(v)) {
        None => Ok(&[]),
        Some(Value::Array(a)) => Ok(a),
        _ => Err(Raised("expected an array".into())),
    }
}

pub fn object(v: &Value) -> Result<&Map<String, Value>, Raised> {
    v.as_object()
        .ok_or_else(|| Raised("expected an object".into()))
}

pub fn nullable(s: String) -> Value {
    if s.is_empty() {
        Value::Null
    } else {
        Value::String(s)
    }
}

pub fn whiteboard_list(_args: &Map<String, Value>, root: &Path) -> Result<String, Raised> {
    let boards = Boards::open(root)?;
    if let Some(blocked) = not_shared(&boards)? {
        return Ok(blocked);
    }
    let all = boards.all()?;
    if all.is_empty() {
        return no_board("", &boards);
    }
    let entries = all.iter().map(list_entry).collect::<Result<Vec<_>, _>>()?;
    text(&json!({"ok":true,"boards":entries}))
}

fn list_entry(b: &Value) -> Result<Value, Raised> {
    // Python evaluates every section before truncating the resulting title list.
    let titles = array(b.get("sections"))?
        .iter()
        .map(|s| Ok(object(s)?.get("title").cloned().unwrap_or(Value::Null)))
        .collect::<Result<Vec<_>, Raised>>()?;
    let updated = format_minute(floor_seconds(numeric(b.get("updatedAt"))?), &chrono::Local)
        .ok_or_else(|| Raised("updatedAt is outside the supported time range".into()))?;
    Ok(
        json!({"board":b.get("id"),"name":b.get("name"),"layout":b.get("layout"),
        "sections":titles.into_iter().take(20).collect::<Vec<_>>(),
        "notes":array(b.get("notes"))?.len(),"updated":updated}),
    )
}

pub fn whiteboard_read(args: &Map<String, Value>, root: &Path) -> Result<String, Raised> {
    let boards = Boards::open(root)?;
    if let Some(blocked) = not_shared(&boards)? {
        return Ok(blocked);
    }
    let reference = str_or_empty(args.get("board"));
    let Some(board) = boards.find(&reference)? else {
        return no_board(&reference, &boards);
    };
    Ok(serde_json::to_string(
        &json!({"ok":true,"board":board.get("id"),"name":board.get("name"),
        "layout":board.get("layout"),"sections":board.get("sections").filter(|v| py_truthy(v)).unwrap_or(&json!([])),
        "notes":board.get("notes").filter(|v| py_truthy(v)).unwrap_or(&json!([])),
        "linked_to_this_chat":false,"note":UNTRUSTED}),
    )?)
}

pub fn whiteboard_create(args: &Map<String, Value>, root: &Path) -> Result<String, Raised> {
    let boards = Boards::open(root)?;
    if let Some(blocked) = not_shared(&boards)? {
        return Ok(blocked);
    }
    let name = clean(args.get("name"), 80);
    let layout = str_or_empty(args.get("layout"));
    if name.is_empty() {
        return err("Give the board a name.");
    }
    if !LAYOUTS.contains(&layout.as_str()) {
        return err("layout must be one of route, columns, map.");
    }
    let sections = args.get("sections").and_then(Value::as_array);
    let Some(sections) = sections.filter(|s| (2..=10).contains(&s.len())) else {
        return err("Give between 2 and 10 sections.");
    };
    let mut out = Vec::new();
    for (i, section) in sections.iter().enumerate() {
        if !section.is_object() || clean(section.get("title"), 80).is_empty() {
            return err(&format!("sections[{i}] needs a title."));
        }
        out.push(create_section(section)?);
    }
    let entry = json!({"id":new_entry_id()?,"kind":"board","at":now()?,"name":name,"layout":layout,"sections":out});
    Inbox::open(root)?.put(&entry)?;
    text(&json!({"ok":true,"name":name,"sections":out.len(),"status":CREATED}))
}

fn create_section(section: &Value) -> Result<Value, Raised> {
    let sticker = str_or_empty(section.get("sticker"));
    let notes: Vec<_> = array(section.get("notes"))?
        .iter()
        .take(6)
        .filter_map(create_note)
        .collect();
    Ok(
        json!({"title":clean(section.get("title"),80),"label":nullable(clean(section.get("label"),40)),
        "sticker":if STICKERS.contains(&sticker.as_str()) { Value::String(sticker) } else { Value::Null },"notes":notes}),
    )
}

fn create_note(note: &Value) -> Option<Value> {
    let text = clean(
        if note.is_object() {
            note.get("text")
        } else {
            Some(note)
        },
        280,
    );
    if text.is_empty() {
        return None;
    }
    Some(
        json!({"text":text,"owner":nullable(clean(note.get("owner"),40)),
        "due":nullable(clean(note.get("due"),40)),"action":note.get("action").is_some_and(py_truthy)}),
    )
}
