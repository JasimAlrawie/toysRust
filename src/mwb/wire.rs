//! What goes over the network, byte for byte as Mouse Without Borders does it: the 32 or 64 byte
//! packages (`DATA.cs`), their checksum and magic number (`SocketStuff.cs`, `Encryption.cs`) and the
//! authenticated encrypted stream around them (`AuthenticatedStream.cs`).
use std::io::{self, Read, Write};
use windows::Win32::Security::Cryptography::*;

pub const SMALL: usize = 32;
pub const BIG: usize = 64;
/// `ID.ALL`.
pub const ALL: u32 = 255;
pub const NONE: u32 = 0;

/// `PackageType`.
pub mod kind {
    pub const HI: u8 = 2;
    pub const HELLO: u8 = 3;
    pub const BYE_BYE: u8 = 4;
    pub const HEARTBEAT: u8 = 20;
    pub const AWAKE: u8 = 21;
    pub const HIDE_MOUSE: u8 = 50;
    pub const HEARTBEAT_EX: u8 = 51;
    pub const HEARTBEAT_EX_L2: u8 = 52;
    pub const HEARTBEAT_EX_L3: u8 = 53;
    pub const CLIPBOARD: u8 = 69;
    pub const CLIPBOARD_DRAG_DROP: u8 = 70;
    pub const CLIPBOARD_DRAG_DROP_END: u8 = 71;
    pub const EXPLORER_DRAG_DROP: u8 = 72;
    pub const CLIPBOARD_CAPTURE: u8 = 73;
    pub const CLIPBOARD_DRAG_DROP_OPERATION: u8 = 75;
    pub const CLIPBOARD_DATA_END: u8 = 76;
    pub const MACHINE_SWITCHED: u8 = 77;
    pub const CLIPBOARD_ASK: u8 = 78;
    pub const CLIPBOARD_PUSH: u8 = 79;
    pub const NEXT_MACHINE: u8 = 121;
    pub const KEYBOARD: u8 = 122;
    pub const MOUSE: u8 = 123;
    pub const CLIPBOARD_TEXT: u8 = 124;
    pub const CLIPBOARD_IMAGE: u8 = 125;
    pub const HANDSHAKE: u8 = 126;
    pub const HANDSHAKE_ACK: u8 = 127;
    pub const MATRIX: u8 = 128;
    pub const MATRIX_SWAP: u8 = 2;
    pub const MATRIX_TWO_ROW: u8 = 4;
    pub const ERROR: u8 = 0xFE;
    pub const INVALID: u8 = 0xFF;
}

pub fn is_big(kind: u8) -> bool {
    use kind::*;
    matches!(kind, HELLO | AWAKE | HEARTBEAT | HEARTBEAT_EX | HANDSHAKE | HANDSHAKE_ACK | CLIPBOARD_PUSH | CLIPBOARD | CLIPBOARD_ASK | CLIPBOARD_IMAGE | CLIPBOARD_TEXT | CLIPBOARD_DATA_END)
        || (kind & MATRIX == MATRIX && kind < ERROR)
}

/// A `DATA`: the union of the original, by offsets.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Packet(pub [u8; BIG]);

macro_rules! field {
    ($get:ident, $set:ident, $at:literal, $ty:ty) => {
        pub fn $get(&self) -> $ty {
            <$ty>::from_le_bytes(self.0[$at..$at + size_of::<$ty>()].try_into().unwrap())
        }
        pub fn $set(&mut self, v: $ty) {
            self.0[$at..$at + size_of::<$ty>()].copy_from_slice(&v.to_le_bytes());
        }
    };
}

impl Packet {
    pub fn new(kind: u8) -> Self {
        let mut p = Packet([0; BIG]);
        p.0[0] = kind;
        p
    }
    pub fn kind(&self) -> u8 {
        self.0[0]
    }
    field!(id, set_id, 4, i32);
    field!(src, set_src, 8, u32);
    field!(des, set_des, 12, u32);
    field!(date_time, set_date_time, 16, i64);
    // MOUSEDATA
    field!(x, set_x, 16, i32);
    field!(y, set_y, 20, i32);
    field!(wheel, set_wheel, 24, i32);
    field!(mouse_flags, set_mouse_flags, 28, i32);
    // KEYBDDATA
    field!(vk, set_vk, 24, i32);
    field!(key_flags, set_key_flags, 28, i32);
    // `ClipboardPostAction`: 0 other, 1 desktop, 2 mspaint.
    field!(post_action, set_post_action, 16, i32);

    pub fn name(&self) -> String {
        String::from_utf8_lossy(&self.0[32..]).trim_matches(|c: char| c == '\0' || c.is_whitespace()).to_string()
    }
    /// ASCII padded with spaces; anything else becomes `?`, as `ASCIIEncoding` does.
    pub fn set_name(&mut self, name: &str) {
        let bytes = name.chars().map(|c| if c.is_ascii() { c as u8 } else { b'?' }).chain(std::iter::repeat(b' '));
        for (slot, b) in self.0[32..].iter_mut().zip(bytes) {
            *slot = b;
        }
    }
    pub fn size(&self) -> usize {
        if is_big(self.kind()) { BIG } else { SMALL }
    }
    /// `WriteMessageFrame`: magic number in bytes 2 and 3, checksum of the first 32 in byte 1.
    pub fn frame(&self, magic: u32) -> Vec<u8> {
        let mut b = self.0[..self.size()].to_vec();
        b[3] = (magic >> 24) as u8;
        b[2] = (magic >> 16) as u8;
        b[1] = b[2..SMALL].iter().fold(0u8, |a, &v| a.wrapping_add(v));
        b
    }
    /// `ReadMessageFrame` over a stream.
    pub fn read(from: &mut impl Read, magic: u32) -> io::Result<Self> {
        let mut p = Packet([0; BIG]);
        from.read_exact(&mut p.0[..SMALL])?;
        let sum = p.0[2..SMALL].iter().fold(0u8, |a, &v| a.wrapping_add(v));
        let got = u32::from(p.0[3]) << 24 | u32::from(p.0[2]) << 16;
        if got != magic & 0xFFFF_0000 || sum != p.0[1] {
            return Err(bad("invalid magic number or checksum"));
        }
        p.0[1..4].fill(0);
        if matches!(p.kind(), 0 | kind::INVALID | kind::ERROR) {
            return Err(bad("invalid message"));
        }
        if is_big(p.kind()) {
            from.read_exact(&mut p.0[SMALL..])?;
        }
        Ok(p)
    }
}

fn bad(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what)
}

fn nt(status: windows::Win32::Foundation::NTSTATUS) -> io::Result<()> {
    status.ok().map_err(io::Error::other)
}

pub fn random(to: &mut [u8]) {
    // Without a random source nothing here can be safe.
    nt(unsafe { BCryptGenRandom(None, to, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }).expect("system random generator");
}

fn sha512(data: &[u8]) -> [u8; 64] {
    let mut out = [0; 64];
    nt(unsafe { BCryptHash(BCRYPT_SHA512_ALG_HANDLE, None, data, &mut out) }).expect("SHA-512");
    out
}

/// `Get24BitHash`: the magic number both ends derive from the security key.
pub fn magic_number(key: &str) -> u32 {
    if key.is_empty() {
        return 0;
    }
    let mut bytes = [0u8; SMALL];
    bytes.iter_mut().zip(key.encode_utf16()).for_each(|(b, c)| *b = c as u8);
    let mut h = sha512(&bytes);
    for _ in 0..50_000 {
        h = sha512(&h);
    }
    (u32::from(h[0]) << 23).wrapping_add(u32::from(h[1]) << 16).wrapping_add(u32::from(h[63]) << 8).wrapping_add(u32::from(h[2]))
}

/// `CreateRandomKey`: 16 characters, one of each set in turn.
pub fn random_key() -> String {
    const SETS: [&[u8]; 4] = [b"abcdefghjkmnpqrstuvxyz", b"ABCDEFGHJKMNPQRSTUVXYZ", b"123456789", b"~!@#$%^*()_-+=:;<,>.?/\\|[]"];
    let mut bytes = [0u8; 16];
    random(&mut bytes);
    bytes.iter().enumerate().map(|(i, &r)| SETS[i % 4][r as usize % SETS[i % 4].len()] as char).collect()
}

pub fn key_is_valid(key: &str) -> bool {
    key.encode_utf16().count() >= 16 && !key.to_ascii_lowercase().starts_with("mwb-dpapi:")
}

const CHALLENGE: usize = 32;
const PROTOCOL: &[u8; 4] = b"MWB\x01";
pub const HELLO_SIZE: usize = 4 + 2 + CHALLENGE;
const TAG: usize = 16;
const MAX_PAYLOAD: usize = 16 * 1024;

/// One direction of AES-256-GCM, with its record counter as nonce.
struct Cipher {
    key: BCRYPT_KEY_HANDLE,
    sequence: u32,
}
// SAFETY: CNG key handles may be used from any thread, and each one is owned by one `Cipher`.
unsafe impl Send for Cipher {}
impl Drop for Cipher {
    fn drop(&mut self) {
        let _ = unsafe { BCryptDestroyKey(self.key) };
    }
}

impl Cipher {
    fn new(secret: &[u8]) -> io::Result<Self> {
        let mut key = BCRYPT_KEY_HANDLE::default();
        nt(unsafe { BCryptGenerateSymmetricKey(BCRYPT_AES_GCM_ALG_HANDLE, &mut key, None, secret, 0) })?;
        Ok(Self { key, sequence: 0 })
    }
    /// Encrypts or decrypts `data` with the next nonce; `header` is authenticated too.
    fn run(&mut self, encrypt: bool, header: &mut [u8; 2], data: &[u8], tag: &mut [u8; TAG]) -> io::Result<Vec<u8>> {
        if self.sequence == u32::MAX {
            return Err(io::Error::other("record limit reached"));
        }
        let mut nonce = [0u8; 12];
        nonce[8..].copy_from_slice(&self.sequence.to_be_bytes());
        self.sequence += 1;
        let info = BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
            cbSize: size_of::<BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO>() as u32,
            dwInfoVersion: BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO_VERSION,
            pbNonce: nonce.as_mut_ptr(),
            cbNonce: 12,
            pbAuthData: header.as_mut_ptr(),
            cbAuthData: 2,
            pbTag: tag.as_mut_ptr(),
            cbTag: TAG as u32,
            ..Default::default()
        };
        let mut out = vec![0u8; data.len()];
        let mut done = 0;
        let pad = Some(&info as *const _ as *const core::ffi::c_void);
        let f = if encrypt { BCryptEncrypt } else { BCryptDecrypt };
        let input = (!data.is_empty()).then_some(data);
        let output = (!data.is_empty()).then_some(&mut out[..]);
        nt(unsafe { f(self.key, input, pad, None, output, &mut done, Default::default()) })?;
        Ok(out)
    }
}

/// The sending half of an authenticated connection.
pub struct Sealed<W> {
    to: W,
    cipher: Cipher,
}

impl<W: Write> Sealed<W> {
    fn record(&mut self, data: &[u8]) -> io::Result<()> {
        let mut header = (data.len() as u16).to_be_bytes();
        let mut tag = [0; TAG];
        let body = self.cipher.run(true, &mut header, data, &mut tag)?;
        self.to.write_all(&[&header[..], &body, &tag].concat())
    }
    pub fn send(&mut self, data: &[u8]) -> io::Result<()> {
        data.chunks(MAX_PAYLOAD).try_for_each(|c| self.record(c))
    }
    /// `CompleteWriting`: an empty record says there is no more.
    pub fn complete(&mut self) -> io::Result<()> {
        self.record(&[])?;
        self.to.flush()
    }
    pub fn get_ref(&self) -> &W {
        &self.to
    }
}

/// The receiving half.
pub struct Opened<R> {
    from: R,
    cipher: Cipher,
    plain: Vec<u8>,
    at: usize,
    done: bool,
}

impl<R: Read> Opened<R> {
    fn record(&mut self) -> io::Result<Vec<u8>> {
        let mut header = [0; 2];
        self.from.read_exact(&mut header)?;
        let len = u16::from_be_bytes(header) as usize;
        if len > MAX_PAYLOAD {
            return Err(bad("unexpected record length"));
        }
        let mut body = vec![0; len];
        let mut tag = [0; TAG];
        self.from.read_exact(&mut body)?;
        self.from.read_exact(&mut tag)?;
        self.cipher.run(false, &mut header, &body, &mut tag).map_err(|_| bad("the peer record could not be verified"))
    }
    pub fn get_ref(&self) -> &R {
        &self.from
    }
}

impl<R: Read> Read for Opened<R> {
    fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
        if self.at == self.plain.len() && !self.done && !to.is_empty() {
            self.plain = self.record()?;
            self.at = 0;
            self.done = self.plain.is_empty();
        }
        let n = to.len().min(self.plain.len() - self.at);
        to[..n].copy_from_slice(&self.plain[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }
}

/// (client to server, server to client), from the pairing key and both hellos.
pub fn session_keys(key: &str, transcript: &[u8]) -> io::Result<([u8; 32], [u8; 32])> {
    let mut keys = [0u8; 64];
    nt(unsafe { BCryptDeriveKeyPBKDF2(BCRYPT_HMAC_SHA512_ALG_HANDLE, Some(key.as_bytes()), Some(transcript), 100_000, &mut keys, 0) })?;
    Ok((keys[..32].try_into().unwrap(), keys[32..].try_into().unwrap()))
}

/// `AuthenticatedStream.Open`. `clipboard` tells the two kinds of channel apart.
pub fn open<R: Read, W: Write>(mut from: R, mut to: W, client: bool, clipboard: bool, key: &str) -> io::Result<(Opened<R>, Sealed<W>)> {
    if key.trim().is_empty() {
        return Err(bad("pairing setup is required"));
    }
    let mut local = [0u8; HELLO_SIZE];
    local[..4].copy_from_slice(PROTOCOL);
    local[4] = clipboard as u8;
    local[5] = client as u8;
    random(&mut local[6..]);
    to.write_all(&local)?;
    to.flush()?;
    let mut remote = [0u8; HELLO_SIZE];
    from.read_exact(&mut remote)?;
    if &remote[..4] != PROTOCOL {
        return Err(io::Error::new(io::ErrorKind::Unsupported, "unsupported Mouse Without Borders protocol version"));
    }
    if remote[4] != local[4] || remote[5] != !client as u8 {
        return Err(bad("the connection channel or role does not match"));
    }
    let transcript = if client { [local, remote].concat() } else { [remote, local].concat() };
    let (up, down) = session_keys(key, &transcript)?;
    let (mine, theirs) = if client { (up, down) } else { (down, up) };
    let mut out = Sealed { to, cipher: Cipher::new(&mine)? };
    let mut into = Opened { from, cipher: Cipher::new(&theirs)?, plain: vec![], at: 0, done: false };
    // Record zero proves that the other end has the key.
    out.record(&[])?;
    out.to.flush()?;
    if !into.record()?.is_empty() {
        return Err(bad("expected connection confirmation"));
    }
    Ok((into, out))
}

/// Only for checking a recorded exchange.
#[cfg(test)]
pub(crate) fn opened<R: Read>(from: R, secret: &[u8; 32]) -> Opened<R> {
    Opened { from, cipher: Cipher::new(secret).unwrap(), plain: vec![], at: 0, done: false }
}

/// Against what PowerToys' own `DATA`, `Encryption` and `AuthenticatedStream` produced
/// (`oracle/mwb`, which recorded `tests/data/mwb.json`).
#[cfg(test)]
mod tests {
    use super::{kind::*, *};
    use serde_json::Value;

    fn vectors() -> Value {
        serde_json::from_str(include_str!("../../tests/data/mwb.json")).unwrap()
    }
    fn hex(v: &Value) -> Vec<u8> {
        let s = v.as_str().unwrap();
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }
    fn packet(kind: u8, id: i32, src: u32, des: u32) -> Packet {
        let mut p = Packet::new(kind);
        p.set_id(id);
        p.set_src(src);
        p.set_des(des);
        p
    }

    fn ours() -> Vec<(&'static str, Packet)> {
        let mut mouse = packet(MOUSE, 5, 0x0102_0304, 0x7A00_0001);
        mouse.set_x(65535); mouse.set_y(-100_007); mouse.set_wheel(-120); mouse.set_mouse_flags(0x020A);
        let mut keyboard = packet(KEYBOARD, 6, 11, ALL);
        keyboard.set_date_time(0x0102_0304_0506_0708); keyboard.set_vk(0x41); keyboard.set_key_flags(0x81);
        let mut handshake = packet(HANDSHAKE, 0, 42, NONE);
        handshake.set_name("DESKTOP-RUST");
        let mut heartbeat = packet(HEARTBEAT_EX, 7, 42, ALL);
        heartbeat.set_name("PC-2");
        let mut next = packet(NEXT_MACHINE, 8, 42, 9);
        next.set_x(100); next.set_y(200); next.set_wheel(77);
        let mut matrix = packet(MATRIX | MATRIX_SWAP | MATRIX_TWO_ROW, 9, 3, ALL);
        matrix.set_name("THIRD");
        let mut ask = packet(CLIPBOARD_ASK, 10, 42, 9);
        ask.set_post_action(1);
        ask.set_name("PC-2");
        vec![("mouse", mouse), ("keyboard", keyboard), ("handshake", handshake), ("heartbeat_ex", heartbeat), ("next_machine", next), ("matrix", matrix), ("clipboard_ask", ask)]
    }

    #[test]
    fn packages_and_frames_match_the_original() {
        let v = vectors();
        let magic = magic_number(v["key"].as_str().unwrap());
        for (name, p) in ours() {
            assert_eq!(p.0[..p.size()], hex(&v["packets"][name])[..], "{name}");
            let frame = hex(&v["frames"][name]);
            assert_eq!(p.frame(magic), frame, "{name}");
            let read = Packet::read(&mut &frame[..], magic).unwrap();
            assert_eq!(read, p, "{name}");
            assert!(Packet::read(&mut &frame[..], magic ^ 0x0001_0000).is_err());
        }
        assert_eq!(ours()[2].1.name(), "DESKTOP-RUST");
    }

    #[test]
    fn magic_numbers_match_the_original() {
        for (key, magic) in vectors()["magics"].as_object().unwrap() {
            assert_eq!(u64::from(magic_number(key)), magic.as_u64().unwrap(), "{key}");
        }
    }

    #[test]
    fn opens_a_session_recorded_from_the_original() {
        let v = vectors();
        let s = &v["stream"];
        let (client, server) = (hex(&s["client"]), hex(&s["server"]));
        let transcript = [&client[..HELLO_SIZE], &server[..HELLO_SIZE]].concat();
        assert_eq!(&client[..6], b"MWB\x01\x00\x01");
        assert_eq!(&server[..6], b"MWB\x01\x00\x00");
        let (up, down) = session_keys(v["key"].as_str().unwrap(), &transcript).unwrap();

        let mut from_client = opened(&client[HELLO_SIZE..], &up);
        assert!(from_client.record().unwrap().is_empty(), "confirmation");
        let mut all = vec![];
        from_client.read_to_end(&mut all).unwrap();
        let expected = [hex(&v["frames"]["handshake"]), hex(&s["big"])].concat();
        assert_eq!(all, expected);

        let mut from_server = opened(&server[HELLO_SIZE..], &down);
        assert!(from_server.record().unwrap().is_empty());
        let mut all = vec![];
        from_server.read_to_end(&mut all).unwrap();
        assert_eq!(all, b"welcome");
    }

    #[test]
    fn two_ends_talk_and_a_wrong_key_does_not() {
        let pair = |a: &'static str, b: &'static str| {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let to = listener.local_addr().unwrap();
            let server = std::thread::spawn(move || {
                let s = listener.accept().unwrap().0;
                let (mut from, mut to) = open(s.try_clone().unwrap(), s, false, false, b).ok()?;
                let mut data = vec![];
                from.read_to_end(&mut data).ok()?;
                to.send(&data).ok()?;
                to.complete().ok()?;
                Some(())
            });
            let s = std::net::TcpStream::connect(to).unwrap();
            let got = open(s.try_clone().unwrap(), s, true, false, a).and_then(|(mut from, mut to)| {
                to.send(&vec![7; 100_000])?;
                to.complete()?;
                let mut back = vec![];
                from.read_to_end(&mut back)?;
                Ok(back.len())
            });
            let _ = server.join();
            got
        };
        assert_eq!(pair("the same key here", "the same key here").unwrap(), 100_000);
        assert!(pair("the same key here", "a different key!").is_err());
    }

    #[test]
    fn random_keys_are_valid() {
        let key = random_key();
        assert!(key.len() == 16 && key_is_valid(&key) && key != random_key());
    }
}
