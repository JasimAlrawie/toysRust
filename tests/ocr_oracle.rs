//! Compares the text of Text Extractor with PowerToys' own code, recorded by `oracle/ocr`.
use serde_json::Value;
use toysrust::ocr_text::*;

#[test]
fn matches_powertoys() {
    let mut rows = 0;
    for line in include_str!("data/ocr.jsonl").lines() {
        let v: Value = serde_json::from_str(line).unwrap();
        let word = |w: &Value| {
            let n = |i: usize| w[i].as_f64().unwrap();
            (w[0].as_str().unwrap().to_string(), Area::new(n(1), n(2), n(3), n(4)))
        };
        let lines: Vec<Line> = v[2].as_array().unwrap().iter().map(|l| Line { text: l[0].as_str().unwrap().into(), words: l[1].as_array().unwrap().iter().map(word).collect() }).collect();
        let s = Script { tag: v[0].as_str().unwrap(), rtl: v[1].as_bool().unwrap() };
        assert_eq!(document(&lines, s), v[3], "{line}");
        assert_eq!(single_line(&lines, s), v[4], "{line}");
        assert_eq!(table(&lines, s), v[5], "{line}");
        rows += 1;
    }
    assert!(rows == 1200, "recording is incomplete");
}
