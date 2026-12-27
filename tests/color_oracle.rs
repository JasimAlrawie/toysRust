//! Compares our color formatting with output recorded from PowerToys' C# code (see `oracle/`).
//! Set COLOR_ORACLE to a bigger recording to check more colors.
use toysrust::color::{Rgb, format};

#[test]
fn matches_powertoys() {
    let path = std::env::var("COLOR_ORACLE").unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/colors.tsv").into());
    let data = std::fs::read_to_string(path).unwrap();
    let mut lines = data.lines();
    let all = lines.next().unwrap();
    let (mut rows, mut wrong) = (0, vec![]);
    for line in lines {
        let mut f = line.split('\t');
        let (rgb, fmt, want) = (f.next().unwrap(), f.next().unwrap(), f.next().unwrap());
        let c: Vec<u8> = rgb.split(' ').map(|n| n.parse().unwrap()).collect();
        let got = format(Rgb(c[0], c[1], c[2]), if fmt == "*" { all } else { fmt });
        rows += 1;
        if got != want {
            wrong.push(format!("{rgb} {fmt}\n  want {want}\n  got  {got}"));
        }
    }
    assert!(rows > 900, "only {rows} rows");
    assert!(wrong.is_empty(), "{} of {rows} differ:\n{}", wrong.len(), wrong[..wrong.len().min(5)].join("\n"));
}

#[test]
fn does_not_fail_where_the_original_throws() {
    assert_eq!(format(Rgb(0, 0, 0), "%ReF"), "");
    assert_eq!(format(Rgb(0, 0, 0), "x%ReF"), "x");
}
