//! Reading and changing one property of a settings document in the shape PowerToys gave it.
use crate::settings::Hotkey;
use serde_json::{Map, Value, json};

fn object(v: &mut Value) -> &mut Map<String, Value> {
    if !v.is_object() {
        *v = json!({});
    }
    v.as_object_mut().unwrap()
}

/// Sets `properties.key` (a slash goes into an object). A value that is already there keeps being bare or `{"value": x}`; a new one
/// is wrapped if `wrap`. A shortcut keeps the fields we do not know about.
pub fn set(doc: &mut Value, key: &str, v: Value, wrap: bool) {
    let mut slot = object(doc).entry("properties").or_insert(Value::Null);
    for k in key.split('/') {
        slot = object(slot).entry(k).or_insert(Value::Null);
    }
    let slot = if slot.get("value").is_some() || (slot.is_null() && wrap) { object(slot).entry("value").or_insert(Value::Null) } else { slot };
    match v {
        Value::Object(fields) => object(slot).extend(fields),
        v => *slot = v,
    }
}

/// PowerToys' `HotkeySettings`. The name of the key is derived from the code, so it is left empty.
pub fn hotkey(h: Hotkey) -> Value {
    json!({"win": h.win, "ctrl": h.ctrl, "alt": h.alt, "shift": h.shift, "code": h.key, "key": ""})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_shapes_and_unknown_fields() {
        let mut d = json!({"name": "X", "extra": 1, "properties": {"a": {"value": 1, "note": 2}, "b": 3,
            "hk": {"value": {"win": true, "code": 1, "other": 9}}, "bare": {"win": true, "code": 2}}});
        set(&mut d, "a", json!(5), false);
        set(&mut d, "b", json!(6), true);
        set(&mut d, "c", json!(true), true);
        set(&mut d, "d", json!("x"), false);
        let h = Hotkey { ctrl: true, key: 65, ..Default::default() };
        set(&mut d, "hk", hotkey(h), false);
        set(&mut d, "bare", hotkey(h), true);
        let p = &d["properties"];
        assert_eq!(p["a"], json!({"value": 5, "note": 2}));
        assert_eq!((&p["b"], &p["c"], &p["d"]), (&json!(6), &json!({"value": true}), &json!("x")));
        assert_eq!(p["hk"]["value"], json!({"win": false, "code": 65, "other": 9, "ctrl": true, "alt": false, "shift": false, "key": ""}));
        assert_eq!((&p["bare"]["code"], &p["bare"].get("value")), (&json!(65), &None));
        assert_eq!((&d["name"], &d["extra"]), (&json!("X"), &json!(1)));
        let mut empty = Value::Null;
        set(&mut empty, "k", json!(1), true);
        set(&mut empty, "a/b", json!(true), false);
        assert_eq!(empty, json!({"properties": {"k": {"value": 1}, "a": {"b": true}}}));
    }
}
