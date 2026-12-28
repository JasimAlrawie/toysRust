//! What a console asks of the program: it answers and leaves, touching nothing.
use std::process::Command;

fn output(args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_toysrust")).args(args).output().unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn help_and_version_are_printed() {
    assert_eq!(output(&["--version"]).trim(), concat!("ToysRust ", env!("CARGO_PKG_VERSION")));
    assert!(output(&["--help"]).contains("--settings-dir"));
}
