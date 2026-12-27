use super::{config, keys::DISABLED, store::*};
use serde_json::{Value, json};

fn ids() -> impl FnMut() -> String {
    let mut n = 0;
    move || {
        n += 1;
        format!("id{n}")
    }
}

fn map(from: &[u32], to: To) -> Mapping {
    Mapping { from: from.to_vec(), to, app: String::new(), exact: false, alone: false }
}
fn keys(k: &[u32]) -> To {
    To::Keys(k.to_vec())
}
fn entry(m: Mapping) -> Entry {
    Entry { m, active: true, ids: vec![] }
}

fn sample() -> Value {
    json!({
        "remapKeys": {"inProcess": [{"originalKeys": "20", "newRemapKeys": "17"}, {"originalKeys": "162", "newRemapKeys": "65"}, {"originalKeys": "163", "newRemapKeys": "65"}, {"originalKeys": "x"}]},
        "remapKeysToText": {"inProcess": [{"originalKeys": "112", "unicodeText": "hi"}]},
        "remapShortcuts": {"global": [{"originalKeys": "17;65", "exactMatch": true, "newRemapKeys": "260;66"},
            {"originalKeys": "260;80", "operationType": 1, "runProgramFilePath": "C:\\a.exe", "runProgramStartWindowType": 2, "unicodeText": "*Unsupported*"}],
            "appSpecific": [{"originalKeys": "17;66", "newRemapKeys": "67", "targetApp": "notepad.exe"}]},
        "other": 1
    })
}

#[test]
fn a_saved_configuration_means_the_same_to_the_engine() {
    let file = sample();
    let entries = load(&file, &Value::Null, "default", ids());
    // Both Ctrl keys are one entry, and the line that says nothing is not one.
    assert_eq!(entries.len(), 6);
    assert_eq!(entries.iter().find(|e| e.m.from == [0x11]).unwrap().ids.len(), 2);
    let mut saved = file.clone();
    save_config(&entries, &mut saved);
    let parse = |v: &Value| format!("{:?}", config::parse(v, &mut Default::default()));
    let (a, b) = (config::parse(&file, &mut Default::default()), config::parse(&saved, &mut Default::default()));
    assert_eq!((a.keys.len(), a.global.len(), a.apps.len()), (b.keys.len(), b.global.len(), b.apps.len()), "{}", parse(&saved));
    assert_eq!(load(&saved, &Value::Null, "default", ids()).iter().map(|e| &e.m).collect::<Vec<_>>(), entries.iter().map(|e| &e.m).collect::<Vec<_>>());
    assert_eq!(saved["other"], 1);
    assert!(saved["remapKeys"]["inProcess"].as_array().unwrap().contains(&json!({"originalKeys": "x"})), "what cannot be read stays");
}

#[test]
fn disabled_mappings_live_in_the_editor_settings() {
    let mut file = sample();
    let mut editor = json!({"SortOrder": 1, "ShortcutSettingsDictionary": {"other-profile": {"Shortcut": {"OriginalKeys": "65", "TargetKeys": "66"}, "Profiles": ["work"], "IsActive": true}}});
    let mut entries = load(&file, &editor, "default", ids());
    let caps = entries.iter().position(|e| e.m.from == [20]).unwrap();
    entries[caps].active = false;
    save_editor(&mut entries, &mut editor, "default", ids());
    save_config(&entries, &mut file);
    assert!(!file["remapKeys"]["inProcess"].to_string().contains("\"20\""));
    let again = load(&file, &editor, "default", ids());
    assert_eq!(again.iter().filter(|e| !e.active).map(|e| e.m.from.clone()).collect::<Vec<_>>(), [vec![20]]);
    assert_eq!(again.len(), 6);
    assert_eq!(editor["SortOrder"], 1);
    assert_eq!(editor["ProfileDictionary"]["work"], json!(["other-profile"]));
    // Deleting removes it, and leaves what belongs to other profiles.
    let mut again = again;
    again.retain(|e| e.active);
    save_editor(&mut again, &mut editor, "default", ids());
    assert_eq!(load(&file, &editor, "default", ids()).len(), 5);
    assert!(editor["ShortcutSettingsDictionary"]["other-profile"].is_object());
}

#[test]
fn the_checks_of_the_original() {
    use Problem::*;
    let check = |m: Mapping, others: &[Entry]| validate(&m, others, None);
    assert_eq!(check(map(&[], keys(&[65])), &[]), Err(NoKeys));
    assert_eq!(check(map(&[65], keys(&[])), &[]), Err(NoTarget));
    assert_eq!(check(map(&[17, 16], keys(&[65])), &[]), Err(ModifiersOnly));
    assert_eq!(check(map(&[65, 66], keys(&[65])), &[]), Err(NoModifier));
    assert_eq!(check(map(&[162, 17, 65], keys(&[65])), &[]), Err(RepeatedModifier));
    assert_eq!(check(map(&[17, 65, 66, 67], keys(&[65])), &[]), Err(TooLong));
    assert_eq!(check(map(&[17, 65, 66], keys(&[68])), &[]), Ok(()));
    assert_eq!(check(map(&[260, 76], keys(&[65])), &[]), Err(WinL));
    assert_eq!(check(map(&[17, 18, 46], keys(&[65])), &[]), Err(CtrlAltDel));
    assert_eq!(check(map(&[65], keys(&[65])), &[]), Err(Itself));
    assert_eq!(check(map(&[162], keys(&[17])), &[]), Err(Itself));
    assert_eq!(check(map(&[162], keys(&[163])), &[]), Ok(()));
    assert_eq!(check(map(&[65], keys(&[DISABLED])), &[]), Ok(()));
    assert_eq!(check(map(&[17, 65], keys(&[17, DISABLED])), &[]), Err(DisableInShortcut));
    assert_eq!(check(map(&[65], To::Text(String::new())), &[]), Err(NoText));
    assert_eq!(check(map(&[65], To::Uri("https://example.com".into())), &[]), Err(NeedsShortcut));

    let used = [entry(map(&[17], keys(&[65]))), entry(map(&[17, 65], keys(&[66])))];
    assert_eq!(check(map(&[17], keys(&[66])), &used), Err(Duplicate));
    assert_eq!(check(map(&[162], keys(&[66])), &used), Err(ConflictingModifier));
    assert_eq!(check(map(&[162, 65], keys(&[66])), &used), Err(ConflictingModifier));
    assert_eq!(check(map(&[17, 16, 65], keys(&[66])), &used), Ok(()));
    let mine = Mapping { app: "a.exe".into(), ..map(&[17, 65], keys(&[66])) };
    assert_eq!(check(mine, &used), Ok(()), "another program is not a duplicate");
    assert_eq!(validate(&map(&[17], keys(&[66])), &used, Some(0)), Ok(()), "editing itself");
}

#[test]
fn keys_that_can_no_longer_be_typed() {
    let mut all = vec![entry(map(&[65], keys(&[66]))), entry(map(&[66], keys(&[67])))];
    assert_eq!(orphans(&all), [65]);
    all.push(entry(map(&[17, 68], keys(&[65]))));
    assert!(orphans(&all).is_empty());
}
