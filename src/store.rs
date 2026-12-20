use crate::pystr::{py_str, py_strip, py_truthy};
use crate::Raised;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn data_dir(env: &dyn Fn(&str) -> Option<String>) -> PathBuf {
    let nonempty = |key| env(key).filter(|s| !s.is_empty() && !s.contains("${"));
    if let Some(root) = nonempty("WHITEBOARD_DATA_DIR") {
        return PathBuf::from(root);
    }
    let home = nonempty("HERMES_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(nonempty("HOME").unwrap_or_else(|| ".".into())).join(".hermes")
        });
    home.join("plugin-data").join("whiteboard")
}

pub fn matches_board_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}

pub fn numeric(v: Option<&Value>) -> Result<f64, Raised> {
    match v.filter(|v| py_truthy(v)) {
        None => Ok(0.0),
        Some(Value::Bool(true)) => Ok(1.0),
        Some(Value::Number(n)) => n.as_f64().ok_or_else(|| Raised("invalid number".into())),
        _ => Err(Raised("updatedAt is not a number".into())),
    }
}

pub fn sort_boards(boards: Vec<Value>) -> Result<Vec<Value>, Raised> {
    let mut keyed = boards
        .into_iter()
        .map(|b| Ok((numeric(b.get("updatedAt"))?, b)))
        .collect::<Result<Vec<_>, Raised>>()?;
    keyed.sort_by(|a, b| b.0.total_cmp(&a.0));
    Ok(keyed.into_iter().map(|(_, b)| b).collect())
}

pub fn new_entry_id() -> Result<String, Raised> {
    let digits = uuid::Uuid::new_v4().simple().to_string();
    Ok(format!("w{}", digits.chars().take(12).collect::<String>()))
}

pub fn now() -> Result<f64, Raised> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .map_err(|e| Raised(e.to_string()))
}

pub fn read_json(path: &Path) -> Result<Value, Raised> {
    Ok(fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(Value::Null))
}

pub fn write_json(path: &Path, value: &Value) -> Result<(), Raised> {
    let name = path
        .file_name()
        .ok_or_else(|| Raised("missing file name".into()))?
        .to_string_lossy();
    let tmp = path.with_file_name(format!(".{name}.tmp"));
    fs::write(&tmp, serde_json::to_string(value)?)?;
    fs::rename(tmp, path)?;
    Ok(())
}

pub struct Boards {
    pub dir: PathBuf,
}

impl Boards {
    pub fn open(root: &Path) -> Result<Self, Raised> {
        let dir = root.join("boards");
        fs::create_dir_all(&dir)?;
        Ok(Self { dir })
    }

    pub fn sharing(&self) -> Result<Value, Raised> {
        let path = self
            .dir
            .parent()
            .ok_or_else(|| Raised("missing parent".into()))?
            .join("sharing.json");
        let value = read_json(&path)?;
        if value.is_object() {
            Ok(
                json!({"known":true,"on":value.get("on").is_some_and(py_truthy),"at":value.get("at")}),
            )
        } else {
            Ok(json!({"known":false,"on":false}))
        }
    }

    pub fn get(&self, bid: &str) -> Result<Option<Value>, Raised> {
        if !matches_board_id(bid) {
            return Ok(None);
        }
        let value = read_json(&self.dir.join(format!("{bid}.json")))?;
        Ok(value.is_object().then_some(value))
    }

    pub fn all(&self) -> Result<Vec<Value>, Raised> {
        let mut paths = fs::read_dir(&self.dir)?.collect::<Result<Vec<_>, _>>()?;
        paths.sort_by_key(|p| p.file_name());
        let mut boards = Vec::new();
        for path in paths {
            if path.file_name().to_string_lossy().ends_with(".json") {
                let value = read_json(&path.path())?;
                if value.is_object() && value.get("id").is_some_and(py_truthy) {
                    boards.push(value);
                }
            }
        }
        sort_boards(boards)
    }

    pub fn find(&self, reference: &str) -> Result<Option<Value>, Raised> {
        let reference = py_strip(reference);
        if reference.is_empty() {
            return Ok(None);
        }
        if let Some(hit) = self.get(reference)?.filter(py_truthy) {
            return Ok(Some(hit));
        }
        let boards = self.all()?;
        let low = reference.to_lowercase();
        let name =
            |b: &Value| py_strip(&b.get("name").map(py_str).unwrap_or_default()).to_lowercase();
        if let Some(hit) = boards.iter().find(|b| name(b) == low) {
            return Ok(Some(hit.clone()));
        }
        let mut starts = boards.into_iter().filter(|b| name(b).starts_with(&low));
        let first = starts.next();
        Ok(if starts.next().is_none() { first } else { None })
    }
}

pub struct Inbox {
    pub dir: PathBuf,
}

impl Inbox {
    pub fn open(root: &Path) -> Result<Self, Raised> {
        let dir = root.join("inbox");
        fs::create_dir_all(&dir)?;
        Ok(Self { dir })
    }

    pub fn put(&self, entry: &Value) -> Result<(), Raised> {
        let id = entry
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| Raised("missing entry id".into()))?;
        let written = self.dir.join(format!("{id}.json"));
        write_json(&written, entry)?;
        let mut files = Vec::new();
        for item in fs::read_dir(&self.dir)? {
            let item = item?;
            let name = item.file_name();
            let name = name.to_string_lossy();
            if name.starts_with('w') && name.ends_with(".json") {
                files.push((item.metadata()?.modified()?, item.path()));
            }
        }
        files.sort_by_key(|a| a.0);
        let remove = files.len().saturating_sub(50);
        for (_, path) in files
            .into_iter()
            .filter(|(_, p)| p != &written)
            .take(remove)
        {
            fs::remove_file(path)?;
        }
        Ok(())
    }
}
