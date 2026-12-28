//! The connections (`SocketStuff.cs`): messages on the security port plus one, clipboard data on the
//! port itself. Threads only move bytes; what arrives is handed to whoever owns the `Net` as
//! `NetEvent`s, after calling `wake`.
use super::{clip, machines::same, wire::{self, Opened, Packet, Sealed, kind}};
use std::{
    fs, io::{self, Read},
    net::{IpAddr, Ipv4Addr, Ipv6Addr, Shutdown, SocketAddr, TcpListener, TcpStream, ToSocketAddrs},
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, atomic::{AtomicBool, Ordering}, mpsc::{self, Receiver, Sender}},
    thread,
    time::{Duration, Instant},
};

/// How long a machine is tried for before giving up.
const CONNECT: Duration = Duration::from_secs(30);
/// For the peer to prove it has the key and say who it is.
const SETUP: Duration = Duration::from_secs(10);
const CLIPBOARD_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Clone)]
pub struct Config {
    pub key: String,
    pub name: String,
    pub id: u32,
    /// Clipboard port; messages use the next one.
    pub port: u16,
    pub bind: Vec<IpAddr>,
    /// Where copied files are received, and where dropped ones are.
    pub inbox: PathBuf,
    pub drops: PathBuf,
    /// `Name2IP`: "name address" lines that add to DNS.
    pub name2ip: String,
    pub same_subnet: bool,
}

/// What goes to the other machines' clipboard when they ask.
#[derive(Clone, Default)]
pub enum Offer {
    #[default]
    Nothing,
    Text(Arc<Vec<u8>>),
    Image(Arc<Vec<u8>>),
    File(PathBuf),
    /// A file that cannot be sent, and why, as PowerToys says it.
    Refused(String),
}

/// What to do with the data once here (`ClipboardPostAction`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Post {
    Clipboard = 0,
    /// A file that was dragged: saved to the desktop folder.
    Desktop = 1,
    Mspaint = 2,
}

#[derive(Debug)]
pub enum Incoming {
    Text(Vec<u8>),
    Image(Vec<u8>),
    File(PathBuf, Post),
    Failed(String),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Resolving,
    Connecting,
    Connected,
    Error,
    InvalidKey,
    Timeout,
}

#[derive(Debug)]
pub enum NetEvent {
    Connected { conn: u32 },
    Packet { conn: u32, packet: Packet },
    Closed { name: String, id: u32, client: bool },
    Status(String, Status),
    Clipboard(Incoming),
}

#[derive(Clone)]
pub struct Peer {
    pub conn: u32,
    pub name: String,
    pub id: u32,
    pub client: bool,
    pub ip: IpAddr,
}

struct Conn {
    peer: Peer,
    socket: TcpStream,
    frames: Sender<Vec<u8>>,
}

struct Shared {
    cfg: Config,
    magic: u32,
    conns: Mutex<Vec<Conn>>,
    /// Addresses being connected to.
    pending: Mutex<Vec<(String, IpAddr)>>,
    offer: Mutex<Offer>,
    /// One clipboard is received at a time.
    receiving: Mutex<()>,
    closed: AtomicBool,
    next: Mutex<u32>,
    events: Sender<NetEvent>,
    wake: Box<dyn Fn() + Send + Sync>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Shared {
    fn closed(&self) -> bool {
        self.closed.load(Ordering::Relaxed)
    }
    fn tell(&self, ev: NetEvent) {
        if !self.closed() && self.events.send(ev).is_ok() {
            (self.wake)();
        }
    }
    fn client_to(&self, name: &str) -> Option<Peer> {
        lock(&self.conns).iter().find(|c| c.peer.client && same(&c.peer.name, name)).map(|c| c.peer.clone())
    }
}

pub struct Net {
    shared: Arc<Shared>,
    events: Receiver<NetEvent>,
    /// Where to knock so that the accepting threads notice they must end.
    listening: Vec<SocketAddr>,
    threads: Vec<thread::JoinHandle<()>>,
}

impl Net {
    pub fn start(cfg: Config, wake: impl Fn() + Send + Sync + 'static) -> io::Result<Self> {
        let (events, received) = mpsc::channel();
        let ports = [cfg.port.checked_add(1).ok_or(io::ErrorKind::InvalidInput)?, cfg.port];
        let mut listeners = vec![];
        for &ip in &cfg.bind {
            for (i, &port) in ports.iter().enumerate() {
                match TcpListener::bind((ip, port)) {
                    Ok(l) => listeners.push((l, i == 1)),
                    // A PC without IPv6 is fine with IPv4 alone.
                    Err(e) if ip.is_ipv6() && e.kind() != io::ErrorKind::AddrInUse => {}
                    Err(e) => return Err(e),
                }
            }
        }
        let magic = wire::magic_number(&cfg.key);
        let shared = Arc::new(Shared {
            magic, cfg, conns: Default::default(), pending: Default::default(), offer: Default::default(), receiving: Default::default(),
            closed: Default::default(), next: Default::default(), events, wake: Box::new(wake),
        });
        let (mut listening, mut threads) = (vec![], vec![]);
        for (listener, clipboard) in listeners {
            let mut at = listener.local_addr()?;
            if at.ip().is_unspecified() {
                at.set_ip(if at.is_ipv4() { Ipv4Addr::LOCALHOST.into() } else { Ipv6Addr::LOCALHOST.into() });
            }
            listening.push(at);
            let shared = shared.clone();
            threads.push(thread::spawn(move || accept(&shared, &listener, clipboard)));
        }
        Ok(Self { shared, events: received, listening, threads })
    }

    pub fn try_event(&self) -> Option<NetEvent> {
        self.events.try_recv().ok()
    }
    #[cfg(test)]
    pub fn wait_event(&self, ms: u64) -> Option<NetEvent> {
        self.events.recv_timeout(Duration::from_millis(ms)).ok()
    }
    pub fn peers(&self) -> Vec<Peer> {
        lock(&self.shared.conns).iter().map(|c| c.peer.clone()).collect()
    }
    pub fn peer(&self, conn: u32) -> Option<Peer> {
        lock(&self.shared.conns).iter().find(|c| c.peer.conn == conn).map(|c| c.peer.clone())
    }
    pub fn magic(&self) -> u32 {
        self.shared.magic
    }
    pub fn set_offer(&self, offer: Offer) {
        *lock(&self.shared.offer) = offer;
    }

    /// Queues a package on every connection that `to` accepts. Returns how many took it. Never blocks.
    pub fn send(&self, packet: &Packet, to: impl Fn(&Peer) -> bool) -> usize {
        let frame = packet.frame(self.shared.magic);
        lock(&self.shared.conns).iter().filter(|c| to(&c.peer) && c.frames.send(frame.clone()).is_ok()).count()
    }

    pub fn drop_conn(&self, conn: u32) {
        if let Some(c) = lock(&self.shared.conns).iter().find(|c| c.peer.conn == conn) {
            let _ = c.socket.shutdown(Shutdown::Both);
        }
    }

    /// Connects to a machine by name, unless already connected or trying.
    pub fn connect(&self, name: &str) {
        if self.shared.client_to(name).is_some() || lock(&self.shared.pending).iter().any(|p| same(&p.0, name)) {
            return;
        }
        let (shared, name) = (self.shared.clone(), name.to_string());
        thread::spawn(move || resolve_and_connect(&shared, &name));
    }

    /// Fetches the clipboard of a machine we are connected to as a client. False if there is none.
    pub fn pull(&self, name: &str, post: Post) -> bool {
        let Some(peer) = self.shared.client_to(name) else { return false };
        let shared = self.shared.clone();
        thread::spawn(move || clipboard_client(&shared, (peer.ip, shared.cfg.port).into(), &peer.name, false, post));
        true
    }

    /// Sends our clipboard to a machine that asked for it because it could not fetch it.
    pub fn push(&self, name: &str, post: Post) {
        let (shared, name) = (self.shared.clone(), name.to_string());
        thread::spawn(move || {
            let known = lock(&shared.conns).iter().find(|c| same(&c.peer.name, &name)).map(|c| c.peer.ip);
            let to = known.map(|ip| SocketAddr::from((ip, shared.cfg.port))).or_else(|| (name.as_str(), shared.cfg.port).to_socket_addrs().ok()?.next());
            if let Some(to) = to {
                clipboard_client(&shared, to, &name, true, post);
            }
        });
    }
}

impl Drop for Net {
    fn drop(&mut self) {
        self.shared.closed.store(true, Ordering::Relaxed);
        for c in lock(&self.shared.conns).drain(..) {
            let _ = c.socket.shutdown(Shutdown::Both);
        }
        for at in &self.listening {
            let _ = TcpStream::connect_timeout(at, Duration::from_millis(500));
        }
        // So that the ports are free for the next one.
        self.threads.drain(..).for_each(|t| drop(t.join()));
    }
}

fn accept(shared: &Arc<Shared>, listener: &TcpListener, clipboard: bool) {
    for socket in listener.incoming() {
        if shared.closed() {
            return;
        }
        let Ok(socket) = socket else { return };
        // shortcut: a thread per connection attempt, limited only by the pairing timeout.
        let shared = shared.clone();
        thread::spawn(move || {
            if clipboard {
                clipboard_server(&shared, socket);
            } else {
                let name = socket.peer_addr().map(|a| a.ip().to_string()).unwrap_or_default();
                message(&shared, socket, false, &name);
            }
        });
    }
}

type Channel = (Opened<TcpStream>, Sealed<TcpStream>);

fn authenticate(shared: &Shared, socket: &TcpStream, client: bool, clipboard: bool, timeout: Duration) -> io::Result<Channel> {
    socket.set_read_timeout(Some(timeout))?;
    socket.set_write_timeout(Some(timeout))?;
    socket.set_nodelay(true)?;
    wire::open(socket.try_clone()?, socket.try_clone()?, client, clipboard, &shared.cfg.key)
}

/// `OpenMessageConnection`: keys, then a `Handshake` package each way saying who we are.
fn identify(shared: &Shared, socket: &TcpStream, client: bool) -> io::Result<(Channel, Packet)> {
    let (mut from, mut to) = authenticate(shared, socket, client, false, SETUP)?;
    let mut hello = Packet::new(kind::HANDSHAKE);
    hello.set_src(shared.cfg.id);
    hello.set_name(&shared.cfg.name);
    to.send(&hello.frame(shared.magic))?;
    let peer = Packet::read(&mut from, shared.magic)?;
    if peer.kind() != kind::HANDSHAKE || matches!(peer.src(), wire::NONE | wire::ALL) || peer.name().is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "the peer did not identify itself"));
    }
    socket.set_read_timeout(None)?;
    socket.set_write_timeout(Some(Duration::from_secs(5)))?;
    Ok(((from, to), peer))
}

fn message(shared: &Arc<Shared>, socket: TcpStream, client: bool, wanted: &str) {
    let Ok(at) = socket.peer_addr() else { return };
    let ((mut from, to), hello) = match identify(shared, &socket, client) {
        Ok(v) => v,
        Err(e) => {
            if client {
                // The other end could not read what we sent, or we what it sent: the keys differ.
                let wrong = matches!(e.kind(), io::ErrorKind::InvalidData | io::ErrorKind::UnexpectedEof | io::ErrorKind::ConnectionReset);
                shared.tell(NetEvent::Status(wanted.into(), if wrong { Status::InvalidKey } else { Status::Error }));
            }
            return;
        }
    };
    let name = hello.name();
    if same(&name, &shared.cfg.name) || (client && shared.client_to(&name).is_some()) {
        return;
    }
    let (frames, queued) = mpsc::channel::<Vec<u8>>();
    let Ok(clone) = socket.try_clone() else { return };
    let conn = {
        let mut next = lock(&shared.next);
        *next += 1;
        *next
    };
    let peer = Peer { conn, name: name.clone(), id: hello.src(), client, ip: at.ip().to_canonical() };
    {
        let mut conns = lock(&shared.conns);
        if shared.closed() {
            return;
        }
        conns.push(Conn { peer, socket: clone, frames });
    }
    let writer = thread::spawn(move || {
        let mut to = to;
        while let Ok(frame) = queued.recv() {
            if to.send(&frame).is_err() {
                let _ = to.get_ref().shutdown(Shutdown::Both);
                break;
            }
        }
    });
    shared.tell(NetEvent::Connected { conn });
    while let Ok(packet) = Packet::read(&mut from, shared.magic) {
        if matches!(packet.kind(), kind::HANDSHAKE | kind::HANDSHAKE_ACK) {
            break;
        }
        shared.tell(NetEvent::Packet { conn, packet });
    }
    let _ = socket.shutdown(Shutdown::Both);
    lock(&shared.conns).retain(|c| c.peer.conn != conn);
    let _ = writer.join();
    shared.tell(NetEvent::Closed { name, id: hello.src(), client });
}

fn mapped(text: &str, machine: &str) -> Vec<IpAddr> {
    // PowerToys' settings write lines ending in a lone CR.
    text.split(['\r', '\n'])
        .filter_map(|l| {
            let mut words = l.split_whitespace();
            (same(words.next()?, machine)).then(|| words.next()?.parse().ok()).flatten()
        })
        .collect()
}

fn resolve_and_connect(shared: &Arc<Shared>, name: &str) {
    shared.tell(NetEvent::Status(name.into(), Status::Resolving));
    let port = shared.cfg.port.wrapping_add(1);
    let mut addresses = mapped(&shared.cfg.name2ip, name);
    // Tests stay inside this PC: asking the network for a made up name would not.
    if !cfg!(test) {
        addresses.extend((name, port).to_socket_addrs().into_iter().flatten().map(|a| a.ip()));
    }
    if shared.cfg.same_subnet {
        let mine: Vec<Ipv4Addr> = (shared.cfg.name.as_str(), port).to_socket_addrs().into_iter().flatten().filter_map(|a| match a.ip() {
            IpAddr::V4(ip) => Some(ip),
            _ => None,
        }).collect();
        addresses.retain(|a| match a {
            IpAddr::V4(ip) => mine.is_empty() || mine.iter().any(|m| m.octets()[..2] == ip.octets()[..2]),
            _ => true,
        });
    }
    let mut seen = vec![];
    addresses.retain(|a| !seen.contains(a) && {
        seen.push(*a);
        true
    });
    if addresses.is_empty() {
        return shared.tell(NetEvent::Status(name.into(), Status::Timeout));
    }
    for ip in addresses {
        lock(&shared.pending).push((name.into(), ip));
        let (shared, name) = (shared.clone(), name.to_string());
        thread::spawn(move || {
            connect_to(&shared, &name, SocketAddr::new(ip, port));
            lock(&shared.pending).retain(|p| !(same(&p.0, &name) && p.1 == ip));
        });
    }
}

fn connect_to(shared: &Arc<Shared>, name: &str, at: SocketAddr) {
    shared.tell(NetEvent::Status(name.into(), Status::Connecting));
    let deadline = Instant::now() + CONNECT;
    while !shared.closed() && shared.client_to(name).is_none() {
        match TcpStream::connect_timeout(&at, Duration::from_secs(3)) {
            Ok(socket) => {
                // Stop counting as pending once there is a connection to run.
                lock(&shared.pending).retain(|p| !(same(&p.0, name) && p.1 == at.ip()));
                return message(shared, socket, true, name);
            }
            Err(_) if Instant::now() < deadline => thread::sleep(Duration::from_secs(1)),
            Err(_) => return shared.tell(NetEvent::Status(name.into(), Status::Timeout)),
        }
    }
}

// ---- clipboard channel ---------------------------------------------------

/// `ShakeHand`: after the keys, each side says who it is; only a machine already connected by the
/// message port gets through. Returns the other side's package.
fn shake(shared: &Shared, socket: &TcpStream, client: bool, mine: u8, post: Post) -> io::Result<(Channel, Packet)> {
    let (mut from, mut to) = authenticate(shared, socket, client, true, CLIPBOARD_TIMEOUT)?;
    let mut hello = Packet::new(mine);
    hello.set_post_action(post as i32);
    hello.set_src(shared.cfg.id);
    hello.set_name(&shared.cfg.name);
    to.send(&hello.0)?;
    let mut theirs = Packet([0; wire::BIG]);
    from.read_exact(&mut theirs.0)?;
    let known = lock(&shared.conns).iter().any(|c| c.peer.id == theirs.src() && same(&c.peer.name, &theirs.name()));
    let expected = theirs.kind() == kind::CLIPBOARD || (!client && theirs.kind() == kind::CLIPBOARD_PUSH);
    if !known || !expected || theirs.src() == shared.cfg.id {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, format!("clipboard connection rejected: {}", theirs.name())));
    }
    Ok(((from, to), theirs))
}

/// `FinishClipboardRequest`: the side that receives says it has no data to send; the other waits for that.
fn finish((from, to): &mut Channel, sends: bool) -> io::Result<()> {
    if !sends {
        to.complete()
    } else if from.read(&mut [0])? != 0 {
        Err(io::ErrorKind::InvalidData.into())
    } else {
        Ok(())
    }
}

fn clipboard_server(shared: &Shared, socket: TcpStream) {
    let done = shake(shared, &socket, false, kind::CLIPBOARD, Post::Clipboard).and_then(|(mut channel, theirs)| {
        let pushed = theirs.kind() == kind::CLIPBOARD_PUSH;
        finish(&mut channel, !pushed)?;
        if pushed {
            let post = match theirs.post_action() {
                1 => Post::Desktop,
                2 => Post::Mspaint,
                _ => Post::Clipboard,
            };
            receive(shared, &mut channel.0, post);
        } else {
            send_offer(shared, &mut channel.1)?;
        }
        Ok(())
    });
    if let Err(e) = done
        && e.kind() == io::ErrorKind::PermissionDenied
    {
        shared.tell(NetEvent::Clipboard(Incoming::Failed(e.to_string())));
    }
}

fn clipboard_client(shared: &Shared, at: SocketAddr, name: &str, push: bool, post: Post) {
    let done = TcpStream::connect_timeout(&at, Duration::from_secs(10)).and_then(|socket| {
        let mine = if push { kind::CLIPBOARD_PUSH } else { kind::CLIPBOARD };
        let (mut channel, theirs) = shake(shared, &socket, true, mine, post)?;
        if !same(&theirs.name(), name) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        finish(&mut channel, push)?;
        if push {
            send_offer(shared, &mut channel.1)?;
        } else {
            receive(shared, &mut channel.0, post);
        }
        Ok(())
    });
    if let Err(e) = done {
        shared.tell(NetEvent::Clipboard(Incoming::Failed(format!("{name}: {e}"))));
    }
}

fn send_offer(shared: &Shared, to: &mut Sealed<TcpStream>) -> io::Result<()> {
    let offer = lock(&shared.offer).clone();
    let mut header = vec![];
    match offer {
        Offer::Nothing => Ok(()),
        Offer::Text(data) | Offer::Image(data) if data.is_empty() => Ok(()),
        Offer::Text(ref data) | Offer::Image(ref data) => {
            clip::write_header(&mut header, data.len() as u64, if matches!(offer, Offer::Text(_)) { "text" } else { "image" });
            to.send(&header)?;
            to.send(data)?;
            to.complete()
        }
        Offer::Refused(why) => {
            clip::write_header(&mut header, 0, &why);
            to.send(&header)
        }
        Offer::File(path) => {
            let opened = fs::File::open(&path).and_then(|f| Ok((f.metadata()?.len(), f)));
            let Ok((size, mut file)) = opened else {
                clip::write_header(&mut header, 0, &format!("{} not found!", path.display()));
                return to.send(&header);
            };
            clip::write_header(&mut header, size, &path.to_string_lossy());
            to.send(&header)?;
            let mut buf = vec![0; 256 * 1024];
            loop {
                match file.read(&mut buf)? {
                    0 => return to.complete(),
                    n => to.send(&buf[..n])?,
                }
            }
        }
    }
}

fn receive(shared: &Shared, from: &mut Opened<TcpStream>, post: Post) {
    let _one = lock(&shared.receiving);
    let got = clip::read_header(from).and_then(|(size, name)| {
        if name.starts_with("text") || name.starts_with("image") {
            let text = name.starts_with("text");
            if size > 2 * clip::MAX_IMAGE as u64 {
                return Err(io::Error::other("too big"));
            }
            let mut data = vec![];
            clip::copy_payload(from, &mut data, size)?;
            return Ok(if text { Incoming::Text(data) } else { Incoming::Image(data) });
        }
        // A header with no data carries the reason why nothing comes.
        let Some(file) = clip::file_name(&name).filter(|_| size > 0 || !name.contains(" - ") && !name.ends_with('!')) else {
            return Ok(Incoming::Failed(name));
        };
        let dir = match post {
            Post::Desktop => &shared.cfg.drops,
            _ => &shared.cfg.inbox,
        };
        fs::create_dir_all(dir)?;
        let (part, path) = (dir.join(format!("{file}.part")), dir.join(file));
        let written = fs::File::create(&part).and_then(|mut to| clip::copy_payload(from, &mut to, size));
        if let Err(e) = written.and_then(|_| fs::rename(&part, &path)) {
            let _ = fs::remove_file(&part);
            return Err(e);
        }
        Ok(Incoming::File(path, post))
    });
    shared.tell(NetEvent::Clipboard(got.unwrap_or_else(|e| Incoming::Failed(e.to_string()))));
}
