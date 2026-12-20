use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use tempfile::tempdir;
use whiteboard_rs::store::*;

struct FailingWriter {
    mode: u8,
    writes: usize,
    flushes: usize,
    bytes: Vec<u8>,
}
impl std::io::Write for FailingWriter {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.writes += 1;
        if self.mode == 0 || (self.mode == 1 && bytes == b"\n") {
            return Err(std::io::Error::other("fixture write failure"));
        }
        self.bytes.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.flushes += 1;
        Err(std::io::Error::other("fixture flush failure"))
    }
}
#[test]
fn rpc_io_and_lossy_utf8() {
    let input = b"{\"id\":\"\xff\",\"method\":\"ping\"}\n{\"id\":2,\"method\":\"ping\"}\n";
    let mut output = Vec::new();
    whiteboard_rs::rpc::run(&input[..], &mut output);
    let got: Vec<Value> = String::from_utf8(output)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(
        got,
        json!([{"jsonrpc":"2.0","id":"�","result":{}},{"jsonrpc":"2.0","id":2,"result":{}}])
            .as_array()
            .unwrap()
            .clone()
    );
    for mode in 0..=2 {
        let mut writer = FailingWriter {
            mode,
            writes: 0,
            flushes: 0,
            bytes: Vec::new(),
        };
        whiteboard_rs::rpc::run(&input[..], &mut writer);
        assert_eq!(writer.flushes, usize::from(mode == 2));
        if mode == 0 {
            assert_eq!(writer.writes, 1);
        }
        assert!(!String::from_utf8_lossy(&writer.bytes).contains("\"id\":2"));
    }
}

#[test]
fn list_and_no_board_caps() {
    use whiteboard_rs::tools::{whiteboard_list, whiteboard_read};
    let root = tempdir().unwrap();
    Boards::open(root.path()).unwrap();
    for i in 0..22 {
        put(
            root.path(),
            &format!("b{i:02}.json"),
            &json!({"id":format!("b{i:02}"),"name":i,"updatedAt":0,"sections":vec![json!({"title":i});22]}),
        );
    }
    let out: Value =
        serde_json::from_str(&whiteboard_list(&serde_json::Map::new(), root.path()).unwrap())
            .unwrap();
    assert_eq!(out["boards"].as_array().unwrap().len(), 22);
    assert_eq!(
        out["boards"][0],
        json!({"board":"b00","name":0,"layout":null,"sections":vec![0;20],"notes":0,"updated":"1970-01-01 00:00"})
    );
    let out: Value = serde_json::from_str(
        &whiteboard_read(json!({"board":"missing"}).as_object().unwrap(), root.path()).unwrap(),
    )
    .unwrap();
    assert_eq!(out["boards"], json!((0..20).collect::<Vec<_>>()));
    put(
        root.path(),
        "b00.json",
        &json!({"id":"b00","sections":null,"notes":null}),
    );
    let out: Value = serde_json::from_str(
        &whiteboard_read(json!({"board":"b00"}).as_object().unwrap(), root.path()).unwrap(),
    )
    .unwrap();
    assert_eq!(out["sections"], json!([]));
    assert_eq!(out["notes"], json!([]));
    let mut bad = vec![json!({}); 20];
    bad.push(json!(1));
    put(root.path(), "b00.json", &json!({"id":"b00","sections":bad}));
    assert!(whiteboard_list(&serde_json::Map::new(), root.path()).is_err());
}

fn put(root: &Path, file: &str, v: &Value) {
    write_json(&root.join("boards").join(file), v).unwrap();
}

#[test]
fn board_id_pattern() {
    for s in ["a".into(), "A_b-9".into(), "x".repeat(64)] {
        assert!(matches_board_id(&s));
    }
    for s in [
        "".into(),
        "x".repeat(65),
        "a b".into(),
        "a.b".into(),
        "é".into(),
        "a/".into(),
        "[".into(),
        "`".into(),
        ":".into(),
        "{".into(),
    ] {
        assert!(!matches_board_id(&s));
    }
}

#[test]
fn entry_id_shape() {
    let mut ids = HashSet::new();
    for _ in 0..50 {
        let id = new_entry_id().unwrap();
        assert_eq!(id.len(), 13);
        assert!(id.starts_with('w'));
        assert!(id
            .chars()
            .skip(1)
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)));
        assert!(ids.insert(id));
    }
    let now = now().unwrap();
    assert!(
        (now - std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs_f64())
        .abs()
            < 1.0
    );
}

#[test]
fn sort_rules() {
    let sorted = sort_boards(vec![
        json!({"id":"a","updatedAt":5}),
        json!({"id":"b","updatedAt":5}),
        json!({"id":"c","updatedAt":9}),
    ])
    .unwrap();
    assert_eq!(
        sorted
            .iter()
            .map(|b| b["id"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["c", "a", "b"]
    );
    let sorted = sort_boards(vec![
        json!({"updatedAt":true}),
        json!({"updatedAt":null}),
        json!({"updatedAt":2}),
    ])
    .unwrap();
    assert_eq!(
        sorted,
        vec![
            json!({"updatedAt":2}),
            json!({"updatedAt":true}),
            json!({"updatedAt":null})
        ]
    );
    for bad in [json!("5"), json!([1]), json!({"a":1})] {
        assert!(sort_boards(vec![json!({"updatedAt":bad})]).is_err());
    }
    for v in [
        Value::Null,
        json!(false),
        json!(0),
        json!(""),
        json!([]),
        json!({}),
    ] {
        assert_eq!(numeric(Some(&v)).unwrap(), 0.0);
    }
    assert_eq!(numeric(None).unwrap(), 0.0);
    assert_eq!(numeric(Some(&json!(true))).unwrap(), 1.0);
    assert_eq!(numeric(Some(&json!(-9))).unwrap(), -9.0);
}

#[test]
fn data_dir_rules() {
    let mut env = HashMap::new();
    env.insert("HOME", "h");
    assert_eq!(
        data_dir(&|k| env.get(k).map(|s| s.to_string())),
        Path::new("h/.hermes/plugin-data/whiteboard")
    );
    env.insert("HERMES_HOME", "r");
    assert_eq!(
        data_dir(&|k| env.get(k).map(|s| s.to_string())),
        Path::new("r/plugin-data/whiteboard")
    );
    env.insert("WHITEBOARD_DATA_DIR", "w");
    assert_eq!(
        data_dir(&|k| env.get(k).map(|s| s.to_string())),
        Path::new("w")
    );
    env.insert("WHITEBOARD_DATA_DIR", "");
    assert_eq!(
        data_dir(&|k| env.get(k).map(|s| s.to_string())),
        Path::new("r/plugin-data/whiteboard")
    );
    env.insert("HERMES_HOME", "");
    assert_eq!(
        data_dir(&|k| env.get(k).map(|s| s.to_string())),
        Path::new("h/.hermes/plugin-data/whiteboard")
    );
    env.insert("HOME", "");
    assert_eq!(
        data_dir(&|k| env.get(k).map(|s| s.to_string())),
        Path::new("./.hermes/plugin-data/whiteboard")
    );
    assert_eq!(
        data_dir(&|_| None),
        Path::new("./.hermes/plugin-data/whiteboard")
    );
}

#[test]
fn find_rules() {
    let root = tempdir().unwrap();
    let b = Boards::open(root.path()).unwrap();
    for (file, value) in [
        ("a.json", json!({"id":"a","name":"Alpha","updatedAt":1})),
        ("b.json", json!({"id":"b","name":"Alpine","updatedAt":3})),
        ("n.json", json!({"id":"n","name":null,"updatedAt":2})),
        ("s.json", json!({"id":"zzz","name":"Stem"})),
    ] {
        put(root.path(), file, &value);
    }
    for (reference, id) in [
        ("  ALPHA ", "a"),
        ("alpi", "b"),
        ("none", "n"),
        ("s", "zzz"),
        ("Al", "b"),
    ] {
        if reference == "Al" {
            assert!(b.find(reference).unwrap().is_none());
        } else {
            assert_eq!(b.find(reference).unwrap().unwrap()["id"], id);
        }
    }
    for s in ["alp", "", "   ", "zzz?", "Stem extra"] {
        assert!(b.find(s).unwrap().is_none());
    }
    assert!(b.get("../a").unwrap().is_none());
    put(root.path(), "noid.json", &json!({"name":"No id"}));
    assert_eq!(b.find("noid").unwrap(), Some(json!({"name":"No id"})));
    put(root.path(), "empty.json", &json!({}));
    assert!(b.find("empty").unwrap().is_none());
    put(root.path(), "array.json", &json!([]));
    assert!(b.get("array").unwrap().is_none());
    put(root.path(), "missing.json", &json!({"id":"m"}));
    assert!(b.find("nonexistent").unwrap().is_none());
}

#[test]
fn all_and_sharing() {
    let root = tempdir().unwrap();
    let b = Boards::open(root.path()).unwrap();
    assert_eq!(b.sharing().unwrap(), json!({"known":false,"on":false}));
    for s in ["[]", "bad", "null", "1", "\"x\""] {
        fs::write(root.path().join("sharing.json"), s).unwrap();
        assert_eq!(b.sharing().unwrap(), json!({"known":false,"on":false}));
    }
    for (on, expected) in [
        (json!(0), false),
        (json!("no"), true),
        (json!([]), false),
        (json!({"a":1}), true),
    ] {
        write_json(&root.path().join("sharing.json"), &json!({"on":on,"at":42})).unwrap();
        assert_eq!(
            b.sharing().unwrap(),
            json!({"known":true,"on":expected,"at":42})
        );
    }
    for (file, value) in [
        ("b.json", json!({"id":"b","updatedAt":5})),
        ("a.json", json!({"id":"a","updatedAt":5})),
        (".c.json", json!({"id":"c","updatedAt":9})),
        ("d.json", json!({"id":""})),
        ("x.txt", json!({"id":"x"})),
        ("empty.json", json!({})),
        ("n.json", json!([1])),
    ] {
        put(root.path(), file, &value);
    }
    fs::create_dir(b.dir.join("dir.json")).unwrap();
    fs::write(b.dir.join("bad.json"), "bad").unwrap();
    assert_eq!(
        b.all().unwrap(),
        vec![
            json!({"id":"c","updatedAt":9}),
            json!({"id":"a","updatedAt":5}),
            json!({"id":"b","updatedAt":5})
        ]
    );
    put(
        root.path(),
        "err.json",
        &json!({"id":"err","updatedAt":"5"}),
    );
    assert!(!b.all().unwrap_err().to_string().is_empty());
    assert!(!b.find("absent").unwrap_err().to_string().is_empty());
    assert!(b.find("a").unwrap().is_some()); // Direct hits do not sort other boards.
}

#[test]
fn io_rules_and_errors() {
    let root = tempdir().unwrap();
    let path = root.path().join("value.json");
    let value = json!({"é":"data","a":[1,false,null]});
    write_json(&path, &value).unwrap();
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        serde_json::to_string(&value).unwrap()
    );
    assert_eq!(read_json(&path).unwrap(), value);
    assert!(!root.path().join(".value.json.tmp").exists());
    assert_eq!(
        read_json(&root.path().join("missing")).unwrap(),
        Value::Null
    );
    fs::write(&path, [0xff]).unwrap();
    assert_eq!(read_json(&path).unwrap(), Value::Null);
    assert!(write_json(Path::new("/"), &value).is_err());
    assert!(write_json(&root.path().join("absent/x"), &value).is_err());
    assert!(Boards::open(&path).is_err());
    assert!(Inbox::open(&path).is_err());
    let b = Boards::open(root.path()).unwrap();
    fs::remove_dir(&b.dir).unwrap();
    assert!(b.all().is_err());
    assert_eq!(
        Inbox::open(root.path())
            .unwrap()
            .put(&json!({}))
            .unwrap_err()
            .to_string(),
        "missing entry id"
    );
    let io = whiteboard_rs::Raised::from(std::io::Error::other("fixture error"));
    assert_eq!(io.to_string(), "fixture error");
    let json_error = serde_json::from_str::<Value>("!").unwrap_err();
    let expected = json_error.to_string();
    assert_eq!(
        whiteboard_rs::Raised::from(json_error).to_string(),
        expected
    );
}

#[test]
fn inbox_retains_new_file() {
    let root = tempdir().unwrap();
    let inbox = Inbox::open(root.path()).unwrap();
    // All pre-existing files are future-dated: new entry is oldest, but protected.
    for i in 0..55 {
        let path = inbox.dir.join(format!("w{i:012}.json"));
        write_json(&path, &json!({"seed":i})).unwrap();
        fs::File::open(path)
            .unwrap()
            .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(4_000_000_000 + i))
            .unwrap();
    }
    fs::write(inbox.dir.join("other.json"), "{}").unwrap();
    fs::write(inbox.dir.join("wkeep.txt"), "{}").unwrap();
    let entry = json!({"id":"wffffffffffff","value":42});
    inbox.put(&entry).unwrap();
    assert_eq!(
        read_json(&inbox.dir.join("wffffffffffff.json")).unwrap(),
        entry
    );
    assert_eq!(fs::read_dir(&inbox.dir).unwrap().count(), 52);
    assert!(!inbox.dir.join("w000000000005.json").exists());
    assert!(inbox.dir.join("w000000000006.json").exists());
    assert!(inbox.dir.join("other.json").exists());
    assert!(inbox.dir.join("wkeep.txt").exists());
}
