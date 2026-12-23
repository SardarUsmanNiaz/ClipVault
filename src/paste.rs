//! Pastes into the app the user was working in.

use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC, MapVirtualKeyW, SendInput, VIRTUAL_KEY, VK_CONTROL,
    VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_RCONTROL, VK_RETURN, VK_RMENU, VK_RSHIFT,
    VK_RWIN, VK_V,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowThreadProcessId, SetForegroundWindow,
};

const FOCUS_TIMEOUT: Duration = Duration::from_millis(500);
const RELEASE_TIMEOUT: Duration = Duration::from_millis(700);

/// Keys that would change what Ctrl+V means if they were still held down.
const MODIFIERS: [VIRTUAL_KEY; 8] = [
    VK_LSHIFT,
    VK_RSHIFT,
    VK_LCONTROL,
    VK_RCONTROL,
    VK_LMENU,
    VK_RMENU,
    VK_LWIN,
    VK_RWIN,
];

/// Whether Windows stops us from pasting into this window. It does when the app
/// runs as administrator and ClipVault doesn't.
pub fn is_protected(window: HWND) -> bool {
    let mut id = 0;
    // SAFETY: handles are closed once, and a missing window is an error.
    unsafe {
        if is_elevated(GetCurrentProcess()) == Some(true) {
            return false;
        }
        GetWindowThreadProcessId(window, Some(&mut id));
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id) else {
            return false;
        };
        // Not being allowed to ask is itself a sign that the app is protected.
        let protected = is_elevated(process).unwrap_or(true);
        let _ = CloseHandle(process);
        protected
    }
}

/// Goes back to `window` and presses Ctrl+V. Waits, so don't call it on the
/// window's thread. Returns whether the keys were sent.
pub fn paste_into(window: HWND) -> bool {
    // SAFETY: a window that is gone only makes these calls fail.
    unsafe {
        let _ = SetForegroundWindow(window);
        if !wait_until(FOCUS_TIMEOUT, || GetForegroundWindow() == window) {
            return false;
        }
        // Otherwise the app could also receive the Enter that chose the item.
        wait_until(RELEASE_TIMEOUT, || {
            !is_down(VK_RETURN) && !MODIFIERS.iter().any(|key| is_down(*key))
        });
        let mut keys: Vec<INPUT> = MODIFIERS
            .iter()
            .filter(|key| is_down(**key))
            .map(|key| press(*key, KEYEVENTF_KEYUP))
            .collect();
        let down = KEYBD_EVENT_FLAGS(0);
        keys.push(press(VK_CONTROL, down));
        keys.push(press(VK_V, down));
        keys.push(press(VK_V, KEYEVENTF_KEYUP));
        keys.push(press(VK_CONTROL, KEYEVENTF_KEYUP));
        SendInput(&keys, size_of::<INPUT>() as i32) as usize == keys.len()
    }
}

/// `None` if Windows won't say.
///
/// # Safety
/// `process` must be a valid process handle.
unsafe fn is_elevated(process: HANDLE) -> Option<bool> {
    let mut token = HANDLE::default();
    let mut elevation = TOKEN_ELEVATION::default();
    let mut size = size_of::<TOKEN_ELEVATION>() as u32;
    unsafe {
        OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;
        let result = GetTokenInformation(
            token,
            TokenElevation,
            Some((&raw mut elevation).cast()),
            size,
            &mut size,
        );
        let _ = CloseHandle(token);
        result.ok()?;
    }
    Some(elevation.TokenIsElevated != 0)
}

fn wait_until(timeout: Duration, condition: impl Fn() -> bool) -> bool {
    let start = Instant::now();
    while !condition() {
        if start.elapsed() > timeout {
            return false;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    true
}

fn is_down(key: VIRTUAL_KEY) -> bool {
    // SAFETY: only takes a number. A negative result means the key is down.
    unsafe { GetAsyncKeyState(i32::from(key.0)) < 0 }
}

fn press(key: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                // SAFETY: only takes numbers. Some apps look at this instead.
                wScan: unsafe { MapVirtualKeyW(u32::from(key.0), MAPVK_VK_TO_VSC) } as u16,
                dwFlags: flags,
                ..KEYBDINPUT::default()
            },
        },
    }
}
