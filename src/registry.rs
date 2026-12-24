//! Text values in the registry, under the current user.

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows::core::{HSTRING, Result};

/// Where Windows looks for apps to start when the user signs in.
pub const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// The text saved under `name`, if any.
pub fn read(key: &str, name: &str) -> Option<String> {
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

/// Saves a text, or removes it when `text` is `None`.
pub fn write(key: &str, name: &str, text: Option<&str>) -> Result<()> {
    let (key, name) = (HSTRING::from(key), HSTRING::from(name));
    let Some(text) = text else {
        // SAFETY: both strings outlive the call.
        let result = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &key, &name) };
        return if result == ERROR_FILE_NOT_FOUND {
            Ok(())
        } else {
            result.ok()
        };
    };
    let value: Vec<u16> = text.encode_utf16().chain([0]).collect();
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
pub mod tests {
    use super::*;

    /// A key of our own, so tests never touch the real settings.
    pub struct TestKey(pub String);

    impl TestKey {
        pub fn new(name: &str) -> Self {
            TestKey(format!(
                r"Software\PastejayTest-{}-{name}",
                std::process::id()
            ))
        }
    }

    impl Drop for TestKey {
        fn drop(&mut self) {
            use windows::Win32::System::Registry::RegDeleteTreeW;
            let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(&self.0)) };
        }
    }

    #[test]
    fn a_saved_text_can_be_read_back_and_removed() {
        let key = TestKey::new("roundtrip");
        let run = "\"C:\\Program Files\\Pastejay\\pastejay.exe\" --hidden";
        assert_eq!(read(&key.0, "Pastejay"), None);

        write(&key.0, "Pastejay", Some(run)).unwrap();
        assert_eq!(read(&key.0, "Pastejay").as_deref(), Some(run));

        write(&key.0, "Pastejay", None).unwrap();
        assert_eq!(read(&key.0, "Pastejay"), None);
    }

    #[test]
    fn removing_a_text_that_is_not_there_is_fine() {
        let key = TestKey::new("missing");
        assert!(write(&key.0, "Pastejay", None).is_ok());
    }
}
