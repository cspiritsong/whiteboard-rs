use chrono::Utc;
use serde_json::{json, Value};
use std::path::Path;
use whiteboard_rs::pystr::*;
use whiteboard_rs::{propose::whiteboard_propose, tools::whiteboard_create};

type Tool = fn(&serde_json::Map<String, Value>, &Path) -> Result<String, whiteboard_rs::Raised>;
fn invoke(tool: Tool, root: &Path, args: &Value) -> Value {
    serde_json::from_str(&tool(args.as_object().unwrap(), root).unwrap()).unwrap()
}
fn saved(root: &Path) -> Value {
    let path = std::fs::read_dir(root.join("inbox"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    whiteboard_rs::store::read_json(&path).unwrap()
}

#[test]
fn proposal_success_and_boundaries() {
    let root = tempfile::tempdir().unwrap();
    whiteboard_rs::store::Boards::open(root.path()).unwrap();
    whiteboard_rs::store::write_json(&root.path().join("boards/b.json"), &json!({"id":"b","name":null,"sections":[{"title":"A"},{"title":null}],"notes":[{"id":"n1","text":"  hello   world "},{}]})).unwrap();
    let args = json!({"board":"b","summary":"S".repeat(201),
        "notes":vec![json!({"text":"é".repeat(281),"section":"a","sticker":"rocket","reason":"R".repeat(301)});20],
        "groups":vec![json!({"title":"G".repeat(81),"notes":["","n1",null],"sticker":"flag","reason":"r"});8],
        "actions":vec![json!({"text":"a","owner":"O".repeat(41),"due":"D".repeat(41),"section":"None","reason":"r"});10],
        "results":vec![json!({"note":"n1","text":format!("  {}  ","a  ".repeat(600)),"headline":"H".repeat(81),"reason":"r"});10]});
    let reply = invoke(whiteboard_propose, root.path(), &args);
    assert_eq!(
        reply,
        json!({"ok":true,"sent":{"notes":20,"groups":8,"actions":10,"results":10},"status":"Waiting for review on the board None in Whiteboard. Nothing has changed yet: the person accepts or skips each change."})
    );
    let e = saved(root.path());
    assert_eq!(e["summary"], "S".repeat(200));
    assert_eq!(
        e["notes"],
        json!(vec![
            json!({"text":"é".repeat(280),"section":"a","sticker":"rocket","reason":"R".repeat(300)});
            20
        ])
    );
    assert_eq!(
        e["groups"],
        json!(vec![
            json!({"title":"G".repeat(80),"notes":["n1","None"],"sticker":"flag","reason":"r"});
            8
        ])
    );
    assert_eq!(
        e["actions"],
        json!(vec![
            json!({"text":"a","owner":"O".repeat(40),"due":"D".repeat(40),"section":"None","reason":"r"});
            10
        ])
    );
    assert_eq!(
        e["results"],
        json!(vec![
            json!({"note":"n1","noteText":"hello world","headline":"H".repeat(80),"text":"a  ".repeat(500),"reason":"r"});
            10
        ])
    );
    std::fs::remove_dir_all(root.path().join("inbox")).unwrap();
    let reply = invoke(
        whiteboard_propose,
        root.path(),
        &json!({"board":"b","summary":"x","groups":[{"title":"G","notes":vec!["n1";25],"reason":"r"}],"actions":[{"text":"x","reason":"r"}],"results":[{"note":"None","text":"x","reason":"r"}]}),
    );
    assert_eq!(
        reply["sent"],
        json!({"notes":0,"groups":1,"actions":1,"results":1})
    );
    let e = saved(root.path());
    assert_eq!(
        e["groups"],
        json!([{"title":"G","notes":vec!["n1";24],"sticker":null,"reason":"r"}])
    );
    assert_eq!(
        e["actions"],
        json!([{"text":"x","owner":null,"due":null,"section":null,"reason":"r"}])
    );
    assert_eq!(
        e["results"],
        json!([{"note":"None","noteText":"","headline":null,"text":"x","reason":"r"}])
    );
}

#[test]
fn more_proposal_checks() {
    let root = tempfile::tempdir().unwrap();
    whiteboard_rs::store::Boards::open(root.path()).unwrap();
    whiteboard_rs::store::write_json(
        &root.path().join("boards/b.json"),
        &json!({"id":"b","notes":[],"sections":[]}),
    )
    .unwrap();
    for (field, max) in [
        ("notes", 20),
        ("groups", 8),
        ("actions", 10),
        ("results", 10),
        ("status", 20),
    ] {
        let mut args = json!({"board":"b","summary":"x"});
        args[field] = json!(vec![json!({}); max + 1]);
        assert_eq!(invoke(whiteboard_propose,root.path(),&args)["error"],"Too much at once: at most 20 notes, 8 groups, 10 actions, 10 results and 20 status marks.");
    }
    let reply = invoke(
        whiteboard_propose,
        root.path(),
        &json!({"board":"b","summary":"x","notes":vec![json!(null);20],"groups":[null]}),
    );
    assert_eq!(reply["problems"].as_array().unwrap().len(), 20);
    assert_eq!(reply["problems"][19], "notes[19] is not an object");
    for board in [
        json!({"id":"b","notes":[1]}),
        json!({"id":"b","sections":[false]}),
    ] {
        whiteboard_rs::store::write_json(&root.path().join("boards/b.json"), &board).unwrap();
        assert!(whiteboard_propose(
            json!({"board":"b","summary":"x","notes":[{}]})
                .as_object()
                .unwrap(),
            root.path()
        )
        .is_err());
    }
    assert!(!root.path().join("inbox").exists());
}

#[test]
fn create_boundaries() {
    for count in [2, 10] {
        let root = tempfile::tempdir().unwrap();
        let sections = vec![
            json!({"title":"T".repeat(81),"label":"L".repeat(41),"sticker":"spark","notes":vec![json!({"text":"x".repeat(281),"owner":"O".repeat(41),"due":"D".repeat(41),"action":false});7]});
            count
        ];
        let reply = invoke(
            whiteboard_create,
            root.path(),
            &json!({"name":"N".repeat(81),"layout":"route","sections":sections}),
        );
        assert_eq!(reply["name"], "N".repeat(80));
        assert_eq!(reply["sections"], count);
        let e = saved(root.path());
        assert_eq!(
            e["sections"],
            json!(vec![
                json!({"title":"T".repeat(80),"label":"L".repeat(40),"sticker":"spark","notes":vec![json!({"text":"x".repeat(280),"owner":"O".repeat(40),"due":"D".repeat(40),"action":false});6]});
                count
            ])
        );
    }
    let root = tempfile::tempdir().unwrap();
    for sections in [
        json!(null),
        json!({}),
        json!(true),
        json!("ab"),
        json!(vec![json!({"title":"x"}); 11]),
    ] {
        assert_eq!(
            invoke(
                whiteboard_create,
                root.path(),
                &json!({"name":"x","layout":"map","sections":sections})
            ),
            json!({"ok":false,"error":"Give between 2 and 10 sections."})
        );
    }
    assert_eq!(
        invoke(
            whiteboard_create,
            root.path(),
            &json!({"name":"x","layout":"map","sections":[false,{}]})
        ),
        json!({"ok":false,"error":"sections[0] needs a title."})
    );
    assert!(!root.path().join("inbox").exists());
}

#[test]
fn space_set() {
    assert_eq!(
        clean(Some(&json!("a\u{1c}b\u{1d}c\u{1e}d\u{1f}e")), 99),
        "a b c d e"
    );
    assert_eq!(py_strip("\u{1f} x \u{1c}"), "x");
    for code in 0..=0x10ffff {
        if let Some(c) = char::from_u32(code) {
            let expected = matches!(code, 9..=13 | 0x1c..=0x20 | 0x85 | 0xa0 | 0x1680 | 0x2000..=0x200a | 0x2028 | 0x2029 | 0x202f | 0x205f | 0x3000);
            assert_eq!(is_py_space(c), expected, "U+{code:04x}");
        }
    }
}

#[test]
fn cut_rules() {
    for (s, n, expected) in [
        ("éééé", 2, "éé"),
        ("a😀b", 2, "a😀"),
        ("ab cd", 3, "ab "),
        ("  a \t\n b  ", 50, "a b"),
        ("xyz", 0, ""),
    ] {
        assert_eq!(clean(Some(&json!(s)), n), expected);
    }
    assert_eq!(cut("é x", 2), "é ");
    assert_eq!(cut("abc", 10), "abc");
    assert_eq!(clean(None, 40), "");
}

#[test]
fn str_or_empty_table() {
    let rows = [
        (Value::Null, ""),
        (json!(false), ""),
        (json!(0), ""),
        (json!(0.0), ""),
        (json!(""), ""),
        (json!([]), ""),
        (json!({}), ""),
        (json!(true), "True"),
        (json!(42), "42"),
        (json!(-7), "-7"),
        (json!("hello"), "hello"),
    ];
    for (value, expected) in rows {
        assert_eq!(str_or_empty(Some(&value)), expected);
    }
    assert_eq!(str_or_empty(None), "");
    for v in [json!(1.5), json!([1]), json!({"a":1})] {
        assert!(!str_or_empty(Some(&v)).is_empty());
    }
}

#[test]
fn py_str_table() {
    for (value, expected) in [
        (Value::Null, "None"),
        (json!(false), "False"),
        (json!(true), "True"),
        (json!(12), "12"),
        (json!(-4), "-4"),
        (json!("x"), "x"),
        (json!([]), "[]"),
        (json!({}), "{}"),
        (json!([true, null, "x"]), "[True, None, 'x']"),
        (json!({"a":false}), "{'a': False}"),
    ] {
        assert_eq!(py_str(&value), expected);
    }
    assert_eq!(py_repr(&json!("abc")), "'abc'");
}

#[test]
fn truth_table() {
    for v in [
        Value::Null,
        json!(false),
        json!(0),
        json!(0.0),
        json!(-0.0),
        json!(""),
        json!([]),
        json!({}),
    ] {
        assert!(!py_truthy(&v), "{v}");
    }
    for v in [
        json!(true),
        json!(1),
        json!(-1),
        json!(0.1),
        json!("0"),
        json!("false"),
        json!([0]),
        json!({"a":1}),
    ] {
        assert!(py_truthy(&v), "{v}");
    }
}

#[test]
fn repr_table() {
    for (input, expected) in [
        ("abc", "'abc'"),
        ("it's", "\"it's\""),
        ("say \"hi\"", "'say \"hi\"'"),
        ("a'b\"c", "'a\\'b\"c'"),
        ("\\", "'\\\\'"),
        ("\n", "'\\n'"),
        ("\r", "'\\r'"),
        ("\t", "'\\t'"),
        ("\u{1}", "'\\x01'"),
        ("\u{a0}", "'\\xa0'"),
        ("\u{2003}", "'\\u2003'"),
        ("é", "'é'"),
        ("\u{7f}\u{85}", "'\\x7f\\x85'"),
        (" ", "' '"),
    ] {
        assert_eq!(py_repr_str(input), expected, "{input:?}");
    }
}

#[test]
fn time_floor() {
    for (ms, secs) in [
        (1700000000999.0, 1700000000),
        (-1.0, -1),
        (-1000.0, -1),
        (-1001.0, -2),
        (0.0, 0),
        (999.0, 0),
        (1000.0, 1),
    ] {
        assert_eq!(floor_seconds(ms), secs);
    }
    assert_eq!(
        format_minute(1700000000, &Utc).as_deref(),
        Some("2023-11-14 22:13")
    );
    assert_eq!(format_minute(-1, &Utc).as_deref(), Some("1969-12-31 23:59"));
    assert_eq!(format_minute(0, &Utc).as_deref(), Some("1970-01-01 00:00"));
}

#[test]
fn gregorian_boundaries() {
    // Independent incremental calendar checks exercise every month, leap rule and era.
    let mut days: i64 = -135140; // 1600-01-01 relative to 1970-01-01.
    for year in 1600..=2401 {
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        for month in 1..=12 {
            let count = match month {
                2 => {
                    if leap {
                        29
                    } else {
                        28
                    }
                }
                4 | 6 | 9 | 11 => 30,
                _ => 31,
            };
            for day in [1, count] {
                let seconds = (days + i64::from(day - 1)) * 86400 + 17 * 3600 + 43 * 60 + 59;
                let expected = format!("{year:04}-{month:02}-{day:02} 17:43");
                assert_eq!(format_minute(seconds, &Utc), Some(expected));
            }
            days += i64::from(count);
        }
    }
}
