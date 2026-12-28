//! A live session with the other end built from PowerToys' own files (`oracle/mwb`), on loopback.
//! `TOYSRUST_POWERTOYS=<checkout> cargo test --test mwb -- --ignored` (needs the .NET SDK).
#![cfg(windows)]
use std::{io::{BufRead, BufReader}, net::TcpStream, process::{Command, Stdio}};
use toysrust::mwb::wire::{self, Packet, kind};

#[test]
#[ignore = "builds oracle/mwb with the .NET SDK"]
fn talks_to_powertoys_own_code() {
    let (key, port) = ("abcdEFGH1234~!@#", "42201");
    let powertoys = std::env::var("TOYSRUST_POWERTOYS").unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/PowerToys").into());
    let mut other = Command::new("dotnet")
        .args(["run", "--project", concat!(env!("CARGO_MANIFEST_DIR"), "/oracle/mwb"), &format!("-p:PowerToys={powertoys}"), "--", "serve", port, key])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(other.stdout.take().unwrap()).lines().map(Result::unwrap);
    assert!(lines.any(|l| l == "ready"));

    let socket = TcpStream::connect(("127.0.0.1", port.parse::<u16>().unwrap())).unwrap();
    let (mut from, mut to) = wire::open(socket.try_clone().unwrap(), socket, true, false, key).unwrap();
    let magic = wire::magic_number(key);
    let mut hello = Packet::new(kind::HANDSHAKE);
    hello.set_src(42);
    hello.set_name("RUST");
    to.send(&hello.frame(magic)).unwrap();
    let answer = Packet::read(&mut from, magic).unwrap();
    assert_eq!((answer.kind(), answer.src(), answer.name().as_str()), (kind::HANDSHAKE, 7777, "CSHARP"));
    let mut mouse = Packet::new(kind::MOUSE);
    mouse.set_src(42);
    mouse.set_des(7777);
    mouse.set_x(123);
    mouse.set_y(456);
    mouse.set_mouse_flags(0x200);
    to.send(&mouse.frame(magic)).unwrap();
    assert_eq!(lines.next().unwrap(), "Handshake 42 RUST | Mouse 123 456 512");
    let key = Packet::read(&mut from, magic).unwrap();
    assert_eq!((key.kind(), key.src(), key.des(), key.vk(), key.key_flags()), (kind::KEYBOARD, 7777, 42, 65, 128));
    assert!(other.wait().unwrap().success());
}
