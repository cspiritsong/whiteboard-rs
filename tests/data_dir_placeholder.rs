use std::collections::HashMap;
use std::path::PathBuf;
use whiteboard_rs::store::data_dir;

fn dir(pairs: &[(&str, &str)]) -> PathBuf {
    let env: HashMap<String, String> = pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    data_dir(&|k| env.get(k).cloned())
}

#[test]
fn an_unexpanded_data_dir_placeholder_is_ignored() {
    let got = dir(&[
        ("WHITEBOARD_DATA_DIR", "${WHITEBOARD_DATA_DIR}"),
        ("HERMES_HOME", "/h"),
    ]);
    assert_eq!(got, PathBuf::from("/h/plugin-data/whiteboard"));
}

#[test]
fn an_unexpanded_hermes_home_placeholder_falls_to_home() {
    let got = dir(&[("HERMES_HOME", "${HERMES_HOME}"), ("HOME", "/u")]);
    assert_eq!(got, PathBuf::from("/u/.hermes/plugin-data/whiteboard"));
}

#[test]
fn an_unexpanded_home_placeholder_falls_to_the_current_folder() {
    let got = dir(&[("HOME", "${HOME}")]);
    assert_eq!(got, PathBuf::from("./.hermes/plugin-data/whiteboard"));
}

#[test]
fn a_path_with_a_dollar_sign_and_no_brace_is_kept() {
    let got = dir(&[("WHITEBOARD_DATA_DIR", "/tmp/a$b")]);
    assert_eq!(got, PathBuf::from("/tmp/a$b"));
}
