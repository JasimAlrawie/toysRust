//! Puts the icon, the version and the manifest in the program, with the resource compiler of LLVM-MinGW,
//! and packs the tables of languages (`assets/lang`).
use std::{env, fs, process::Command};

fn main() {
    println!("cargo::rerun-if-changed=assets");
    let dir = env::var("OUT_DIR").unwrap();
    for code in ["fr", "de", "it", "pt", "ja", "zh"] {
        let text = fs::read(format!("assets/lang/{code}.json")).unwrap_or_else(|_| b"{}".to_vec());
        fs::write(format!("{dir}/{code}.json.z"), miniz_oxide::deflate::compress_to_vec(&text, 10)).unwrap();
    }
    // PowerToys' own texts, by the name of the resource.
    for code in ["en", "es", "fr", "de", "it", "pt", "ja", "zh"] {
        let text = fs::read(format!("assets/strings/{code}.json")).unwrap_or_else(|_| b"{}".to_vec());
        fs::write(format!("{dir}/res-{code}.json.z"), miniz_oxide::deflate::compress_to_vec(&text, 10)).unwrap();
    }
    let out = format!("{dir}/toysrust.o");
    let done = Command::new("windres").args(["-I", "assets", "assets/toysrust.rc", "-O", "coff", "-o", &out]).status();
    assert!(done.is_ok_and(|s| s.success()), "windres failed: run `. ./env.sh` first (see README)");
    println!("cargo::rustc-link-arg={out}");
}
