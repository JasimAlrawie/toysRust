//! Compares Cursor Wrap with PowerToys' own code, recorded by `oracle/wrap/build.sh`.
use serde_json::Value;
use toysrust::{input::wrap::*, zones::Rect};

#[test]
fn matches_powertoys() {
    let (mut wraps, mut moves) = (0, 0);
    for line in include_str!("data/wrap.jsonl").lines() {
        let v: Value = serde_json::from_str(line).unwrap();
        let ints = |v: &Value| v.as_array().unwrap().iter().map(|n| n.as_i64().unwrap() as i32).collect::<Vec<_>>();
        let desktop = Desktop::new(v["monitors"].as_array().unwrap().iter().map(&ints).map(|m| Rect::new(m[0], m[1], m[2], m[3])).collect());
        let mode = [Mode::Both, Mode::Vertical, Mode::Horizontal][v["mode"].as_u64().unwrap() as usize];
        let (mut wrap, mut last) = (Wrap::default(), None);
        for step in v["path"].as_array().unwrap() {
            let s = ints(step);
            let (at, to) = ((s[0], s[1]), (s[2], s[3]));
            let (lx, ly) = last.replace(at).unwrap_or(at);
            let got = wrap.moved(&desktop, s[4] as usize, at, (at.0 - lx, at.1 - ly), mode);
            assert_eq!(got.unwrap_or(at), to, "at {at:?} coming from {:?} in {}, mode {mode:?}", (lx, ly), v["monitors"]);
            moves += 1;
            wraps += (at != to) as i32;
        }
    }
    println!("{moves} moves, {wraps} wraps");
    assert!(moves == 9000 && wraps > 2000, "recording is incomplete");
}
