//! Starts ClipVault when the user signs in to Windows.

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows::core::{HSTRING, Result};

/// Where Windows looks for apps to start, under the current user.
pub const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// The command registered under `name`, if any.
pub fn command(key: &str, name: &str) -> Option<String> {
    let mut value = [0u16; 1024];
    let mut size = size_of_val(&value) as u32;
    // SAFETY: `size` is the size of `value` in bytes.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(key),
            &HSTRING::from(name),
            RRF_RT_REG_SZ,
            None,
            Some(value.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if result != ERROR_SUCCESS {
        return None;
    }
    let length = value.iter().position(|unit| *unit == 0)?;
    String::from_utf16(&value[..length]).ok()
}

/// Registers a command, or removes it when `command` is `None`.
pub fn set_command(key: &str, name: &str, command: Option<&str>) -> Result<()> {
    let (key, name) = (HSTRING::from(key), HSTRING::from(name));
    let Some(command) = command else {
        // SAFETY: both strings outlive the call.
        let result = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &key, &name) };
        return if result == ERROR_FILE_NOT_FOUND {
            Ok(())
        } else {
            result.ok()
        };
    };
    let value: Vec<u16> = command.encode_utf16().chain([0]).collect();
    // SAFETY: the size given is the size of `value` in bytes.
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            &key,
            &name,
            REG_SZ.0,
            Some(value.as_ptr().cast()),
            size_of_val(value.as_slice()) as u32,
        )
    }
    .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A key of our own, so tests never touch the real startup list.
    struct TestKey(String);

    impl TestKey {
        fn new(name: &str) -> Self {
            TestKey(format!(
                r"Software\ClipVaultTest-{}-{name}",
                std::process::id()
            ))
        }
    }

    impl Drop for TestKey {
        fn drop(&mut self) {
            use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RegDeleteTreeW};
            let key = windows::core::HSTRING::from(&self.0);
            let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &key) };
        }
    }

    #[test]
    fn a_registered_command_can_be_read_back_and_removed() {
        let key = TestKey::new("roundtrip");
        let run = "\"C:\\Program Files\\ClipVault\\clipvault.exe\" --hidden";
        assert_eq!(command(&key.0, "ClipVault"), None);

        set_command(&key.0, "ClipVault", Some(run)).unwrap();
        assert_eq!(command(&key.0, "ClipVault").as_deref(), Some(run));

        set_command(&key.0, "ClipVault", None).unwrap();
        assert_eq!(command(&key.0, "ClipVault"), None);
    }

    #[test]
    fn removing_a_command_that_is_not_there_is_fine() {
        let key = TestKey::new("missing");
        assert!(set_command(&key.0, "ClipVault", None).is_ok());
    }
}
