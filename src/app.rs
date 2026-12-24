//! Connects the window, the tray icon, the history and the clipboard.

use std::cell::{Cell, RefCell};
use std::error::Error;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use pastejay::classify::Kind;
use pastejay::clipboard::Content;
use pastejay::hotkey::{self, HOTKEYS, WIN_V};
use pastejay::picture::{self, Pixels};
use pastejay::registry::{self, RUN_KEY};
use pastejay::session::{Session, SharedStore};
use pastejay::store::{self, Clip};
use pastejay::watcher::{Event, Watcher, now, running_copy};
use pastejay::win_v::WinV;
use pastejay::{apps, describe, paste, setup};
use slint::winit_030::winit::dpi::PhysicalPosition;
use slint::winit_030::winit::event::WindowEvent;
use slint::winit_030::winit::platform::windows::{CornerPreference, WindowAttributesExtWindows};
use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use slint::winit_030::{EventResult, WinitWindowAccessor};
use slint::{
    CloseRequestResponse, ComponentHandle, Model, ModelNotify, ModelRc, ModelTracker,
    SharedPixelBuffer, SharedString, Timer, TimerMode, VecModel, Weak,
};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetForegroundWindow, GetWindowThreadProcessId, MB_ICONERROR, MessageBoxW,
    SetForegroundWindow,
};
use windows::core::{HSTRING, w};

slint::include_modules!();

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const NAME: &str = "Pastejay";
/// What the app was called before version 0.2.0.
const OLD_NAME: &str = "ClipVault";
/// Set this to keep the history in another folder, for trying things out.
const DATA_VARIABLE: &str = "PASTEJAY_DATA";
/// How long another copy gets to stop.
pub const PATIENCE: Duration = Duration::from_secs(10);
const DAY_MS: i64 = 24 * 60 * 60 * 1000;
const WINDOW_SIZE: (f64, f64) = (820.0, 560.0);
const MESSAGE_TIME: Duration = Duration::from_secs(6);
const CLEANUP_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
/// Showing more would only slow the window down.
const PREVIEW_CHARACTERS: usize = 20_000;

/// How long unpinned items are kept. `None` is forever.
const KEEP: [(&str, Option<i64>); 4] = [
    ("30 days", Some(30)),
    ("90 days", Some(90)),
    ("1 year", Some(365)),
    ("Forever", None),
];
const KEEP_DEFAULT: usize = 2;

thread_local! {
    static APP: RefCell<Option<Rc<App>>> = const { RefCell::new(None) };
}

/// Runs `action` on the window's thread, from any thread.
fn on_app(action: impl FnOnce(&Rc<App>) + Send + 'static) {
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(app) = APP.with_borrow(Clone::clone) {
            action(&app);
        }
    });
}

pub fn show_error(text: &str) {
    // SAFETY: both strings outlive the call.
    unsafe { MessageBoxW(None, &HSTRING::from(text), w!("Pastejay"), MB_ICONERROR) };
}

pub fn run() -> Result<()> {
    // Slint would only hide the window. If that happens during an animation, it
    // keeps redrawing the hidden window and never rests. Removing the window
    // avoids that, and frees its memory.
    // SAFETY: no other thread is running yet.
    unsafe { std::env::set_var("SLINT_DESTROY_WINDOW_ON_HIDE", "1") };

    let folder = data_folder()?;
    bring_old_history(&folder)?;
    let opened = setup::open_history(&folder)?;
    let store = SharedStore::new(opened.store);

    slint::BackendSelector::new()
        .backend_name("winit".into())
        // Without the graphics card: less memory, and overlays from games and
        // monitoring tools stay out of the window.
        .renderer_name("software".into())
        .with_winit_window_attributes_hook(|attributes| {
            attributes
                .with_position(centered())
                .with_skip_taskbar(true)
                .with_undecorated_shadow(true)
                .with_corner_preference(CornerPreference::Round)
        })
        .select()?;

    let saving = store.clone();
    let watcher = Watcher::start(&copy_name(), move |event| match event {
        Event::Copied(clip) => match saving.lock().add(&clip) {
            Ok(_) => on_app(|app| app.reload_if_open()),
            Err(error) => on_app(move |app| app.report(&error)),
        },
        Event::Hotkey => on_app(|app| app.toggle()),
        Event::Missed => on_app(|app| {
            app.message("Another app was using the clipboard, so one copy wasn't saved.");
        }),
        Event::Quit => on_app(|_| {
            let _ = slint::quit_event_loop();
        }),
    })?;

    let app = App::new(folder, store, watcher)?;
    APP.set(Some(app.clone()));
    app.connect();
    app.apply_settings();
    app.clean_up();

    let hidden = std::env::args().any(|argument| argument == "--hidden");
    let first_time = app.setting("welcomed").is_none();
    if let Some(place) = opened.set_aside {
        app.open();
        app.message(&format!(
            "Your old history couldn't be read. It was kept in {}",
            place.display()
        ));
    } else if first_time {
        app.open();
        app.save_setting("welcomed", "yes");
        app.offer_startup();
    } else if !hidden {
        app.open();
    }

    slint::run_event_loop_until_quit()?;
    app.close();
    APP.set(None);
    Ok(())
}

/// Every history folder has at most one running Pastejay, found by this name.
pub fn copy_name() -> String {
    name_with_folder(NAME)
}

/// The same for a version that was still called ClipVault.
pub fn old_copy_name() -> String {
    name_with_folder(OLD_NAME)
}

fn name_with_folder(app: &str) -> String {
    match std::env::var_os(DATA_VARIABLE) {
        Some(folder) => format!("{app} clipboard {}", folder.to_string_lossy()),
        None => format!("{app} clipboard"),
    }
}

/// Takes over the history from when the app was called ClipVault.
fn bring_old_history(folder: &Path) -> Result<()> {
    let old = folder.with_file_name(OLD_NAME);
    if std::env::var_os(DATA_VARIABLE).is_some() || !setup::has_old_history(&old, folder) {
        return Ok(());
    }
    // It must not be writing to the history while that moves.
    if running_copy(&old_copy_name()).is_some_and(|copy| !copy.quit(PATIENCE)) {
        return Err(
            "ClipVault, the old version, is still open. Right-click its icon near the \
                    clock, choose Quit, and start Pastejay again."
                .into(),
        );
    }
    Ok(setup::move_old_history(&old, folder)?)
}

fn data_folder() -> Result<PathBuf> {
    if let Some(folder) = std::env::var_os(DATA_VARIABLE) {
        return Ok(folder.into());
    }
    let local = std::env::var_os("LOCALAPPDATA").ok_or("Windows has no LOCALAPPDATA folder")?;
    Ok(PathBuf::from(local).join(NAME))
}

/// What the button in the message at the bottom does.
#[derive(Clone, Copy, PartialEq)]
enum MessageAction {
    None,
    UndoDelete,
    StartWithWindows,
    UseWinV,
}

struct App {
    window: AppWindow,
    tray: Tray,
    folder: PathBuf,
    store: SharedStore,
    session: Rc<RefCell<Session>>,
    rows: Rc<Rows>,
    watcher: Watcher,
    win_v: WinV,
    excluded: Rc<VecModel<SharedString>>,
    visible: Cell<bool>,
    /// The window the user was working in before opening Pastejay.
    previous: Cell<HWND>,
    /// Increases with every selection, so a slow image can't replace a newer one.
    selection: Cell<u64>,
    message_action: Cell<MessageAction>,
    message_timer: Timer,
    cleanup_timer: Timer,
}

impl App {
    fn new(folder: PathBuf, store: SharedStore, watcher: Watcher) -> Result<Rc<Self>> {
        let session = Rc::new(RefCell::new(Session::new(store.clone())));
        Ok(Rc::new(App {
            window: AppWindow::new()?,
            tray: Tray::new()?,
            folder,
            store,
            rows: Rc::new(Rows {
                session: session.clone(),
                notify: ModelNotify::default(),
            }),
            session,
            watcher,
            win_v: WinV::new(&copy_name()),
            excluded: Rc::default(),
            visible: Cell::new(false),
            previous: Cell::default(),
            selection: Cell::new(0),
            message_action: Cell::new(MessageAction::None),
            message_timer: Timer::default(),
            cleanup_timer: Timer::default(),
        }))
    }

    /// Connects every button and key in the interface.
    fn connect(self: &Rc<Self>) {
        let window = &self.window;
        macro_rules! connect {
            ($target:expr, $on:ident, |$app:ident $(, $argument:ident)*| $body:expr) => {{
                let weak = Rc::downgrade(self);
                $target.$on(move |$($argument),*| {
                    if let Some($app) = weak.upgrade() {
                        $body;
                    }
                });
            }};
        }
        connect!(window, on_search, |app, text, filter| app
            .search(&text, &filter));
        connect!(window, on_select, |app, row| app.select(row));
        connect!(window, on_paste, |app, row, plain| app.paste(row, plain));
        connect!(window, on_copy, |app, row| app.copy(row));
        connect!(window, on_toggle_pin, |app, row| app.toggle_pin(row));
        connect!(window, on_delete, |app, row| app.delete(row));
        connect!(window, on_message_action_clicked, |app| app
            .message_clicked());
        connect!(window, on_toggle_pause, |app| app.toggle_pause());
        connect!(window, on_dismiss, |app| app.close());
        connect!(window, on_settings_opened, |app| app.show_storage());
        connect!(window, on_set_start_with_windows, |app, on| app
            .set_startup(on));
        connect!(window, on_set_hotkey, |app, index| app
            .set_hotkey(index as usize));
        connect!(window, on_set_keep, |app, index| app
            .set_keep(index as usize));
        connect!(window, on_exclude_app, |app, name| app.exclude(&name));
        connect!(window, on_include_app, |app, index| app
            .include(index as usize));
        connect!(window, on_clear, |app, keep_pinned| app.clear(keep_pinned));
        connect!(self.tray, on_open, |app| app.open());
        connect!(self.tray, on_toggle_pause, |app| app.toggle_pause());
        connect!(self.tray, on_open_settings, |app| {
            app.open();
            app.window.invoke_show_settings();
        });
        self.tray.on_quit(|| {
            let _ = slint::quit_event_loop();
        });

        // For example Alt+F4.
        let weak = Rc::downgrade(self);
        window.window().on_close_requested(move || {
            if let Some(app) = weak.upgrade() {
                app.close();
            }
            CloseRequestResponse::HideWindow
        });

        let weak = Rc::downgrade(self);
        window.window().on_winit_window_event(move |_, event| {
            if matches!(event, WindowEvent::Focused(false)) {
                // Wait a moment to see which window is in front now.
                let weak = weak.clone();
                Timer::single_shot(Duration::from_millis(50), move || {
                    if let Some(app) = weak.upgrade()
                        && !is_ours(foreground())
                    {
                        app.close();
                    }
                });
            }
            EventResult::Propagate
        });
    }

    fn apply_settings(self: &Rc<Self>) {
        let window = &self.window;
        window.set_rows(ModelRc::from(self.rows.clone()));
        window.set_version(env!("CARGO_PKG_VERSION").into());
        window.set_hotkeys(strings(HOTKEYS.iter().map(|hotkey| hotkey.label)));
        window.set_keep_options(strings(KEEP.iter().map(|(label, _)| *label)));
        window.set_keep_index(self.keep_index() as i32);
        window.set_excluded_apps(ModelRc::from(self.excluded.clone()));
        window.set_start_with_windows(registry::read(RUN_KEY, NAME).is_some());

        let excluded = self.setting("excluded-apps").unwrap_or_default();
        self.excluded
            .set_vec(excluded.lines().map(SharedString::from).collect::<Vec<_>>());
        self.send_excluded();

        self.start_hotkey();

        let weak = Rc::downgrade(self);
        self.cleanup_timer
            .start(TimerMode::Repeated, CLEANUP_EVERY, move || {
                if let Some(app) = weak.upgrade() {
                    app.clean_up();
                }
            });
    }

    // Opening and closing

    fn toggle(self: &Rc<Self>) {
        if self.visible.get() && is_ours(foreground()) {
            self.close();
        } else {
            self.open();
        }
    }

    fn open(self: &Rc<Self>) {
        let previous = foreground();
        if !is_ours(previous) {
            self.previous.set(previous);
            let app = apps::app_of_window(previous);
            self.window
                .set_last_app(app.map(|app| app.name).unwrap_or_default().into());
        }
        if !self.visible.replace(true) {
            let loaded = self.session.borrow_mut().load_newest();
            if let Err(error) = loaded {
                self.report(&error);
            }
            self.refresh();
            self.load_rest();
            self.offer_win_v();
        }
        if let Err(error) = self.window.show() {
            show_error(&format!("Pastejay could not open its window.\n\n{error}"));
            return;
        }
        self.bring_to_front();
        self.window.invoke_opened();
        // A new window only exists after this event, so check again.
        let weak = Rc::downgrade(self);
        Timer::single_shot(Duration::from_millis(30), move || {
            if let Some(app) = weak.upgrade()
                && app.visible.get()
                && !is_ours(foreground())
            {
                app.bring_to_front();
            }
        });
    }

    fn bring_to_front(&self) {
        self.window.window().with_winit_window(|window| {
            window.set_outer_position(centered());
            if let Ok(RawWindowHandle::Win32(handle)) =
                window.window_handle().map(|handle| handle.as_raw())
            {
                // SAFETY: the window exists for as long as it is borrowed here.
                let _ = unsafe { SetForegroundWindow(HWND(handle.hwnd.get() as _)) };
            }
            if !is_ours(foreground()) {
                window.focus_window();
            }
        });
    }

    fn close(&self) {
        if !self.visible.replace(false) {
            return;
        }
        let _ = self.window.hide();
        self.selection.set(self.selection.get() + 1);
        self.window.set_preview(Preview::default());
        self.set_message("", MessageAction::None);
        let closed = self.session.borrow_mut().close();
        self.rows.notify.reset();
        if let Err(error) = closed {
            self.report(&error);
        }
    }

    // The list

    fn refresh(&self) {
        let empty = self.session.borrow().history_is_empty();
        self.window.set_history_empty(empty);
        self.rows.notify.reset();
    }

    /// Loads the older items without making the window wait.
    fn load_rest(&self) {
        let Some(rest) = self.session.borrow().rest() else {
            return;
        };
        std::thread::spawn(move || {
            let loaded = rest.load();
            on_app(move |app| match loaded {
                Ok(loaded) => {
                    let added = app.session.borrow_mut().add_rest(loaded);
                    if added {
                        app.refresh();
                        app.window.invoke_reselect();
                    } else {
                        app.load_rest();
                    }
                }
                Err(error) => app.report(&error),
            });
        });
    }

    fn reload_if_open(&self) {
        if self.visible.get() {
            let loaded = self.session.borrow_mut().load();
            if let Err(error) = loaded {
                self.report(&error);
            }
            self.refresh();
            self.window.invoke_reselect();
        }
    }

    fn search(&self, text: &str, filter: &str) {
        self.session.borrow_mut().search(text, filter);
        self.refresh();
    }

    fn select(&self, row: i32) {
        let selection = self.selection.get() + 1;
        self.selection.set(selection);
        let session = self.session.borrow();
        let Some(clip) = session.clip(row as usize) else {
            drop(session);
            self.window.set_preview(Preview::default());
            return;
        };
        let mut preview = Preview {
            kind: kind_name(clip.kind).into(),
            text: preview_text(&clip.text),
            source: describe::source(clip.source.as_ref()).into(),
            copied: copied(clip.copied_at).into(),
            size: describe::size(clip).into(),
            ..Preview::default()
        };
        if clip.kind == Kind::Image {
            let id = clip.id;
            preview.picture = self.rows.thumbnail(id);
            // Large images take a moment, so the window doesn't wait for them.
            let store = self.store.clone();
            std::thread::spawn(move || {
                let png = store.lock().image_png(id);
                let Some(pixels) = png.ok().flatten().and_then(|png| picture::from_png(&png))
                else {
                    return;
                };
                on_app(move |app| {
                    if app.selection.get() == selection {
                        let mut preview = app.window.get_preview();
                        preview.picture = to_image(&pixels);
                        app.window.set_preview(preview);
                    }
                });
            });
        }
        drop(session);
        self.window.set_preview(preview);
    }

    fn toggle_pin(&self, row: i32) {
        let result = self.session.borrow_mut().toggle_pin(row as usize);
        self.finish_change(result);
    }

    fn delete(&self, row: i32) {
        let result = self.session.borrow_mut().delete(row as usize);
        let deleted = result.is_ok();
        self.finish_change(result);
        if deleted {
            self.set_message("Deleted", MessageAction::UndoDelete);
        }
    }

    fn finish_change(&self, result: store::Result<()>) {
        if let Err(error) = result {
            self.report(&error);
        }
        self.refresh();
        self.window.invoke_reselect();
    }

    // Pasting

    fn paste(&self, row: i32, plain: bool) {
        let target = self.previous.get().0 as usize;
        self.put_on_clipboard(row, plain, move |app| app.finish_paste(HWND(target as _)));
    }

    fn copy(&self, row: i32) {
        self.put_on_clipboard(row, false, |app| app.message("Copied"));
    }

    /// Runs `then` once the item is on the clipboard.
    fn put_on_clipboard(
        &self,
        row: i32,
        plain: bool,
        then: impl FnOnce(&Rc<App>) + Send + 'static,
    ) {
        let content = {
            let session = self.session.borrow();
            let Some(clip) = session.clip(row as usize) else {
                return;
            };
            self.content(clip, plain)
        };
        let content = match content {
            Ok(content) => content,
            Err(error) => return self.report(&error),
        };
        self.watcher.write(content, move |result| {
            let written = result.is_ok();
            on_app(move |app| {
                if written {
                    then(app);
                } else {
                    app.message("Another app is using the clipboard. Please try again.");
                }
            });
        });
    }

    fn finish_paste(&self, target: HWND) {
        if target.is_invalid() {
            self.close();
        } else if paste::is_protected(target) {
            self.message("Copied. That app runs as administrator, so press Ctrl+V there yourself.");
        } else {
            self.close();
            let target = target.0 as usize;
            std::thread::spawn(move || paste::paste_into(HWND(target as _)));
        }
    }

    fn content(&self, clip: &Clip, plain: bool) -> store::Result<Content> {
        let store = self.store.lock();
        Ok(match clip.kind {
            Kind::Image => {
                let png = store.image_png(clip.id)?.ok_or(store::Error::Damaged)?;
                Content::Image(picture::from_png(&png).ok_or(store::Error::Damaged)?)
            }
            Kind::Files if !plain => Content::Files(clip.text.lines().map(String::from).collect()),
            _ => Content::Text {
                text: clip.text.clone(),
                formats: if plain {
                    Vec::new()
                } else {
                    store.formats(clip.id)?
                },
            },
        })
    }

    // Messages

    fn message(&self, text: &str) {
        self.set_message(text, MessageAction::None);
    }

    fn report(&self, error: &store::Error) {
        self.message(&format!("Something went wrong: {error}"));
    }

    fn offer_startup(&self) {
        if registry::read(RUN_KEY, NAME).is_none() {
            self.ask(
                "Pastejay is ready. Start it when you sign in to Windows?",
                MessageAction::StartWithWindows,
            );
        } else {
            self.offer_win_v();
        }
    }

    /// Asks once, and never when a shortcut was already chosen. On the first
    /// start, the question about starting with Windows comes before this one.
    fn offer_win_v(&self) {
        let known = |name| self.setting(name).is_some();
        if known("welcomed") && !known("offered-win-v") && !known("hotkey") {
            self.save_setting("offered-win-v", "yes");
            self.ask(
                "Open Pastejay with Win+V, instead of the Windows clipboard?",
                MessageAction::UseWinV,
            );
        }
    }

    /// A message that waits for an answer, until the window closes.
    fn ask(&self, question: &str, action: MessageAction) {
        self.set_message(question, action);
        self.message_timer.stop();
    }

    fn set_message(&self, text: &str, action: MessageAction) {
        let label = match action {
            MessageAction::None => "",
            MessageAction::UndoDelete => "Undo",
            MessageAction::StartWithWindows => "Yes, start it",
            MessageAction::UseWinV => "Yes, use Win+V",
        };
        self.message_action.set(action);
        self.window.set_message(text.into());
        self.window.set_message_action(label.into());
        let window: Weak<AppWindow> = self.window.as_weak();
        self.message_timer
            .start(TimerMode::SingleShot, MESSAGE_TIME, move || {
                if let Some(window) = window.upgrade() {
                    window.set_message("".into());
                }
            });
    }

    fn message_clicked(&self) {
        let action = self.message_action.get();
        self.set_message("", MessageAction::None);
        match action {
            MessageAction::None => {}
            MessageAction::UndoDelete => {
                self.session.borrow_mut().undo_delete();
                self.refresh();
                self.window.invoke_reselect();
            }
            MessageAction::StartWithWindows => {
                self.set_startup(true);
                if self.window.get_start_with_windows() {
                    self.offer_win_v();
                }
            }
            MessageAction::UseWinV => {
                self.set_hotkey(WIN_V);
                let note = self.window.get_hotkey_note();
                if note.is_empty() {
                    self.message("Done. Win+V now opens Pastejay.");
                } else {
                    self.message(&note);
                    // Too important to disappear while it is being read.
                    self.message_timer.stop();
                }
            }
        }
    }

    // Settings

    fn setting(&self, name: &str) -> Option<String> {
        self.store.lock().setting(name).ok().flatten()
    }

    fn save_setting(&self, name: &str, value: &str) {
        let result = self.store.lock().set_setting(name, value);
        if let Err(error) = result {
            self.report(&error);
        }
    }

    fn toggle_pause(&self) {
        let paused = !self.window.get_paused();
        self.watcher.set_paused(paused);
        self.window.set_paused(paused);
        self.tray.set_paused(paused);
    }

    fn set_startup(&self, on: bool) {
        let command = std::env::current_exe()
            .map(|exe| format!("\"{}\" --hidden", exe.display()))
            .ok()
            .filter(|_| on);
        if registry::write(RUN_KEY, NAME, command.as_deref()).is_err() {
            self.message("Windows didn't allow that change.");
        }
        self.window
            .set_start_with_windows(registry::read(RUN_KEY, NAME).is_some());
    }

    /// Uses the saved shortcut.
    fn start_hotkey(&self) {
        let index = self
            .setting("hotkey")
            .map_or(0, |label| hotkey::position(&label));
        self.window.set_hotkey_index(index as i32);
        let works = self.register(index);
        if index == WIN_V {
            // Again, because another program may have changed Windows' list.
            let _ = self.win_v.take();
            if !works {
                // Something has to open Pastejay until Win+V is free.
                self.register(0);
                self.window.set_hotkey_note(
                    format!(
                        "Win+V isn't free yet. Sign out of Windows and back in. If that doesn't \
                         help, another app is using it. {}",
                        self.until_then()
                    )
                    .into(),
                );
            }
        } else if !works {
            self.window.set_hotkey_note(taken(index));
        }
    }

    fn set_hotkey(&self, index: usize) {
        let works = self.register(index);
        let mut chosen = works;
        let note = if index == WIN_V {
            let taken = self.win_v.take().is_ok();
            chosen |= taken;
            match (works, taken) {
                (true, true) => SharedString::default(),
                (false, true) => format!(
                    "Almost done. Sign out of Windows and back in to use Win+V. {}",
                    self.until_then()
                )
                .into(),
                (_, false) => "Windows didn't allow that change.".into(),
            }
        } else if !works {
            taken(index)
        } else if self.win_v.give_back().unwrap_or(false) {
            "Win+V goes back to Windows the next time you sign in.".into()
        } else {
            SharedString::default()
        };
        self.window.set_hotkey_note(note);
        if chosen {
            self.window.set_hotkey_index(index as i32);
            self.save_setting("hotkey", HOTKEYS[index].label);
        }
    }

    fn until_then(&self) -> String {
        match self.window.get_hotkey().as_str() {
            "" => "Until then, open Pastejay from its icon near the clock.".into(),
            working => format!("Until then, use {working}."),
        }
    }

    /// Returns whether the shortcut works. If not, the previous one stays.
    fn register(&self, index: usize) -> bool {
        let works = self.watcher.set_hotkey(HOTKEYS[index]).is_ok();
        if works {
            self.window.set_hotkey(HOTKEYS[index].label.into());
        }
        works
    }

    fn keep_index(&self) -> usize {
        let saved = self.setting("keep");
        KEEP.iter()
            .position(|(label, _)| saved.as_deref() == Some(label))
            .unwrap_or(KEEP_DEFAULT)
    }

    /// Only takes effect at the next cleanup, so a wrong click can be corrected.
    fn set_keep(&self, index: usize) {
        self.save_setting("keep", KEEP[index].0);
        self.window.set_keep_index(index as i32);
    }

    fn clean_up(&self) {
        if let Some(days) = KEEP[self.keep_index()].1 {
            let result = self.store.lock().remove_older_than(now() - days * DAY_MS);
            if let Err(error) = result {
                self.report(&error);
            }
        }
    }

    fn exclude(&self, name: &str) {
        let name = name.trim();
        let known = self
            .excluded
            .iter()
            .any(|app| app.eq_ignore_ascii_case(name));
        if !name.is_empty() && !known {
            self.excluded.push(name.into());
            self.save_excluded();
        }
    }

    fn include(&self, index: usize) {
        if index < self.excluded.row_count() {
            self.excluded.remove(index);
            self.save_excluded();
        }
    }

    fn save_excluded(&self) {
        let names: Vec<String> = self.excluded.iter().map(String::from).collect();
        self.save_setting("excluded-apps", &names.join("\n"));
        self.send_excluded();
    }

    fn send_excluded(&self) {
        self.watcher
            .set_excluded_apps(self.excluded.iter().map(String::from).collect());
    }

    fn clear(&self, keep_pinned: bool) {
        let result = self.store.lock().clear(keep_pinned);
        match result {
            Ok(()) => self.message("Done. Your history is cleared."),
            Err(error) => self.report(&error),
        }
        self.reload_if_open();
        self.show_storage();
    }

    fn show_storage(&self) {
        let used = ["history.db", "history.db-wal"]
            .iter()
            .filter_map(|name| std::fs::metadata(self.folder.join(name)).ok())
            .map(|file| file.len())
            .sum();
        self.window.set_storage(describe::bytes(used).into());
    }
}

/// Gives the list one row at a time, so a long history costs nothing extra.
struct Rows {
    session: Rc<RefCell<Session>>,
    notify: ModelNotify,
}

impl Rows {
    fn thumbnail(&self, id: i64) -> slint::Image {
        let png = self.session.borrow().thumbnail_png(id);
        png.and_then(|png| picture::from_png(&png))
            .map(|pixels| to_image(&pixels))
            .unwrap_or_default()
    }
}

impl Model for Rows {
    type Data = ClipRow;

    fn row_count(&self) -> usize {
        self.session.borrow().len()
    }

    fn row_data(&self, row: usize) -> Option<ClipRow> {
        let session = self.session.borrow();
        let clip = session.clip(row)?;
        let source = describe::source(clip.source.as_ref());
        Some(ClipRow {
            id: clip.id as i32,
            kind: kind_name(clip.kind).into(),
            title: describe::title(clip).into(),
            detail: format!("{source} · {}", describe::age(clip.copied_at, now())).into(),
            pinned: clip.pinned,
            thumbnail: if clip.kind == Kind::Image {
                self.thumbnail(clip.id)
            } else {
                slint::Image::default()
            },
        })
    }

    fn model_tracker(&self) -> &dyn ModelTracker {
        &self.notify
    }
}

fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Text => "text",
        Kind::Link => "link",
        Kind::Code => "code",
        Kind::Image => "image",
        Kind::Files => "files",
    }
}

fn preview_text(text: &str) -> SharedString {
    match text.char_indices().nth(PREVIEW_CHARACTERS) {
        Some((end, _)) => format!("{}\n\n(The rest is not shown here.)", &text[..end]).into(),
        None => text.into(),
    }
}

fn copied(time: i64) -> String {
    let age = describe::age(time, now());
    match jiff::Timestamp::from_millisecond(time) {
        Ok(moment) => {
            let local = moment.to_zoned_datetime(jiff::tz::TimeZone::system());
            format!("{age} ({})", local.strftime("%b %-d, %Y, %H:%M"))
        }
        Err(_) => age,
    }
}

fn to_image(pixels: &Pixels) -> slint::Image {
    let buffer = SharedPixelBuffer::clone_from_slice(&pixels.rgba, pixels.width, pixels.height);
    slint::Image::from_rgba8(buffer)
}

fn strings<'a>(items: impl Iterator<Item = &'a str>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from_iter(items.map(SharedString::from)))
}

fn taken(hotkey: usize) -> SharedString {
    let label = HOTKEYS[hotkey].label;
    format!("{label} is used by another app. Please choose a different one.").into()
}

fn foreground() -> HWND {
    // SAFETY: has no requirements.
    unsafe { GetForegroundWindow() }
}

fn is_ours(window: HWND) -> bool {
    let mut process = 0;
    // SAFETY: a missing window leaves `process` at zero.
    unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    process == std::process::id()
}

/// Where the window goes: the middle of the screen with the mouse pointer.
fn centered() -> PhysicalPosition<i32> {
    let mut pointer = POINT::default();
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..MONITORINFO::default()
    };
    let (mut dpi, mut unused) = (96, 96);
    // SAFETY: every pointer is to a local variable of the right type.
    unsafe {
        let _ = GetCursorPos(&mut pointer);
        let monitor = MonitorFromPoint(pointer, MONITOR_DEFAULTTONEAREST);
        let _ = GetMonitorInfoW(monitor, &mut info);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut unused);
    }
    let scale = f64::from(dpi) / 96.0;
    let area = info.rcWork;
    let middle = |start: i32, end: i32, size: f64| {
        start + ((f64::from(end - start) - size * scale) / 2.0).max(0.0) as i32
    };
    PhysicalPosition::new(
        middle(area.left, area.right, WINDOW_SIZE.0),
        middle(area.top, area.bottom, WINDOW_SIZE.1),
    )
}
