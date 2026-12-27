//! Compares the search and the index of Shortcut Guide with PowerToys' own code, recorded by
//! `oracle/shortcuts/build.sh`.
use serde_json::Value;
use toysrust::shortcuts::*;

fn key_name(vk: u32) -> String {
    format!("VK {vk}")
}

#[test]
fn finds_the_same_shortcuts() {
    let mut checked = 0;
    for line in include_str!("data/shortcuts.jsonl").lines() {
        let v: Value = serde_json::from_str(line).unwrap();
        let chord = |c: &Value| {
            let on = |i: usize| c[i].as_bool().unwrap();
            Chord { win: on(0), ctrl: on(1), alt: on(2), shift: on(3), keys: c[4].as_array().unwrap().iter().map(|k| k.as_str().unwrap().into()).collect() }
        };
        let entry = Entry { name: v[0].as_str().unwrap().into(), description: v[1].as_str().map(Into::into), recommended: false, chords: v[2].as_array().unwrap().iter().map(chord).collect() };
        assert_eq!(matches(&entry, v[3].as_str().unwrap(), &key_name), v[4].as_bool().unwrap(), "{line}");
        checked += 1;
    }
    assert_eq!(checked, 2500);
}

/// Manifests with only their headers, taken back from the recorded index, give the same file again.
#[test]
fn writes_the_same_index() {
    let expected = include_str!("data/shortcuts_index.yml").replace("\r\n", "\n");
    let index = parse_yaml(&expected).unwrap();
    let mut manifests = vec![];
    for item in index["Index"].as_array().unwrap() {
        let filter = item["WindowFilter"].as_str().unwrap();
        for app in item["Apps"].as_array().unwrap() {
            manifests.push(format!("PackageName: {}\nWindowFilter: \"{filter}\"\nBackgroundProcess: {}\nShortcuts:\n", app.as_str().unwrap(), item["BackgroundProcess"].as_str().unwrap()));
        }
    }
    assert!(manifests.len() > 30);
    assert_eq!(make_index(manifests.iter().rev().map(String::as_str)).replace("\r\n", "\n"), expected);
}
