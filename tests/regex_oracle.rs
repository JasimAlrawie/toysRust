//! Compares the regex engine with libc++'s std::wregex (see oracle/regex).
use toysrust::rename::regex::{Dialect, Regex};

#[test]
fn replaces_like_std_wregex() {
    let w = |s: &str| s.encode_utf16().collect::<Vec<u16>>();
    let (mut cases, mut bad) = (0, vec![]);
    for line in include_str!("data/regex.tsv").lines() {
        let [flags, pattern, format, text, expected] = line.split('\t').collect::<Vec<_>>()[..] else { panic!("{line}") };
        let got = match Regex::new(&w(pattern), Dialect::Std, flags.contains('i')) {
            Some(re) => String::from_utf16(&re.replace(&w(text), &w(format), !flags.contains('g')).unwrap()).unwrap(),
            None => "!".into(),
        };
        cases += 1;
        if got != expected { bad.push(format!("{line}\n  got {got}")); }
    }
    assert!(cases > 1500);
    assert!(bad.is_empty(), "{} of {cases} differ:\n{}", bad.len(), bad[..bad.len().min(25)].join("\n"));
}
