//! Puts the icon, the version and the manifest in the program, with the resource compiler of LLVM-MinGW.
use std::{env, process::Command};

fn main() {
    println!("cargo::rerun-if-changed=assets");
    let out = format!("{}/toysrust.o", env::var("OUT_DIR").unwrap());
    let done = Command::new("windres").args(["-I", "assets", "assets/toysrust.rc", "-O", "coff", "-o", &out]).status();
    assert!(done.is_ok_and(|s| s.success()), "windres failed: run `. ./env.sh` first (see README)");
    println!("cargo::rustc-link-arg={out}");
}
