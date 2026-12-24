//! Opens the user's history, and recovers when it can't be read.

use std::fmt;
use std::path::{Path, PathBuf};

use crate::crypto::Vault;
use crate::key;
use crate::store::{self, Store};

const KEY_FILE: &str = "key";
const HISTORY_FILE: &str = "history.db";
const FILES: [&str; 4] = [KEY_FILE, HISTORY_FILE, "history.db-wal", "history.db-shm"];

#[derive(Debug)]
pub enum Error {
    File(std::io::Error),
    Key(key::Error),
    Store(store::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::File(error) => write!(f, "could not use the Pastejay folder: {error}"),
            Error::Key(error) => error.fmt(f),
            Error::Store(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for Error {}

pub struct Opened {
    pub store: Store,
    /// Where an unreadable history was moved to, if there was one.
    pub set_aside: Option<PathBuf>,
}

/// Opens the history in `folder`. One that can't be read is moved to a folder
/// next to it, never deleted, and a new one is started.
pub fn open_history(folder: &Path) -> Result<Opened, Error> {
    std::fs::create_dir_all(folder).map_err(Error::File)?;
    match open(folder) {
        Ok(store) => Ok(Opened {
            store,
            set_aside: None,
        }),
        Err(error) if is_unreadable(&error) => {
            let set_aside = move_files(folder).map_err(Error::File)?;
            Ok(Opened {
                store: open(folder)?,
                set_aside: Some(set_aside),
            })
        }
        Err(error) => Err(error),
    }
}

/// Whether there is a history from when the app was called ClipVault, and none
/// under the new name yet.
pub fn has_old_history(old: &Path, new: &Path) -> bool {
    old.join(HISTORY_FILE).exists() && !new.join(HISTORY_FILE).exists()
}

/// Moves the whole folder in one step, so the history is either in the old or
/// in the new place, never half in both.
pub fn move_old_history(old: &Path, new: &Path) -> Result<(), Error> {
    // This only removes an empty folder. Anything in it makes the move fail.
    let _ = std::fs::remove_dir(new);
    if new.exists() {
        return Err(Error::File(std::io::ErrorKind::AlreadyExists.into()));
    }
    std::fs::rename(old, new).map_err(Error::File)
}

fn open(folder: &Path) -> Result<Store, Error> {
    let key = key::load_or_create(&folder.join(KEY_FILE)).map_err(Error::Key)?;
    Store::open(&folder.join(HISTORY_FILE), Vault::new(&key)).map_err(Error::Store)
}

/// Whether trying again could never help. A full disk or a locked file could.
fn is_unreadable(error: &Error) -> bool {
    use rusqlite::ErrorCode::{DatabaseCorrupt, NotADatabase};
    match error {
        Error::Key(key::Error::Locked) | Error::Store(store::Error::WrongKey) => true,
        Error::Store(store::Error::Database(error)) => {
            matches!(
                error.sqlite_error_code(),
                Some(DatabaseCorrupt | NotADatabase)
            )
        }
        _ => false,
    }
}

fn move_files(folder: &Path) -> std::io::Result<PathBuf> {
    let mut number = 1;
    let target = loop {
        let target = folder.join(format!("unreadable-{number}"));
        match std::fs::create_dir(&target) {
            Ok(()) => break target,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => number += 1,
            Err(error) => return Err(error),
        }
    };
    for name in FILES {
        let file = folder.join(name);
        if file.exists() {
            std::fs::rename(file, target.join(name))?;
        }
    }
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::NewClip;

    fn add(opened: &Opened, text: &str) {
        let clip = NewClip {
            text: text.into(),
            ..NewClip::default()
        };
        opened.store.add(&clip).unwrap();
    }

    fn count(opened: &Opened) -> usize {
        opened.store.recent(10).unwrap().len()
    }

    #[test]
    fn the_history_is_created_and_then_found_again() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("not there yet");
        add(&open_history(&folder).unwrap(), "hello");
        let again = open_history(&folder).unwrap();
        assert_eq!(count(&again), 1);
        assert_eq!(again.set_aside, None);
    }

    fn old_and_new() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let (old, new) = (dir.path().join("ClipVault"), dir.path().join("Pastejay"));
        (dir, old, new)
    }

    fn newest(folder: &Path) -> String {
        open_history(folder).unwrap().store.recent(1).unwrap()[0]
            .text
            .clone()
    }

    #[test]
    fn a_history_from_before_the_new_name_moves_along() {
        for new_folder_exists in [false, true] {
            let (_dir, old, new) = old_and_new();
            add(&open_history(&old).unwrap(), "hello");
            if new_folder_exists {
                std::fs::create_dir(&new).unwrap();
            }
            assert!(has_old_history(&old, &new));
            move_old_history(&old, &new).unwrap();
            assert_eq!(newest(&new), "hello");
            assert!(!old.exists());
            assert!(!has_old_history(&old, &new));
        }
    }

    #[test]
    fn a_history_under_the_new_name_is_never_replaced() {
        let (_dir, old, new) = old_and_new();
        add(&open_history(&old).unwrap(), "old");
        add(&open_history(&new).unwrap(), "new");
        assert!(!has_old_history(&old, &new));
        assert!(move_old_history(&old, &new).is_err());
        assert_eq!((newest(&old), newest(&new)), ("old".into(), "new".into()));
    }

    #[test]
    fn a_new_user_has_no_old_history() {
        let (_dir, old, new) = old_and_new();
        assert!(!has_old_history(&old, &new));
    }

    #[test]
    fn an_old_history_that_is_in_use_stays_complete() {
        let (_dir, old, new) = old_and_new();
        let in_use = open_history(&old).unwrap();
        add(&in_use, "hello");
        assert!(move_old_history(&old, &new).is_err());
        add(&in_use, "still works");
        drop(in_use);
        move_old_history(&old, &new).unwrap();
        assert_eq!(count(&open_history(&new).unwrap()), 2);
    }

    #[test]
    fn a_history_that_cannot_be_unlocked_is_kept_and_opens_with_its_own_key() {
        for damage in [
            // For example after copying the folder to another PC.
            |key: &Path| std::fs::write(key, b"damaged").unwrap(),
            |key: &Path| std::fs::remove_file(key).unwrap(),
        ] {
            let dir = tempfile::tempdir().unwrap();
            add(&open_history(dir.path()).unwrap(), "hello");
            let key = std::fs::read(dir.path().join("key")).unwrap();
            damage(&dir.path().join("key"));

            let opened = open_history(dir.path()).unwrap();
            assert_eq!(count(&opened), 0);
            add(&opened, "new");

            let old = opened.set_aside.unwrap();
            std::fs::write(old.join("key"), key).unwrap();
            let old = open_history(&old).unwrap();
            assert_eq!(old.store.recent(10).unwrap()[0].text, "hello");
        }
    }

    #[test]
    fn a_damaged_database_is_kept_and_a_new_one_works() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("history.db"), [7; 5000]).unwrap();
        let opened = open_history(dir.path()).unwrap();
        add(&opened, "new");
        assert_eq!(count(&opened), 1);
        let kept = std::fs::read(opened.set_aside.unwrap().join("history.db")).unwrap();
        assert_eq!(kept, [7; 5000]);
    }

    #[test]
    fn setting_aside_twice_keeps_both() {
        let dir = tempfile::tempdir().unwrap();
        let mut places = Vec::new();
        for _ in 0..2 {
            drop(open_history(dir.path()).unwrap());
            std::fs::write(dir.path().join("key"), b"damaged").unwrap();
            places.push(open_history(dir.path()).unwrap().set_aside.unwrap());
        }
        assert_ne!(places[0], places[1]);
        assert!(places.iter().all(|place| place.join("history.db").exists()));
    }
}
