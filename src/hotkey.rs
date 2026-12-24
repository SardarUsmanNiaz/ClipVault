//! The shortcuts that can open Pastejay.

use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN, VK_OEM_3, VK_SPACE,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hotkey {
    pub label: &'static str,
    pub modifiers: HOT_KEY_MODIFIERS,
    pub key: u32,
}

const fn hotkey(label: &'static str, one: HOT_KEY_MODIFIERS, two: u32, key: u32) -> Hotkey {
    Hotkey {
        label,
        modifiers: HOT_KEY_MODIFIERS(one.0 | two),
        key,
    }
}

/// The first one is the default. It works right away, unlike Win+V.
pub const HOTKEYS: [Hotkey; 6] = [
    hotkey("Win+Alt+V", MOD_WIN, MOD_ALT.0, b'V' as u32),
    hotkey("Win+V", MOD_WIN, 0, b'V' as u32),
    hotkey("Ctrl+Alt+V", MOD_CONTROL, MOD_ALT.0, b'V' as u32),
    hotkey("Ctrl+Alt+C", MOD_CONTROL, MOD_ALT.0, b'C' as u32),
    hotkey(
        "Ctrl+Shift+Space",
        MOD_CONTROL,
        MOD_SHIFT.0,
        VK_SPACE.0 as u32,
    ),
    hotkey("Ctrl+`", MOD_CONTROL, 0, VK_OEM_3.0 as u32),
];

/// The position of Win+V, which has to be taken from Windows first.
pub const WIN_V: usize = 1;

/// The position of a saved shortcut, or of the default if it isn't known.
pub fn position(label: &str) -> usize {
    HOTKEYS
        .iter()
        .position(|hotkey| hotkey.label == label)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_shortcuts_are_found_again_and_unknown_ones_become_the_default() {
        for (index, hotkey) in HOTKEYS.iter().enumerate() {
            assert_eq!(position(hotkey.label), index);
        }
        assert_eq!(position("Ctrl+Q"), 0);
    }

    #[test]
    fn win_v_is_a_choice_but_not_the_default() {
        assert_eq!(HOTKEYS[WIN_V].label, "Win+V");
        assert_eq!(HOTKEYS[0].label, "Win+Alt+V");
    }
}
