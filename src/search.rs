//! In-memory search.
//!
//! The history is encrypted on disk, so it can't be searched there. The index is
//! loaded when the window opens and dropped when it closes, which keeps
//! ClipVault small while idle.

use memchr::memmem::Finder;

use crate::classify::Kind;
use crate::query::Query;
use crate::store::Clip;

#[derive(Default)]
pub struct Index {
    entries: Vec<Entry>,
}

struct Entry {
    kind: Kind,
    pinned: bool,
    /// Lowercase, like everything in a `Query`.
    text: String,
    app: String,
}

impl Index {
    /// Builds an index. `clips` must be ordered newest first.
    pub fn new(clips: &[Clip]) -> Self {
        let entries = clips
            .iter()
            .map(|clip| Entry {
                kind: clip.kind,
                pinned: clip.pinned,
                text: clip.text.to_lowercase(),
                app: clip
                    .source
                    .as_ref()
                    .map(|source| source.app.to_lowercase())
                    .unwrap_or_default(),
            })
            .collect();
        Index { entries }
    }

    pub fn set_pinned(&mut self, position: usize, pinned: bool) {
        self.entries[position].pinned = pinned;
    }

    pub fn remove(&mut self, position: usize) {
        self.entries.remove(position);
    }

    /// Positions of matching clips in the list the index was built from.
    pub fn search(&self, query: &Query) -> Vec<usize> {
        let words: Vec<Finder> = query.words.iter().map(Finder::new).collect();
        self.entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| {
                query.kind.is_none_or(|kind| kind == entry.kind)
                    && (!query.pinned || entry.pinned)
                    && query.app.as_ref().is_none_or(|app| entry.app.contains(app))
                    && words.iter().all(|word| {
                        word.find(entry.text.as_bytes()).is_some()
                            || word.find(entry.app.as_bytes()).is_some()
                    })
            })
            .map(|(position, _)| position)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classify::Kind;
    use crate::query::parse;
    use crate::store::Source;

    fn clip(id: i64, kind: Kind, text: &str, app: &str, pinned: bool) -> Clip {
        Clip {
            id,
            kind,
            text: text.into(),
            source: Some(Source {
                app: app.into(),
                certain: true,
            }),
            copied_at: 0,
            pinned,
            dimensions: None,
        }
    }

    fn search(input: &str) -> Vec<i64> {
        let clips = [
            clip(
                5,
                Kind::Code,
                "git rebase --onto main",
                "Windows Terminal",
                false,
            ),
            clip(
                4,
                Kind::Link,
                "https://example.com/Invoice/4411",
                "Chrome",
                true,
            ),
            clip(
                3,
                Kind::Text,
                "Invoice for the CAFÉ is due",
                "Outlook",
                false,
            ),
            clip(2, Kind::Image, "", "Snipping Tool", false),
            clip(1, Kind::Text, "main street", "Chrome", false),
        ];
        Index::new(&clips)
            .search(&parse(input))
            .into_iter()
            .map(|position| clips[position].id)
            .collect()
    }

    #[test]
    fn an_empty_search_shows_everything() {
        assert_eq!(search(""), [5, 4, 3, 2, 1]);
    }

    #[test]
    fn matching_ignores_case_and_finds_parts_of_words() {
        assert_eq!(search("INVO"), [4, 3]);
        assert_eq!(search("café"), [3]);
    }

    #[test]
    fn every_word_has_to_match_in_any_order() {
        assert_eq!(search("main git"), [5]);
    }

    #[test]
    fn words_also_match_the_app_name() {
        assert_eq!(search("snipping"), [2]);
    }

    #[test]
    fn a_word_never_matches_across_text_and_app_name() {
        assert!(search("mainwindows").is_empty());
    }

    #[test]
    fn filters_narrow_the_results() {
        assert_eq!(search("app:chrome"), [4, 1]);
        assert_eq!(search("type:text main"), [1]);
        assert_eq!(search("is:pinned"), [4]);
    }
}
