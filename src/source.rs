//! Works out which app something was copied from.

use crate::store::Source;

/// A running program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    /// The name people know, such as "Google Chrome".
    pub name: String,
    /// The file name without ".exe", such as "chrome".
    pub exe: String,
}

/// Parts of Windows that fill the clipboard on behalf of another app.
const HELPERS: [&str; 4] = [
    "applicationframehost",
    "rdpclip",
    "runtimebroker",
    "svchost",
];

/// `owner` is the app Windows says filled the clipboard, if any. `foreground`
/// is the app that was in front at that moment.
pub fn attribute(owner: Option<&App>, foreground: Option<&App>) -> Option<Source> {
    let real = |app: &&App| !HELPERS.contains(&app.exe.to_lowercase().as_str());
    let owner = owner.filter(real);
    let app = owner.or(foreground.filter(real))?;
    Some(Source {
        app: app.name.clone(),
        certain: owner.is_some(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str, exe: &str) -> App {
        App {
            name: name.into(),
            exe: exe.into(),
        }
    }

    fn source(app: &str, certain: bool) -> Option<Source> {
        Some(Source {
            app: app.into(),
            certain,
        })
    }

    #[test]
    fn the_clipboard_owner_is_trusted_even_after_switching_windows() {
        let chrome = app("Google Chrome", "chrome");
        let word = app("Microsoft Word", "WINWORD");
        assert_eq!(
            attribute(Some(&chrome), Some(&word)),
            source("Google Chrome", true)
        );
    }

    #[test]
    fn without_an_owner_the_app_in_front_is_only_a_guess() {
        let terminal = app("Windows Terminal", "WindowsTerminal");
        assert_eq!(
            attribute(None, Some(&terminal)),
            source("Windows Terminal", false)
        );
    }

    #[test]
    fn windows_own_helpers_are_never_named_as_the_source() {
        let photos = app("Photos", "Photos");
        for exe in [
            "svchost",
            "RuntimeBroker",
            "ApplicationFrameHost",
            "rdpclip",
        ] {
            let helper = app("Helper", exe);
            assert_eq!(
                attribute(Some(&helper), Some(&photos)),
                source("Photos", false),
                "{exe}"
            );
            assert_eq!(attribute(Some(&helper), Some(&helper)), None, "{exe}");
        }
    }

    #[test]
    fn knowing_nothing_is_reported_as_nothing() {
        assert_eq!(attribute(None, None), None);
    }
}
