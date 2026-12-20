use crate::pystr::{clean, cut, py_repr, py_repr_str, py_str, py_strip, str_or_empty};
use crate::schemas::STICKERS;
use crate::store::{new_entry_id, now, Boards, Inbox};
use crate::tools::{array, err, no_board, not_shared, nullable, object, text};
use crate::Raised;
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub const STATUS: &str = "Nothing was sent. Status goes on a note without review, so only the chat a board is linked to can report it, and this board is not linked to this chat. The person links a board from its boards menu in Whiteboard. Results, notes and action items can still be proposed.";

struct BoardFacts {
    known: HashSet<String>,
    sections: HashSet<String>,
    note_text: HashMap<String, String>,
}

impl BoardFacts {
    fn read(board: &Value) -> Result<Self, Raised> {
        let mut known = HashSet::new();
        let mut note_text = HashMap::new();
        for n in array(board.get("notes"))? {
            let n = object(n)?;
            let id = py_str(n.get("id").unwrap_or(&Value::Null));
            known.insert(id.clone());
            note_text.insert(id, str_or_empty(n.get("text")));
        }
        let mut sections = HashSet::new();
        for s in array(board.get("sections"))? {
            sections.insert(
                py_strip(&object(s)?.get("title").map(py_str).unwrap_or_default()).to_lowercase(),
            );
        }
        Ok(Self {
            known,
            sections,
            note_text,
        })
    }
}

pub fn whiteboard_propose(args: &Map<String, Value>, root: &Path) -> Result<String, Raised> {
    let boards = Boards::open(root)?;
    if let Some(blocked) = not_shared(&boards)? {
        return Ok(blocked);
    }
    let reference = str_or_empty(args.get("board"));
    let Some(board) = boards.find(&reference)? else {
        return no_board(&reference, &boards);
    };
    let summary = clean(args.get("summary"), 200);
    if summary.is_empty() {
        return err("Add a one-line summary of what these changes do.");
    }
    let inputs =
        ["notes", "groups", "actions", "results", "status"].map(|key| array(args.get(key)));
    let inputs = inputs.into_iter().collect::<Result<Vec<_>, _>>()?;
    if inputs.iter().all(|a| a.is_empty()) {
        return err("Nothing to propose: give notes, groups, actions, results or status.");
    }
    if inputs
        .iter()
        .zip([20, 8, 10, 10, 20])
        .any(|(a, max)| a.len() > max)
    {
        return err("Too much at once: at most 20 notes, 8 groups, 10 actions, 10 results and 20 status marks.");
    }
    if inputs.last().is_some_and(|a| !a.is_empty()) {
        return err(STATUS);
    }
    let facts = BoardFacts::read(&board)?;
    let mut problems = Vec::new();
    let mut inputs = inputs.into_iter();
    let notes = check_notes(inputs.next().unwrap_or_default(), &facts, &mut problems);
    let groups = check_groups(inputs.next().unwrap_or_default(), &facts, &mut problems)?;
    let actions = check_actions(inputs.next().unwrap_or_default(), &facts, &mut problems);
    let results = check_results(inputs.next().unwrap_or_default(), &facts, &mut problems);
    if !problems.is_empty() {
        return text(
            &json!({"ok":false,"error":"Nothing was sent. Fix these and call whiteboard_propose again.","problems":problems.into_iter().take(20).collect::<Vec<_>>()}),
        );
    }
    let entry = json!({"id":new_entry_id()?,"kind":"proposal","at":now()?,"board":board.get("id"),
        "boardName":board.get("name"),"summary":summary,"notes":notes,"groups":groups,"actions":actions,"results":results});
    Inbox::open(root)?.put(&entry)?;
    text(
        &json!({"ok":true,"sent":{"notes":notes.len(),"groups":groups.len(),"actions":actions.len(),"results":results.len()},
        "status":format!("Waiting for review on the board {} in Whiteboard. Nothing has changed yet: the person accepts or skips each change.",py_repr(board.get("name").unwrap_or(&Value::Null)))}),
    )
}

fn problem_item<'a>(
    v: &'a Value,
    at: &str,
    problems: &mut Vec<String>,
) -> Option<&'a Map<String, Value>> {
    match v.as_object() {
        Some(o) => Some(o),
        None => {
            problems.push(format!("{at} is not an object"));
            None
        }
    }
}

fn reason_bad(reason: &str) -> Option<String> {
    reason
        .is_empty()
        .then(|| "add a short reason the person can read".into())
}

fn section_bad(section: &str, facts: &BoardFacts) -> Option<String> {
    (!section.is_empty() && !facts.sections.contains(&section.to_lowercase()))
        .then(|| format!("no section {}", py_repr_str(section)))
}

fn sticker_bad(sticker: &str) -> Option<String> {
    (!sticker.is_empty() && !STICKERS.contains(&sticker))
        .then(|| format!("unknown sticker {}", py_repr_str(sticker)))
}

fn check_notes(input: &[Value], facts: &BoardFacts, problems: &mut Vec<String>) -> Vec<Value> {
    let mut out = Vec::new();
    for (i, item) in input.iter().enumerate() {
        let at = format!("notes[{i}]");
        let Some(item) = problem_item(item, &at, problems) else {
            continue;
        };
        let text = clean(item.get("text"), 280);
        let reason = clean(item.get("reason"), 300);
        let section = clean(item.get("section"), 80);
        let sticker = str_or_empty(item.get("sticker"));
        let bad = if text.is_empty() {
            Some("empty text".into())
        } else {
            reason_bad(&reason)
                .or_else(|| section_bad(&section, facts))
                .or_else(|| sticker_bad(&sticker))
        };
        if let Some(bad) = bad {
            problems.push(format!("{at}: {bad}"));
        } else {
            out.push(json!({"text":text,"section":nullable(section),"sticker":nullable(sticker),"reason":reason}));
        }
    }
    out
}

fn check_groups(
    input: &[Value],
    facts: &BoardFacts,
    problems: &mut Vec<String>,
) -> Result<Vec<Value>, Raised> {
    let mut out = Vec::new();
    for (i, item) in input.iter().enumerate() {
        let at = format!("groups[{i}]");
        let Some(item) = problem_item(item, &at, problems) else {
            continue;
        };
        let title = clean(item.get("title"), 80);
        let ids = array(item.get("notes"))?
            .iter()
            .map(py_str)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>();
        let reason = clean(item.get("reason"), 300);
        let missing = ids.iter().find(|id| !facts.known.contains(*id));
        let sticker = str_or_empty(item.get("sticker"));
        let bad = group_bad(&title, &ids, missing, &reason, &sticker);
        if let Some(bad) = bad {
            problems.push(format!("{at}: {bad}"));
        } else {
            out.push(json!({"title":title,"notes":ids.into_iter().take(24).collect::<Vec<_>>(),"sticker":nullable(sticker),"reason":reason}));
        }
    }
    Ok(out)
}

fn group_bad(
    title: &str,
    ids: &[String],
    missing: Option<&String>,
    reason: &str,
    sticker: &str,
) -> Option<String> {
    if title.is_empty() {
        Some("give the group a title".into())
    } else if ids.len() < 2 {
        Some("a group needs at least two note ids".into())
    } else if let Some(id) = missing {
        Some(format!(
            "no note {} (use ids from whiteboard_read)",
            py_repr_str(id)
        ))
    } else {
        reason_bad(reason).or_else(|| sticker_bad(sticker))
    }
}

fn check_actions(input: &[Value], facts: &BoardFacts, problems: &mut Vec<String>) -> Vec<Value> {
    let mut out = Vec::new();
    for (i, item) in input.iter().enumerate() {
        let at = format!("actions[{i}]");
        let Some(item) = problem_item(item, &at, problems) else {
            continue;
        };
        let text = clean(item.get("text"), 280);
        let reason = clean(item.get("reason"), 300);
        let section = clean(item.get("section"), 80);
        let bad = if text.is_empty() {
            Some("empty text".into())
        } else {
            reason_bad(&reason).or_else(|| section_bad(&section, facts))
        };
        if let Some(bad) = bad {
            problems.push(format!("{at}: {bad}"));
        } else {
            out.push(json!({"text":text,"owner":nullable(clean(item.get("owner"),40)),"due":nullable(clean(item.get("due"),40)),"section":nullable(section),"reason":reason}));
        }
    }
    out
}

fn check_results(input: &[Value], facts: &BoardFacts, problems: &mut Vec<String>) -> Vec<Value> {
    let mut out = Vec::new();
    for (i, item) in input.iter().enumerate() {
        let at = format!("results[{i}]");
        let Some(item) = problem_item(item, &at, problems) else {
            continue;
        };
        let note = str_or_empty(item.get("note"));
        let text = cut(py_strip(&str_or_empty(item.get("text"))), 1500);
        let reason = clean(item.get("reason"), 300);
        let bad = if !facts.known.contains(&note) {
            Some(format!(
                "no note {} (use ids from whiteboard_read)",
                py_repr_str(&note)
            ))
        } else if text.is_empty() {
            Some("empty text".into())
        } else {
            reason_bad(&reason)
        };
        if let Some(bad) = bad {
            problems.push(format!("{at}: {bad}"));
        } else {
            out.push(json!({"note":note,"noteText":clean(facts.note_text.get(&note).map(|s| Value::String(s.clone())).as_ref(),80),
                "headline":nullable(clean(item.get("headline"),80)),"text":text,"reason":reason}));
        }
    }
    out
}
