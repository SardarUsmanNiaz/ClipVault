//! Decides whether something that was copied may be saved.

/// Apps put this on the clipboard to ask clipboard tools to ignore a copy.
/// Password managers use it. Its presence is enough; the content is irrelevant.
pub const EXCLUDE_FORMAT: &str = "ExcludeClipboardContentFromMonitorProcessing";
/// A number: zero means "keep this out of clipboard history".
pub const HISTORY_FORMAT: &str = "CanIncludeInClipboardHistory";
/// An older convention that several password managers still use.
pub const VIEWER_IGNORE_FORMAT: &str = "Clipboard Viewer Ignore";

/// What we know about a copy before reading its content.
#[derive(Clone, Debug, Default)]
pub struct Copy<'a> {
    pub has_exclude_format: bool,
    pub has_viewer_ignore_format: bool,
    /// The raw content of `HISTORY_FORMAT`, if present.
    pub history_format: Option<&'a [u8]>,
    /// Every app that might be the source, best guess first.
    pub apps: Vec<&'a str>,
}

/// Whether a copy may be saved, given the user's excluded apps.
pub fn may_save(copy: &Copy, excluded_apps: &[String]) -> bool {
    if copy.has_exclude_format || copy.has_viewer_ignore_format {
        return false;
    }
    if let Some(bytes) = copy.history_format {
        let allowed = bytes
            .first_chunk::<4>()
            .is_some_and(|number| u32::from_le_bytes(*number) != 0);
        if !allowed {
            return false;
        }
    }
    !copy.apps.iter().any(|app| {
        excluded_apps
            .iter()
            .any(|excluded| plain_name(excluded) == plain_name(app))
    })
}

fn plain_name(app: &str) -> String {
    let name = app.trim().to_lowercase();
    name.strip_suffix(".exe").unwrap_or(&name).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn excluded() -> Vec<String> {
        vec!["KeePass".into(), " signal.exe ".into()]
    }

    #[test]
    fn ordinary_copies_are_saved() {
        let copy = Copy {
            apps: vec!["Chrome"],
            ..Copy::default()
        };
        assert!(may_save(&copy, &excluded()));
        assert!(may_save(&Copy::default(), &excluded()));
    }

    #[test]
    fn copies_marked_private_are_never_saved() {
        assert!(!may_save(
            &Copy {
                has_exclude_format: true,
                ..Copy::default()
            },
            &[]
        ));
        assert!(!may_save(
            &Copy {
                has_viewer_ignore_format: true,
                ..Copy::default()
            },
            &[]
        ));
        assert!(!may_save(
            &Copy {
                history_format: Some(&[0, 0, 0, 0]),
                ..Copy::default()
            },
            &[]
        ));
    }

    #[test]
    fn copies_that_explicitly_allow_history_are_saved() {
        assert!(may_save(
            &Copy {
                history_format: Some(&[1, 0, 0, 0]),
                ..Copy::default()
            },
            &[]
        ));
    }

    #[test]
    fn an_unreadable_history_mark_is_treated_as_private() {
        assert!(!may_save(
            &Copy {
                history_format: Some(&[]),
                ..Copy::default()
            },
            &[]
        ));
    }

    #[test]
    fn excluded_apps_are_matched_loosely() {
        for app in ["KeePass", "keepass", "KeePass.exe", "Signal"] {
            let copy = Copy {
                apps: vec![app],
                ..Copy::default()
            };
            assert!(!may_save(&copy, &excluded()), "{app}");
        }
    }

    #[test]
    fn if_any_possible_source_is_excluded_the_copy_is_not_saved() {
        let copy = Copy {
            apps: vec!["Chrome", "KeePass"],
            ..Copy::default()
        };
        assert!(!may_save(&copy, &excluded()));
    }

    #[test]
    fn similar_names_are_not_confused() {
        let copy = Copy {
            apps: vec!["KeePassion"],
            ..Copy::default()
        };
        assert!(may_save(&copy, &excluded()));
    }
}
