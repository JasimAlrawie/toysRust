//! What a console asks of the program: it answers and leaves, touching nothing.
use std::{process::Command, time::{Duration, Instant}};
use windows::{
    Win32::{
        Foundation::*,
        System::DataExchange::COPYDATASTRUCT,
        UI::WindowsAndMessaging::*,
    },
    core::w,
};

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

fn until(what: &str, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !f() {
        assert!(Instant::now() < end, "timed out: {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// It waits hidden, where it once heard nothing: it could neither be opened nor closed.
#[test]
#[ignore = "shows the flyout for a moment and asks the monitors what they are"]
fn power_display_listens_while_hidden() {
    let dir = std::env::temp_dir().join(format!("toysrust-display-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let start = || Command::new(env!("CARGO_BIN_EXE_toysrust")).arg("--settings-dir").arg(&dir).arg("--power-display").spawn().unwrap();
    let window = || unsafe { FindWindowW(w!("ToysRust.PowerDisplay-private"), None) }.ok();
    let visible = |w: HWND| unsafe { IsWindowVisible(w) }.as_bool();
    let send = |to: HWND, text: &str| {
        let data = COPYDATASTRUCT { dwData: 0, cbData: text.len() as u32, lpData: text.as_ptr() as *mut _ };
        unsafe { SendMessageTimeoutW(to, WM_COPYDATA, WPARAM(0), LPARAM(&data as *const _ as isize), SMTO_ABORTIFHUNG, 2000, None) };
    };
    let mut first = start();
    until("it starts", || window().is_some());
    std::thread::sleep(Duration::from_secs(2));
    let shown = window().unwrap();
    assert!(!visible(shown));
    send(shown, "show");
    until("it opens", || visible(shown));
    // Another one takes its place, as when ToysRust starts again.
    let mut second = start();
    until("the first leaves", || first.try_wait().unwrap().is_some());
    until("the second starts", || window().is_some());
    std::thread::sleep(Duration::from_secs(2));
    assert!(!visible(window().unwrap()));
    send(window().unwrap(), "exit");
    until("it leaves", || second.try_wait().unwrap().is_some());
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(dir.with_extension("log.d"));
}

/// Opened by hand it shows its window, also when it was already running; Windows starts it quietly.
#[test]
#[ignore = "uses the settings of the user, so it only runs on GitHub"]
fn shows_its_window_when_opened_by_hand() {
    if std::env::var_os("CI").is_none() {
        return;
    }
    let start = |args: &[&str]| Command::new(env!("CARGO_BIN_EXE_toysrust")).args(args).spawn().unwrap();
    let find = |class| unsafe { FindWindowW(class, None) }.ok();
    let (host, settings) = (|| find(w!("ToysRust.Host")), || find(w!("ToysRust.Settings")));
    let close = || {
        unsafe { PostMessageW(settings(), WM_CLOSE, WPARAM(0), LPARAM(0)) }.unwrap();
        until("the window closes", || settings().is_none());
    };
    let stop = |mut resident: std::process::Child| {
        unsafe { PostMessageW(host(), WM_CLOSE, WPARAM(0), LPARAM(0)) }.unwrap();
        until("it leaves", || resident.try_wait().unwrap().is_some());
    };
    // The first time, the tour.
    let resident = start(&[]);
    until("the first window", || settings().is_some());
    close();
    stop(resident);

    let resident = start(&["--background"]);
    until("it starts", || host().is_some());
    std::thread::sleep(Duration::from_secs(4));
    assert!(settings().is_none());
    assert!(start(&["--background"]).wait().unwrap().success());
    assert!(settings().is_none());
    assert!(start(&[]).wait().unwrap().success());
    until("the window of the one running", || settings().is_some());
    close();
    stop(resident);

    let resident = start(&[]);
    until("the window", || settings().is_some());
    close();
    stop(resident);
}
