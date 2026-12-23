//! Finds out which program a window belongs to.

use std::ffi::c_void;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
use windows::core::{HSTRING, PWSTR};

use crate::source::App;

pub fn app_of_window(window: HWND) -> Option<App> {
    if window.is_invalid() {
        return None;
    }
    let mut process = 0;
    // SAFETY: a window that no longer exists is reported as an error.
    unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    app_of_process(process)
}

pub fn app_of_process(id: u32) -> Option<App> {
    app_from_file(&file_of_process(id)?)
}

/// Describes a program file, using the name its maker gave it.
pub fn app_from_file(path: &Path) -> Option<App> {
    let exe = path.file_stem()?.to_string_lossy().into_owned();
    let name = description(path).unwrap_or_else(|| exe.clone());
    Some(App { name, exe })
}

fn file_of_process(id: u32) -> Option<PathBuf> {
    let mut path = [0u16; 1024];
    let mut length = path.len() as u32;
    // SAFETY: `length` is the size of `path`, and the handle is closed once.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id).ok()?;
        let result = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut length,
        );
        let _ = CloseHandle(process);
        result.ok()?;
    }
    Some(String::from_utf16_lossy(&path[..length as usize]).into())
}

/// The "File description" shown in a program's properties.
fn description(path: &Path) -> Option<String> {
    let path = HSTRING::from(path);
    // SAFETY: `info` has the size Windows asked for, and the values found in it
    // are only used while it exists.
    unsafe {
        let size = GetFileVersionInfoSizeW(&path, None);
        if size == 0 {
            return None;
        }
        let mut info = vec![0u8; size as usize];
        GetFileVersionInfoW(&path, None, size, info.as_mut_ptr().cast()).ok()?;

        let (languages, bytes) = version_value(&info, r"\VarFileInfo\Translation")?;
        if bytes < 4 {
            return None;
        }
        let [language, code_page] = languages.cast::<[u16; 2]>().read_unaligned();
        let name = format!(r"\StringFileInfo\{language:04x}{code_page:04x}\FileDescription");
        let (text, length) = version_value(&info, &name)?;
        let units: Vec<u16> = (0..length as usize)
            .map(|index| text.cast::<u16>().add(index).read_unaligned())
            .take_while(|unit| *unit != 0)
            .collect();
        let text = String::from_utf16_lossy(&units).trim().to_string();
        (!text.is_empty()).then_some(text)
    }
}

/// # Safety
/// `info` must hold version information, and must outlive the result.
unsafe fn version_value(info: &[u8], name: &str) -> Option<(*const c_void, u32)> {
    let mut value = std::ptr::null_mut();
    let mut length = 0;
    let found = unsafe {
        VerQueryValueW(
            info.as_ptr().cast(),
            &HSTRING::from(name),
            &mut value,
            &mut length,
        )
    };
    (found.as_bool() && !value.is_null()).then_some((value.cast_const(), length))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_running_process_is_recognised_by_its_file() {
        let app = app_of_process(std::process::id()).unwrap();
        let file = std::env::current_exe().unwrap();
        assert_eq!(app.exe, file.file_stem().unwrap().to_str().unwrap());
    }

    #[test]
    fn programs_are_called_what_their_maker_calls_them() {
        let app = app_from_file(Path::new(r"C:\Windows\System32\cmd.exe")).unwrap();
        assert_eq!(app.exe, "cmd");
        assert!(app.name.len() > "cmd".len(), "{}", app.name);
    }

    #[test]
    fn programs_without_a_name_go_by_their_file_name() {
        let app = app_from_file(Path::new(r"C:\missing\tool.exe")).unwrap();
        assert_eq!((app.name.as_str(), app.exe.as_str()), ("tool", "tool"));
    }

    #[test]
    fn a_process_that_does_not_exist_is_nobody() {
        assert_eq!(app_of_process(u32::MAX), None);
    }
}
