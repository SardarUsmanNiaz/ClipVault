//! Waits in the background for copies and the shortcut.
//!
//! Windows wakes this thread when something happens, so it uses no processor
//! time while idle.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{SystemTime, UNIX_EPOCH};

use windows::Win32::Foundation::{E_FAIL, HWND, LPARAM, WPARAM};
use windows::Win32::System::DataExchange::{AddClipboardFormatListener, GetClipboardOwner};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey,
};
use windows::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, CreateWindowExW, DestroyWindow, DispatchMessageW,
    FindWindowExW, GetForegroundWindow, GetMessageW, HWND_MESSAGE, KillTimer, MSG, PostMessageW,
    SetTimer, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_CLIPBOARDUPDATE, WM_HOTKEY, WM_TIMER,
};
use windows::core::{Error, PCWSTR, Result, w};

use crate::apps::app_of_window;
use crate::capture::to_clip;
use crate::clipboard::{self, Content, Found};
use crate::hotkey::Hotkey;
use crate::source::{App, attribute};
use crate::store::NewClip;

const WINDOW_NAME: PCWSTR = w!("ClipVault clipboard");
const COMMAND_WAITING: u32 = WM_APP;
/// Sent when ClipVault is started while it is already running.
const OPEN_REQUEST: u32 = WM_APP + 1;
const READ_TIMER: usize = 1;
/// Some apps fill the clipboard in several steps. Wait for the last one.
const SETTLE_MS: u32 = 80;
const RETRY_MS: u32 = 250;
const READ_ATTEMPTS: u32 = 5;

#[derive(Debug)]
pub enum Event {
    Copied(NewClip),
    /// The shortcut was pressed, or ClipVault was started a second time.
    Hotkey,
    /// Another app kept the clipboard locked, so a copy could not be saved.
    Missed,
}

enum Command {
    SetPaused(bool),
    SetExcludedApps(Vec<String>),
    SetHotkey(Hotkey, Sender<Result<()>>),
    Write(Content, WhenWritten),
    Quit,
}

type WhenWritten = Box<dyn FnOnce(Result<()>) + Send>;

pub struct Watcher {
    /// The window's address. It belongs to the watcher's thread, so this side
    /// only ever sends messages to it.
    window: usize,
    commands: Sender<Command>,
}

impl Watcher {
    pub fn start(on_event: impl Fn(Event) + Send + 'static) -> Result<Self> {
        Self::start_with(on_event, |run| {
            std::thread::spawn(run);
        })
    }

    /// Like `start`, but lets the caller choose the thread. `spawn` must run the
    /// function it receives on another thread.
    pub fn start_with(
        on_event: impl Fn(Event) + Send + 'static,
        spawn: impl FnOnce(Box<dyn FnOnce() + Send>),
    ) -> Result<Self> {
        let (commands, received) = channel();
        let (started, window) = channel();
        spawn(Box::new(move || match create_window() {
            Ok(window) => {
                let _ = started.send(Ok(window.0 as usize));
                Listener::new(window, received, on_event).run();
            }
            Err(error) => {
                let _ = started.send(Err(error));
            }
        }));
        let window = window.recv().map_err(|_| Error::from(E_FAIL))??;
        Ok(Watcher { window, commands })
    }

    pub fn set_paused(&self, paused: bool) {
        self.send(Command::SetPaused(paused));
    }

    pub fn set_excluded_apps(&self, apps: Vec<String>) {
        self.send(Command::SetExcludedApps(apps));
    }

    /// Changes the shortcut. If another app already uses it, this fails and the
    /// previous shortcut keeps working.
    pub fn set_hotkey(&self, hotkey: Hotkey) -> Result<()> {
        self.ask(|reply| Command::SetHotkey(hotkey, reply))
    }

    /// Puts something on the clipboard. It won't be saved as a new copy.
    ///
    /// This doesn't wait, because Windows first tells the app that copied last,
    /// and that can take seconds. It could even be the calling thread.
    /// `when_written` runs on the watcher's thread.
    pub fn write(&self, content: Content, when_written: impl FnOnce(Result<()>) + Send + 'static) {
        self.send(Command::Write(content, Box::new(when_written)));
    }

    fn ask(&self, command: impl FnOnce(Sender<Result<()>>) -> Command) -> Result<()> {
        let (reply, answer) = channel();
        self.send(command(reply));
        answer.recv().map_err(|_| Error::from(E_FAIL))?
    }

    fn send(&self, command: Command) {
        if self.commands.send(command).is_ok() {
            let window = HWND(self.window as _);
            // SAFETY: only posts a message. A window that is gone is an error.
            let _ = unsafe { PostMessageW(Some(window), COMMAND_WAITING, WPARAM(0), LPARAM(0)) };
        }
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.send(Command::Quit);
    }
}

/// Asks a ClipVault that is already running to open. Returns whether there is one.
pub fn open_running_instance() -> bool {
    // SAFETY: only looks up a window and posts a message to it.
    unsafe {
        let window = FindWindowExW(Some(HWND_MESSAGE), None, w!("STATIC"), WINDOW_NAME);
        let Ok(window) = window else {
            return false;
        };
        // Lets the other ClipVault come to the front.
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        PostMessageW(Some(window), OPEN_REQUEST, WPARAM(0), LPARAM(0)).is_ok()
    }
}

fn create_window() -> Result<HWND> {
    // SAFETY: the window is created, used and destroyed on this thread.
    unsafe {
        let window = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            WINDOW_NAME,
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            None,
            None,
        )?;
        if let Err(error) = AddClipboardFormatListener(window) {
            let _ = DestroyWindow(window);
            return Err(error);
        }
        Ok(window)
    }
}

/// The part that lives on the watcher's thread.
struct Listener<F> {
    window: HWND,
    commands: Receiver<Command>,
    on_event: F,
    paused: bool,
    excluded_apps: Vec<String>,
    /// Numbers given to Windows for the shortcut alternate, so a new one can be
    /// registered before the old one is removed.
    hotkey_id: i32,
    waiting: Option<Waiting>,
}

/// A copy that has been noticed but not read yet.
struct Waiting {
    owner: Option<App>,
    foreground: Option<App>,
    attempts: u32,
}

impl<F: Fn(Event)> Listener<F> {
    fn new(window: HWND, commands: Receiver<Command>, on_event: F) -> Self {
        Listener {
            window,
            commands,
            on_event,
            paused: false,
            excluded_apps: Vec::new(),
            hotkey_id: 0,
            waiting: None,
        }
    }

    fn run(mut self) {
        let mut message = MSG::default();
        // SAFETY: standard message loop. -1 means failure, 0 means quit.
        while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
            match message.message {
                WM_CLIPBOARDUPDATE if !self.paused => self.notice_copy(),
                WM_CLIPBOARDUPDATE => {}
                WM_TIMER if message.wParam.0 == READ_TIMER => self.read_copy(),
                WM_HOTKEY | OPEN_REQUEST => (self.on_event)(Event::Hotkey),
                COMMAND_WAITING => {
                    while let Ok(command) = self.commands.try_recv() {
                        if matches!(command, Command::Quit) {
                            // SAFETY: created on this thread.
                            let _ = unsafe { DestroyWindow(self.window) };
                            return;
                        }
                        self.obey(command);
                    }
                }
                _ => {
                    // SAFETY: the message came from `GetMessageW`.
                    unsafe { DispatchMessageW(&message) };
                }
            }
        }
    }

    fn obey(&mut self, command: Command) {
        match command {
            Command::SetPaused(paused) => {
                // A copy made just before pausing still counts.
                if paused && self.waiting.is_some() {
                    self.read_copy();
                }
                self.paused = paused;
            }
            Command::SetExcludedApps(apps) => self.excluded_apps = apps,
            Command::SetHotkey(hotkey, reply) => {
                let _ = reply.send(self.set_hotkey(hotkey));
            }
            Command::Write(content, when_written) => {
                when_written(clipboard::write(self.window, &content));
            }
            Command::Quit => {}
        }
    }

    fn set_hotkey(&mut self, hotkey: Hotkey) -> Result<()> {
        let id = if self.hotkey_id == 1 { 2 } else { 1 };
        let modifiers = HOT_KEY_MODIFIERS(hotkey.modifiers.0 | MOD_NOREPEAT.0);
        // SAFETY: the window belongs to this thread.
        unsafe {
            RegisterHotKey(Some(self.window), id, modifiers, hotkey.key)?;
            if self.hotkey_id != 0 {
                let _ = UnregisterHotKey(Some(self.window), self.hotkey_id);
            }
        }
        self.hotkey_id = id;
        Ok(())
    }

    /// Remembers who copied right away, because that can change in a moment.
    fn notice_copy(&mut self) {
        // SAFETY: neither call has requirements.
        let (owner, foreground) = unsafe { (GetClipboardOwner().ok(), GetForegroundWindow()) };
        self.waiting = Some(Waiting {
            owner: owner.and_then(app_of_window),
            foreground: app_of_window(foreground),
            attempts: 0,
        });
        self.read_after(SETTLE_MS);
    }

    fn read_after(&self, milliseconds: u32) {
        // SAFETY: the window belongs to this thread. Setting it again restarts it.
        unsafe { SetTimer(Some(self.window), READ_TIMER, milliseconds, None) };
    }

    fn read_copy(&mut self) {
        // SAFETY: the timer belongs to this thread's window.
        let _ = unsafe { KillTimer(Some(self.window), READ_TIMER) };
        let Some(mut waiting) = self.waiting.take() else {
            return;
        };
        let (owner, foreground) = (waiting.owner.as_ref(), waiting.foreground.as_ref());
        let apps: Vec<&str> = [owner, foreground]
            .into_iter()
            .flatten()
            .flat_map(|app| [app.name.as_str(), app.exe.as_str()])
            .collect();
        match clipboard::read(self.window, &apps, &self.excluded_apps) {
            Ok(Found::Content(content)) => {
                if let Some(clip) = to_clip(content, attribute(owner, foreground), now()) {
                    (self.on_event)(Event::Copied(clip));
                }
            }
            Ok(Found::Private | Found::Ours | Found::Nothing) => {}
            Err(_) => {
                waiting.attempts += 1;
                if waiting.attempts < READ_ATTEMPTS {
                    self.waiting = Some(waiting);
                    self.read_after(RETRY_MS);
                } else {
                    (self.on_event)(Event::Missed);
                }
            }
        }
    }
}

/// Milliseconds since 1970.
pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_millis() as i64)
}
