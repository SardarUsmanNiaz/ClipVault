//! Lets Pastejay use Win+V, which Windows keeps for its own clipboard history.
//!
//! Windows has a list of letters whose shortcuts it leaves alone. It only reads
//! that list when the user signs in.

use windows::core::Result;

use crate::registry;

const LIST: &str = "DisabledHotkeys";
const ADDED: &str = "Win+V was taken from Windows";

pub struct WinV {
    /// The registry key with the list.
    windows: String,
    /// The registry key that remembers whether the letter was added by Pastejay.
    ours: String,
    /// Which Pastejay added it. There can be more than one, for example a test.
    copy: String,
}

impl WinV {
    pub fn new(copy: &str) -> Self {
        WinV {
            windows: r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced".into(),
            ours: r"Software\Pastejay".into(),
            copy: copy.into(),
        }
    }

    /// Asks Windows to stop using Win+V.
    pub fn take(&self) -> Result<()> {
        let list = registry::read(&self.windows, LIST).unwrap_or_default();
        if list.contains(is_v) {
            return Ok(());
        }
        // Remember it first, so the letter can never be left behind.
        registry::write(&self.ours, &self.copy, Some(ADDED))?;
        registry::write(&self.windows, LIST, Some(&format!("{list}V")))
    }

    /// Lets Windows use Win+V again. Returns whether anything changed: a letter
    /// that Pastejay didn't add stays.
    pub fn give_back(&self) -> Result<bool> {
        if registry::read(&self.ours, &self.copy).is_none() {
            return Ok(false);
        }
        let list = registry::read(&self.windows, LIST).unwrap_or_default();
        let rest = list.replace(is_v, "");
        registry::write(&self.windows, LIST, (!rest.is_empty()).then_some(&*rest))?;
        registry::write(&self.ours, &self.copy, None)?;
        Ok(rest != list)
    }
}

fn is_v(letter: char) -> bool {
    letter.eq_ignore_ascii_case(&'V')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::tests::TestKey;

    fn win_v(windows: &TestKey, ours: &TestKey) -> WinV {
        WinV {
            windows: windows.0.clone(),
            ours: ours.0.clone(),
            copy: "Pastejay clipboard".into(),
        }
    }

    fn list(windows: &TestKey) -> Option<String> {
        registry::read(&windows.0, LIST)
    }

    #[test]
    fn taking_win_v_can_be_undone_completely() {
        let (windows, ours) = (TestKey::new("undo-a"), TestKey::new("undo-b"));
        let win_v = win_v(&windows, &ours);
        win_v.take().unwrap();
        assert_eq!(list(&windows).as_deref(), Some("V"));
        assert!(win_v.give_back().unwrap());
        assert_eq!(list(&windows), None);
        assert!(!win_v.give_back().unwrap());
    }

    #[test]
    fn other_letters_stay_on_the_list() {
        let (windows, ours) = (TestKey::new("others-a"), TestKey::new("others-b"));
        let win_v = win_v(&windows, &ours);
        registry::write(&windows.0, LIST, Some("QS")).unwrap();
        win_v.take().unwrap();
        assert_eq!(list(&windows).as_deref(), Some("QSV"));
        assert!(win_v.give_back().unwrap());
        assert_eq!(list(&windows).as_deref(), Some("QS"));
    }

    #[test]
    fn a_v_that_someone_else_added_is_never_removed() {
        let (windows, ours) = (TestKey::new("theirs-a"), TestKey::new("theirs-b"));
        let win_v = win_v(&windows, &ours);
        registry::write(&windows.0, LIST, Some("vQ")).unwrap();
        win_v.take().unwrap();
        assert_eq!(list(&windows).as_deref(), Some("vQ"));
        assert!(!win_v.give_back().unwrap());
        assert_eq!(list(&windows).as_deref(), Some("vQ"));
    }

    #[test]
    fn taking_it_again_still_remembers_who_added_it() {
        let (windows, ours) = (TestKey::new("again-a"), TestKey::new("again-b"));
        let win_v = win_v(&windows, &ours);
        win_v.take().unwrap();
        win_v.take().unwrap();
        assert_eq!(list(&windows).as_deref(), Some("V"));
        assert!(win_v.give_back().unwrap());
        assert_eq!(list(&windows), None);
    }
}
