//! Tests against a real Windows clipboard, but never the user's.
//!
//! Every window station has its own clipboard, so these tests make a private one.

use std::sync::mpsc::{Receiver, channel};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use clipvault::clipboard::{Content, Found, read, write};
use clipvault::picture::Pixels;
use clipvault::watcher::{Event, Watcher, running_copy};
use windows::Win32::Foundation::{GENERIC_ALL, HANDLE, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::StationsAndDesktops::{
    CreateDesktopW, CreateWindowStationW, DESKTOP_CONTROL_FLAGS, GetThreadDesktop, HDESK,
    SetProcessWindowStation, SetThreadDesktop,
};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DispatchMessageW, HWND_MESSAGE, MSG, PM_REMOVE, PeekMessageW, WINDOW_EX_STYLE,
    WINDOW_STYLE,
};
use windows::core::{HSTRING, PCWSTR, w};

const TEXT: u32 = 13;
const NAME: &str = "ClipVault test";

struct Clipboard {
    window: HWND,
    _one_at_a_time: MutexGuard<'static, ()>,
}

fn clipboard() -> Clipboard {
    static TURN: Mutex<()> = Mutex::new(());
    static DESKTOP: OnceLock<usize> = OnceLock::new();
    let turn = TURN.lock().unwrap_or_else(|error| error.into_inner());
    unsafe {
        // Failing here is important: carrying on would use the real clipboard.
        let desktop = *DESKTOP.get_or_init(|| {
            let station = CreateWindowStationW(PCWSTR::null(), 0, GENERIC_ALL.0, None)
                .expect("a private window station");
            SetProcessWindowStation(station).expect("switching to the private window station");
            let flags = DESKTOP_CONTROL_FLAGS(0);
            let name = w!("ClipVaultTest");
            CreateDesktopW(name, PCWSTR::null(), None, flags, GENERIC_ALL.0, None)
                .expect("a private desktop")
                .0 as usize
        });
        SetThreadDesktop(HDESK(desktop as _)).expect("moving to the private desktop");
        let window = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            w!(""),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            None,
            None,
        )
        .expect("a window to own the clipboard");
        Clipboard {
            window,
            _one_at_a_time: turn,
        }
    }
}

impl Clipboard {
    /// Copies the way another app would.
    fn copy(&self, formats: &[(u32, &[u8])]) {
        unsafe {
            OpenClipboard(Some(self.window)).unwrap();
            EmptyClipboard().unwrap();
            for (format, bytes) in formats {
                let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)).unwrap();
                let target = GlobalLock(memory).cast::<u8>();
                target.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
                let _ = GlobalUnlock(memory);
                SetClipboardData(*format, Some(HANDLE(memory.0))).unwrap();
            }
            CloseClipboard().unwrap();
        }
    }

    fn read(&self) -> Found {
        read(self.window, &[], &[]).unwrap()
    }
}

fn format(name: &str) -> u32 {
    unsafe { RegisterClipboardFormatW(&HSTRING::from(name)) }
}

fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
}

fn plain(text: &str) -> Content {
    Content::Text {
        text: text.into(),
        formats: vec![],
    }
}

#[test]
fn reads_text_in_any_language() {
    let clipboard = clipboard();
    clipboard.copy(&[(TEXT, &wide("Hello سلام 👋\r\nline two"))]);
    assert_eq!(
        clipboard.read(),
        Found::Content(plain("Hello سلام 👋\r\nline two"))
    );
}

#[test]
fn reads_the_formatting_that_comes_with_text() {
    let clipboard = clipboard();
    clipboard.copy(&[
        (TEXT, &wide("bold")),
        (format("HTML Format"), b"<b>bold</b>"),
    ]);
    let Found::Content(Content::Text { formats, .. }) = clipboard.read() else {
        panic!("expected text");
    };
    assert_eq!(formats[0].0, "HTML Format");
    assert!(formats[0].1.starts_with(b"<b>bold</b>"));
}

#[test]
fn an_empty_or_unknown_clipboard_is_nothing() {
    let clipboard = clipboard();
    clipboard.copy(&[]);
    assert_eq!(clipboard.read(), Found::Nothing);
    clipboard.copy(&[(format("Some App's Own Format"), b"data")]);
    assert_eq!(clipboard.read(), Found::Nothing);
}

#[test]
fn copies_marked_private_are_not_read() {
    let clipboard = clipboard();
    let secret = wide("hunter2");
    for (mark, value) in [
        ("ExcludeClipboardContentFromMonitorProcessing", &b""[..]),
        ("Clipboard Viewer Ignore", b""),
        ("CanIncludeInClipboardHistory", &[0, 0, 0, 0]),
    ] {
        clipboard.copy(&[(TEXT, &secret), (format(mark), value)]);
        assert_eq!(clipboard.read(), Found::Private, "{mark}");
    }
}

#[test]
fn copies_from_excluded_apps_are_not_read() {
    let clipboard = clipboard();
    clipboard.copy(&[(TEXT, &wide("hunter2"))]);
    let found = read(clipboard.window, &["KeePass"], &["keepass.exe".into()]).unwrap();
    assert_eq!(found, Found::Private);
}

#[test]
fn everything_we_write_is_recognised_as_ours() {
    let clipboard = clipboard();
    write(clipboard.window, &plain("mine")).unwrap();
    assert_eq!(clipboard.read(), Found::Ours);
}

/// Copies what is on the clipboard again without ClipVault's own mark.
fn written_for_other_apps(clipboard: &Clipboard, content: &Content, formats: &[u32]) -> Found {
    write(clipboard.window, content).unwrap();
    let copied: Vec<(u32, Vec<u8>)> = formats
        .iter()
        .map(|format| {
            (
                *format,
                clipvault::clipboard::raw(clipboard.window, *format)
                    .unwrap()
                    .unwrap(),
            )
        })
        .collect();
    let borrowed: Vec<(u32, &[u8])> = copied.iter().map(|(f, b)| (*f, b.as_slice())).collect();
    clipboard.copy(&borrowed);
    clipboard.read()
}

#[test]
fn written_text_and_formatting_can_be_pasted_by_other_apps() {
    let clipboard = clipboard();
    let html = format("HTML Format");
    let content = Content::Text {
        text: "bold سلام".into(),
        formats: vec![("HTML Format".into(), b"<b>bold</b>".to_vec())],
    };
    let Found::Content(Content::Text { text, formats }) =
        written_for_other_apps(&clipboard, &content, &[TEXT, html])
    else {
        panic!("expected text");
    };
    assert_eq!(text, "bold سلام");
    assert!(formats[0].1.starts_with(b"<b>bold</b>"));
}

#[test]
fn written_files_can_be_pasted_by_other_apps() {
    let clipboard = clipboard();
    let files = Content::Files(vec![
        "C:\\Windows\\notepad.exe".into(),
        "C:\\سلام.txt".into(),
    ]);
    let found = written_for_other_apps(&clipboard, &files, &[15]);
    assert_eq!(found, Found::Content(files));
}

#[test]
fn written_images_can_be_pasted_as_png_and_as_bitmap() {
    let clipboard = clipboard();
    let image = Content::Image(Pixels {
        width: 2,
        height: 1,
        rgba: vec![255, 0, 0, 255, 0, 0, 255, 255],
    });
    for image_format in [format("PNG"), 8] {
        let found = written_for_other_apps(&clipboard, &image, &[image_format]);
        assert_eq!(found, Found::Content(image.clone()), "{image_format}");
    }
}

/// Starts a watcher on the private desktop.
fn watch() -> (Watcher, Receiver<Event>) {
    let (sender, events) = channel();
    let desktop = unsafe { GetThreadDesktop(GetCurrentThreadId()) }.unwrap().0 as usize;
    let watcher = Watcher::start_with(
        NAME,
        move |event| drop(sender.send(event)),
        move |run| {
            std::thread::spawn(move || {
                unsafe { SetThreadDesktop(HDESK(desktop as _)) }.unwrap();
                run();
            });
        },
    )
    .unwrap();
    (watcher, events)
}

fn next_text(events: &Receiver<Event>) -> Option<String> {
    match events.recv_timeout(Duration::from_secs(3)) {
        Ok(Event::Copied(clip)) => Some(clip.text),
        _ => None,
    }
}

fn nothing_happens(events: &Receiver<Event>) -> bool {
    events.recv_timeout(Duration::from_millis(400)).is_err()
}

#[test]
fn the_watcher_reports_each_copy_once() {
    let clipboard = clipboard();
    let (_watcher, events) = watch();
    clipboard.copy(&[(TEXT, &wide("first"))]);
    assert_eq!(next_text(&events).as_deref(), Some("first"));
    assert!(nothing_happens(&events));
    clipboard.copy(&[(TEXT, &wide("second"))]);
    assert_eq!(next_text(&events).as_deref(), Some("second"));
}

#[test]
fn the_watcher_ignores_private_copies_and_its_own() {
    let clipboard = clipboard();
    let (watcher, events) = watch();
    let mark = format("ExcludeClipboardContentFromMonitorProcessing");
    clipboard.copy(&[(TEXT, &wide("hunter2")), (mark, b"")]);
    assert!(nothing_happens(&events));

    let (sender, written) = channel();
    watcher.write(plain("pasted from history"), move |result| {
        sender.send(result).unwrap();
    });
    answer_windows_until(|| written.try_recv().is_ok_and(|result| result.is_ok()));
    assert_eq!(clipboard.read(), Found::Ours);
    assert!(nothing_happens(&events));
}

#[test]
fn writing_never_blocks_the_thread_that_copied_last() {
    let clipboard = clipboard();
    let (watcher, _events) = watch();
    // This thread now owns the clipboard, so Windows will ask it to let go.
    clipboard.copy(&[(TEXT, &wide("copied by this thread"))]);
    let (sender, written) = channel();
    let start = std::time::Instant::now();
    watcher.write(plain("new"), move |result| sender.send(result).unwrap());
    assert!(start.elapsed() < Duration::from_millis(100));
    answer_windows_until(|| written.try_recv().is_ok_and(|result| result.is_ok()));
    assert!(
        start.elapsed() < Duration::from_secs(1),
        "{:?}",
        start.elapsed()
    );
}

/// Does what every app's window does: answer messages.
fn answer_windows_until(done: impl Fn() -> bool) {
    let start = std::time::Instant::now();
    while !done() {
        assert!(start.elapsed() < Duration::from_secs(3), "took too long");
        let mut message = MSG::default();
        unsafe {
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&message);
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn starting_a_second_copy_opens_the_first() {
    let _clipboard = clipboard();
    assert!(running_copy(NAME).is_none());
    let (_watcher, events) = watch();
    assert!(running_copy("ClipVault with another history").is_none());

    assert!(running_copy(NAME).unwrap().open());
    let event = events.recv_timeout(Duration::from_secs(2));
    assert!(matches!(event, Ok(Event::Hotkey)), "{event:?}");
}

#[test]
fn a_running_copy_can_be_asked_to_quit() {
    let _clipboard = clipboard();
    let (_watcher, events) = watch();
    // The running copy is this test, which won't stop, so this must say so.
    assert!(!running_copy(NAME).unwrap().quit(Duration::from_millis(50)));
    let event = events.recv_timeout(Duration::from_secs(2));
    assert!(matches!(event, Ok(Event::Quit)), "{event:?}");
}

#[test]
fn nothing_is_saved_while_paused_even_after_resuming() {
    let clipboard = clipboard();
    let (watcher, events) = watch();
    watcher.set_paused(true);
    clipboard.copy(&[(TEXT, &wide("while paused"))]);
    assert!(nothing_happens(&events));

    watcher.set_paused(false);
    assert!(nothing_happens(&events));
    clipboard.copy(&[(TEXT, &wide("after resuming"))]);
    assert_eq!(next_text(&events).as_deref(), Some("after resuming"));
}

#[test]
fn copies_are_saved_quickly() {
    let clipboard = clipboard();
    let (_watcher, events) = watch();
    let start = std::time::Instant::now();
    clipboard.copy(&[(TEXT, &wide("quick"))]);
    assert_eq!(next_text(&events).as_deref(), Some("quick"));
    assert!(
        start.elapsed() < Duration::from_millis(500),
        "{:?}",
        start.elapsed()
    );
}
