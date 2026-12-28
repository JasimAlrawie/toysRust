//! A run of DemoType: a thread that types the script into the window in front, while the keys the user presses
//! are kept from it. Escape, or another window coming to the front, ends it.
use super::{config::Config, demotype::{self, Keyboard, Script, vk}};
use crate::{modules::advanced_paste::clip::{self, Out}, sys};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}, mpsc},
    thread::JoinHandle,
    time::{Duration, SystemTime},
};
use windows::{
    Win32::{
        Foundation::*,
        System::Threading::{CreateEventW, SetEvent},
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::GetForegroundWindow},
    },
};

/// Time an editor takes to handle a paste or a copy.
const CLIPBOARD: u32 = 100;

/// The script that is being typed and where it came from; its position lasts between runs.
#[derive(Default)]
pub struct State {
    pub script: Arc<Mutex<Script>>,
    from: Option<From>,
}

#[derive(PartialEq)]
enum From {
    Clipboard(String),
    File(PathBuf, SystemTime),
}

/// Reads the script again only if it changed. `clipboard` is what it holds now.
pub fn load(state: &mut State, clipboard: Option<&str>, file: &str) -> Result<(), &'static str> {
    let (from, text) = match clipboard.filter(|t| demotype::from_clipboard(t).is_some()) {
        Some(all) => (From::Clipboard(all.to_string()), demotype::from_clipboard(all).map(str::to_string)),
        None => {
            if file.is_empty() {
                return Err("No DemoType file specified");
            }
            let meta = std::fs::metadata(file).map_err(|_| "Error loading DemoType file")?;
            if meta.len() == 0 || meta.len() > demotype::MAX_INPUT as u64 {
                return Err("Unsupported DemoType file size (1048576 byte limit)");
            }
            (From::File(file.into(), meta.modified().map_err(|_| "Error loading DemoType file")?), None)
        }
    };
    if state.from.as_ref() == Some(&from) {
        return Ok(());
    }
    let text = match text {
        Some(t) => t,
        None => demotype::decode(&std::fs::read(file).map_err(|_| "Error loading DemoType file")?),
    };
    let script = Script::new(&text);
    if script.is_empty() {
        return Err("Unrecognized DemoType file content");
    }
    *state.script.lock().unwrap() = script;
    state.from = Some(from);
    Ok(())
}

/// Sends the input marked as ours, so it gets past our own hook, and only while its window is in front.
struct Sender {
    window: isize,
    host: isize,
    stop: Arc<AtomicBool>,
    notepad: bool,
    /// The clipboard was used and has to get its text back.
    pasted: bool,
}

impl Sender {
    fn alive(&self) -> bool {
        !self.stop.load(Ordering::Relaxed) && unsafe { GetForegroundWindow() }.0 as isize == self.window
    }

    fn send(&self, vk: u16, unit: u16, up: bool) {
        let mut flags = if vk == 0 { KEYEVENTF_UNICODE } else { KEYBD_EVENT_FLAGS(0) };
        if matches!(VIRTUAL_KEY(vk), VK_RCONTROL | VK_RMENU | VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN) {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        if up {
            flags |= KEYEVENTF_KEYUP;
        }
        let input = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: unit, dwFlags: flags, time: 0, dwExtraInfo: sys::INJECTED_TAG } } };
        unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
        // Notepad loses characters that come too fast.
        if !up && self.notepad {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

impl Keyboard for Sender {
    fn text(&mut self, c: char) {
        if !self.alive() {
            return;
        }
        for &unit in c.encode_utf16(&mut [0; 2]).iter() {
            self.send(0, unit, false);
            self.send(0, unit, true);
        }
    }

    fn key(&mut self, key: u16, held: &[u16]) {
        if !self.alive() {
            return;
        }
        held.iter().for_each(|&h| self.send(h, 0, false));
        self.send(key, 0, false);
        self.send(key, 0, true);
        held.iter().rev().for_each(|&h| self.send(h, 0, true));
    }

    fn paste(&mut self, text: &str) {
        if !self.wait(CLIPBOARD) || clip::write(HWND(self.host as _), &Out::Text(text.to_string()), true).is_none() {
            return;
        }
        self.pasted = true;
        self.wait(CLIPBOARD);
        self.key(b'V' as u16, &[VK_LCONTROL.0]);
        self.wait(CLIPBOARD);
    }

    fn copy(&mut self) -> Option<String> {
        if !self.alive() {
            return None;
        }
        let number = || unsafe { windows::Win32::System::DataExchange::GetClipboardSequenceNumber() };
        let before = number();
        self.key(b'C' as u16, &[VK_LCONTROL.0]);
        self.pasted = true;
        self.wait(CLIPBOARD);
        (number() != before).then(|| clip::read(HWND(self.host as _))?.text).flatten()
    }

    fn wait(&mut self, ms: u32) -> bool {
        let mut left = ms;
        while left > 0 && self.alive() {
            std::thread::sleep(Duration::from_millis(left.min(20) as u64));
            left = left.saturating_sub(20);
        }
        self.alive()
    }
}

fn type_on_its_own(script: &mut Script, k: &mut Sender, speed: u32) {
    let mut random = sys::now() as u32 | 1;
    while k.alive() {
        if !script.step(k, false) {
            break;
        }
        // xorshift: the rhythm only has to look human.
        random ^= random << 13;
        random ^= random >> 17;
        random ^= random << 5;
        k.wait(demotype::delay(speed, random));
    }
}

/// `keys` gets each key the user releases. After `[end]`, Space gives the keyboard back.
fn type_by_hand(script: &mut Script, k: &mut Sender, speed: u32, keys: &mpsc::Receiver<u32>) {
    while k.alive() {
        let Ok(key) = keys.recv_timeout(Duration::from_millis(50)) else { continue };
        if script.ended {
            if key == vk::SPACE as u32 {
                break;
            }
            continue;
        }
        for _ in 0..demotype::per_key(speed) {
            script.step(k, true);
        }
    }
}

pub struct Run {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    done: HANDLE,
    finished: Arc<AtomicBool>,
    /// The key filter's place, apart from the one live zoom uses.
    slot: usize,
}

impl Run {
    /// `timer` fires when it is over.
    pub fn start(script: Arc<Mutex<Script>>, config: &Config, slot: usize, timer: usize) -> windows::core::Result<Self> {
        let (speed, by_hand) = (config.dword("DemoTypeSpeedSlider"), config.bool("DemoTypeUserDrivenMode"));
        let window = unsafe { GetForegroundWindow() };
        let done = unsafe { CreateEventW(None, false, false, None) }?;
        sys::watch_handle(done, timer);
        let stop = Arc::new(AtomicBool::new(false));
        let finished = Arc::new(AtomicBool::new(false));
        let ran = finished.clone();
        let (sender, keys) = mpsc::channel();
        let (stopping, over, mut pressed) = (stop.clone(), finished.clone(), std::collections::HashSet::new());
        let front = window.0 as isize;
        sys::filter_keys(slot, Some(Box::new(move |info, down| {
            if over.load(Ordering::Relaxed) || unsafe { GetForegroundWindow() }.0 as isize != front {
                return false;
            }
            if down {
                if info.vkCode == VK_ESCAPE.0 as u32 {
                    stopping.store(true, Ordering::Relaxed);
                }
                pressed.insert(info.vkCode);
            } else if pressed.remove(&info.vkCode) {
                // Only keys pressed after it began count.
                let _ = sender.send(info.vkCode);
            }
            true
        })));
        let notepad = crate::win::class(window) == "Notepad";
        let mut k = Sender { window: front, host: sys::host().0 as isize, stop: stop.clone(), notepad, pasted: false };
        let signal = done.0 as isize;
        let thread = std::thread::spawn(move || {
            // The hotkey's modifiers are still held.
            for held in [VK_LSHIFT, VK_RSHIFT, VK_LCONTROL, VK_RCONTROL, VK_LMENU, VK_RMENU, VK_LWIN, VK_RWIN] {
                if sys::is_down(held) {
                    k.send(held.0, 0, true);
                }
            }
            let clipboard = clip::read(HWND(k.host as _)).and_then(|c| c.text);
            if let Ok(mut script) = script.lock() {
                script.begin();
                script.read_indent(&mut k, !notepad);
                if by_hand {
                    type_by_hand(&mut script, &mut k, speed, &keys);
                } else {
                    type_on_its_own(&mut script, &mut k, speed);
                }
                script.skip_part();
            }
            if k.pasted && let Some(text) = clipboard {
                clip::write(HWND(k.host as _), &Out::Text(text), false);
            }
            finished.store(true, Ordering::Relaxed);
            let _ = unsafe { SetEvent(HANDLE(signal as _)) };
        });
        Ok(Self { stop, thread: Some(thread), done, finished: ran, slot })
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        sys::filter_keys(self.slot, None);
        sys::unwatch_handle(self.done);
        // Turned off in the middle of a run, the thread is left to end by itself: giving the clipboard back sends a
        // message to this thread, so waiting for it here would never return. Its event is then never closed.
        if self.finished.load(Ordering::Relaxed) && self.thread.take().is_some_and(|t| t.join().is_ok()) {
            let _ = unsafe { CloseHandle(self.done) };
        }
    }
}

/// The keys of DemoType never reach another program in tests, and the clipboard is not read: only the choice of
/// script is tested here.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_the_clipboard_or_the_file_and_keeps_the_position() {
        let file = std::env::temp_dir().join(format!("toysrust-zoomit-demotype-{}.txt", std::process::id()));
        std::fs::write(&file, "from the file").unwrap();
        let path = file.to_string_lossy().into_owned();
        let mut state = State::default();
        assert_eq!(load(&mut state, None, ""), Err("No DemoType file specified"));
        load(&mut state, Some("not a script"), &path).unwrap();
        state.script.lock().unwrap().index = 3;
        load(&mut state, None, &path).unwrap();
        assert_eq!(state.script.lock().unwrap().index, 3);
        load(&mut state, Some("[start]clip"), &path).unwrap();
        assert_eq!(state.script.lock().unwrap().index, 0);
        state.script.lock().unwrap().index = 2;
        load(&mut state, Some("[start]clip"), "").unwrap();
        assert_eq!(state.script.lock().unwrap().index, 2);
        std::fs::write(&file, []).unwrap();
        assert!(load(&mut state, None, &path).is_err());
        std::fs::remove_file(file).unwrap();
    }

}
