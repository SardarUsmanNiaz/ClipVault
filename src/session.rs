//! What the ClipVault window is showing: the search, the results, and changes
//! made to them.

use std::sync::{Arc, Mutex, MutexGuard};

use crate::query::{self, Query};
use crate::search::Index;
use crate::store::{Clip, Result, Store};

/// The history, shared between the window and the watcher.
#[derive(Clone)]
pub struct SharedStore(Arc<Mutex<Store>>);

impl SharedStore {
    pub fn new(store: Store) -> Self {
        SharedStore(Arc::new(Mutex::new(store)))
    }

    pub fn lock(&self) -> MutexGuard<'_, Store> {
        self.0.lock().unwrap_or_else(|error| error.into_inner())
    }
}

pub struct Session {
    store: SharedStore,
    /// The whole history, newest first. Empty while the window is closed.
    clips: Vec<Clip>,
    index: Index,
    query: Query,
    /// Positions in `clips` of the results.
    shown: Vec<usize>,
    /// Hidden, but still in the store so it can be brought back.
    deleted: Option<Deleted>,
    /// Whether `clips` is the whole history or only the newest items.
    complete: bool,
    /// Increases with every change, to recognise outdated loading results.
    version: u64,
}

/// The number of items that `load_newest` loads.
pub const NEWEST: usize = 200;

/// Loads the complete history. It can be sent to another thread.
pub struct Rest {
    store: SharedStore,
    version: u64,
}

impl Rest {
    pub fn load(self) -> Result<Loaded> {
        let clips = self.store.lock().recent(usize::MAX)?;
        Ok(Loaded {
            index: Index::new(&clips),
            clips,
            version: self.version,
        })
    }
}

pub struct Loaded {
    clips: Vec<Clip>,
    index: Index,
    version: u64,
}

#[derive(Clone, Copy)]
struct Deleted {
    id: i64,
    copied_at: i64,
}

impl Session {
    pub fn new(store: SharedStore) -> Self {
        Session {
            store,
            clips: Vec::new(),
            index: Index::default(),
            query: Query::default(),
            shown: Vec::new(),
            deleted: None,
            complete: true,
            version: 0,
        }
    }

    /// Loads the history again, keeping the current search.
    pub fn load(&mut self) -> Result<()> {
        self.load_up_to(usize::MAX)
    }

    /// Loads only the newest items, so the window can open at once.
    pub fn load_newest(&mut self) -> Result<()> {
        self.load_up_to(NEWEST)
    }

    /// What is still missing after `load_newest`, if anything.
    pub fn rest(&self) -> Option<Rest> {
        (!self.complete).then(|| Rest {
            store: self.store.clone(),
            version: self.version,
        })
    }

    /// Shows the complete history. Returns false if something changed since
    /// `rest` was called, which makes it outdated.
    pub fn add_rest(&mut self, loaded: Loaded) -> bool {
        if loaded.version != self.version {
            return false;
        }
        self.show(loaded.clips, loaded.index);
        self.complete = true;
        true
    }

    fn load_up_to(&mut self, limit: usize) -> Result<()> {
        let clips = self.store.lock().recent(limit)?;
        self.complete = clips.len() < limit;
        self.version += 1;
        let index = Index::new(&clips);
        self.show(clips, index);
        Ok(())
    }

    fn show(&mut self, clips: Vec<Clip>, index: Index) {
        self.clips = clips;
        self.index = index;
        // If a deleted item was copied again, the user wants it after all.
        self.deleted = self.deleted.filter(|deleted| {
            self.clips
                .iter()
                .any(|clip| clip.id == deleted.id && clip.copied_at == deleted.copied_at)
        });
        self.refresh();
    }

    /// Changes the search. `filter` is the id of the chosen filter button.
    pub fn search(&mut self, text: &str, filter: &str) {
        self.query = query::parse(text);
        self.query.pinned |= filter == "pinned";
        self.query.kind = self.query.kind.or(query::kind_named(filter));
        self.refresh();
    }

    /// Number of results.
    pub fn len(&self) -> usize {
        self.shown.len()
    }

    pub fn is_empty(&self) -> bool {
        self.shown.is_empty()
    }

    /// Whether there is nothing in the history at all, whatever the search.
    pub fn history_is_empty(&self) -> bool {
        self.clips.len() == usize::from(self.deleted.is_some())
    }

    pub fn clip(&self, row: usize) -> Option<&Clip> {
        self.clips.get(*self.shown.get(row)?)
    }

    pub fn thumbnail_png(&self, id: i64) -> Option<Vec<u8>> {
        self.store.lock().thumbnail_png(id).ok().flatten()
    }

    /// Pins or unpins a result.
    pub fn toggle_pin(&mut self, row: usize) -> Result<()> {
        if let Some(position) = self.shown.get(row).copied() {
            let clip = &mut self.clips[position];
            self.store.lock().set_pinned(clip.id, !clip.pinned)?;
            clip.pinned = !clip.pinned;
            self.version += 1;
            self.index.set_pinned(position, clip.pinned);
            self.refresh();
        }
        Ok(())
    }

    /// Hides a result. It is really deleted by the next delete or by `close`.
    pub fn delete(&mut self, row: usize) -> Result<()> {
        let Some(clip) = self.clip(row) else {
            return Ok(());
        };
        let deleted = Deleted {
            id: clip.id,
            copied_at: clip.copied_at,
        };
        self.finish_delete()?;
        self.deleted = Some(deleted);
        self.version += 1;
        self.refresh();
        Ok(())
    }

    /// Brings back the last deleted item.
    pub fn undo_delete(&mut self) {
        self.deleted = None;
        self.refresh();
    }

    /// Finishes pending changes and frees the memory used for searching.
    pub fn close(&mut self) -> Result<()> {
        let result = self.finish_delete();
        *self = Session {
            version: self.version + 1,
            ..Session::new(self.store.clone())
        };
        result
    }

    fn finish_delete(&mut self) -> Result<()> {
        let Some(deleted) = self.deleted.take() else {
            return Ok(());
        };
        self.store.lock().delete(deleted.id, deleted.copied_at)?;
        if let Some(position) = self.clips.iter().position(|clip| clip.id == deleted.id) {
            self.clips.remove(position);
            self.index.remove(position);
        }
        Ok(())
    }

    fn refresh(&mut self) {
        self.shown = self.index.search(&self.query);
        if let Some(deleted) = self.deleted {
            self.shown
                .retain(|position| self.clips[*position].id != deleted.id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classify::Kind;
    use crate::crypto::Vault;
    use crate::store::NewClip;

    fn session(texts: &[&str]) -> (tempfile::TempDir, SharedStore, Session) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("db"), Vault::new(&[1; 32])).unwrap();
        for (time, text) in texts.iter().enumerate() {
            add(&store, text, time as i64);
        }
        let store = SharedStore::new(store);
        let mut session = Session::new(store.clone());
        session.load().unwrap();
        (dir, store, session)
    }

    fn add(store: &Store, text: &str, copied_at: i64) {
        let clip = NewClip {
            kind: crate::classify::classify(text),
            text: text.into(),
            copied_at,
            ..NewClip::default()
        };
        store.add(&clip).unwrap();
    }

    fn shown(session: &Session) -> Vec<&str> {
        (0..session.len())
            .map(|row| session.clip(row).unwrap().text.as_str())
            .collect()
    }

    #[test]
    fn everything_is_shown_until_something_is_searched() {
        let (_dir, _store, mut session) = session(&["apple", "https://a.com", "apple pie"]);
        assert_eq!(shown(&session), ["apple pie", "https://a.com", "apple"]);
        session.search("apple", "all");
        assert_eq!(shown(&session), ["apple pie", "apple"]);
        assert!(session.clip(2).is_none());
    }

    #[test]
    fn filter_buttons_work_together_with_the_search() {
        let (_dir, _store, mut session) = session(&["a.com", "https://a.com", "https://b.com"]);
        session.search("a.com", "link");
        assert_eq!(shown(&session), ["https://a.com"]);
        assert_eq!(session.clip(0).unwrap().kind, Kind::Link);
    }

    #[test]
    fn pinned_items_are_saved_and_can_be_filtered() {
        let (_dir, store, mut session) = session(&["one", "two"]);
        session.toggle_pin(1).unwrap();
        assert!(session.clip(1).unwrap().pinned);
        assert!(store.lock().recent(2).unwrap()[1].pinned);
        session.search("", "pinned");
        assert_eq!(shown(&session), ["one"]);
    }

    #[test]
    fn unpinning_while_only_pinned_items_are_shown_removes_it_from_the_list() {
        let (_dir, _store, mut session) = session(&["one"]);
        session.toggle_pin(0).unwrap();
        session.search("", "pinned");
        session.toggle_pin(0).unwrap();
        assert!(session.is_empty());
        assert!(!session.history_is_empty());
    }

    #[test]
    fn a_deleted_item_can_be_brought_back_where_it_was() {
        let (_dir, store, mut session) = session(&["one", "two", "three"]);
        session.delete(1).unwrap();
        assert_eq!(shown(&session), ["three", "one"]);
        assert_eq!(store.lock().recent(9).unwrap().len(), 3);
        session.undo_delete();
        assert_eq!(shown(&session), ["three", "two", "one"]);
        session.close().unwrap();
        assert_eq!(store.lock().recent(9).unwrap().len(), 3);
    }

    #[test]
    fn deleting_becomes_permanent_when_the_window_closes() {
        let (_dir, store, mut session) = session(&["one", "two"]);
        session.delete(0).unwrap();
        session.close().unwrap();
        assert_eq!(store.lock().recent(9).unwrap().len(), 1);
    }

    #[test]
    fn deleting_another_item_makes_the_first_delete_permanent() {
        let (_dir, store, mut session) = session(&["one", "two", "three"]);
        session.delete(0).unwrap();
        session.delete(0).unwrap();
        assert_eq!(store.lock().recent(9).unwrap().len(), 2);
        session.undo_delete();
        assert_eq!(shown(&session), ["two", "one"]);
    }

    #[test]
    fn new_copies_appear_after_loading_and_deleted_ones_stay_hidden() {
        let (_dir, store, mut session) = session(&["one", "two"]);
        session.search("o", "all");
        session.delete(0).unwrap();
        add(&store.lock(), "more", 10);
        session.load().unwrap();
        assert_eq!(shown(&session), ["more", "one"]);
    }

    #[test]
    fn copying_a_deleted_item_again_brings_it_back_for_good() {
        let (_dir, store, mut session) = session(&["one", "two"]);
        session.delete(0).unwrap();
        add(&store.lock(), "two", 10);
        session.load().unwrap();
        session.close().unwrap();
        assert_eq!(store.lock().recent(9).unwrap().len(), 2);
    }

    /// A history that is too long to load at once, newest number first.
    fn long_session() -> (tempfile::TempDir, SharedStore, Session) {
        let texts: Vec<String> = (0..NEWEST + 5)
            .map(|number| format!("item {number}"))
            .collect();
        let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
        let (dir, store, _) = session(&texts);
        let mut session = Session::new(store.clone());
        session.load_newest().unwrap();
        (dir, store, session)
    }

    #[test]
    fn the_newest_items_are_ready_first_and_the_rest_follow() {
        let (_dir, _store, mut session) = long_session();
        assert_eq!(session.len(), NEWEST);
        assert_eq!(
            session.clip(0).unwrap().text,
            format!("item {}", NEWEST + 4)
        );
        session.search("item 3", "all");
        let before: Vec<String> = shown(&session).into_iter().map(String::from).collect();

        let rest = session.rest().unwrap().load().unwrap();
        assert!(session.add_rest(rest));
        assert!(session.rest().is_none());
        assert_eq!(shown(&session)[..before.len()], before);
        assert_eq!(shown(&session).last(), Some(&"item 3"));
    }

    #[test]
    fn a_short_history_is_complete_right_away() {
        let (_dir, _store, mut session) = session(&["one", "two"]);
        session.load_newest().unwrap();
        assert_eq!(session.len(), 2);
        assert!(session.rest().is_none());
    }

    #[test]
    fn changes_made_while_the_rest_loads_are_not_lost() {
        for change in [
            |session: &mut Session| session.toggle_pin(0).unwrap(),
            |session: &mut Session| session.delete(0).unwrap(),
            |session: &mut Session| session.load_newest().unwrap(),
            |session: &mut Session| session.close().unwrap(),
        ] {
            let (_dir, _store, mut session) = long_session();
            let outdated = session.rest().unwrap().load().unwrap();
            change(&mut session);
            assert!(!session.add_rest(outdated));
        }
    }

    #[test]
    fn closing_forgets_the_loaded_items() {
        let (_dir, _store, mut session) = session(&["one"]);
        session.close().unwrap();
        assert!(session.is_empty());
        session.load().unwrap();
        assert_eq!(shown(&session), ["one"]);
    }
}
