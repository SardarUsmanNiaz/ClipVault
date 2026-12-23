//! What the history has to guarantee, tested against a real database file.

use clipvault::classify::Kind;
use clipvault::crypto::Vault;
use clipvault::store::{Image, NewClip, Source, Store};

const DAY: i64 = 24 * 60 * 60 * 1000;

fn vault() -> Vault {
    Vault::new(&[7; 32])
}

fn store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("history.db"), vault()).unwrap();
    (dir, store)
}

fn text(content: &str, copied_at: i64) -> NewClip {
    NewClip {
        kind: Kind::Text,
        text: content.into(),
        copied_at,
        ..NewClip::default()
    }
}

fn texts(store: &Store) -> Vec<String> {
    store
        .recent(100)
        .unwrap()
        .into_iter()
        .map(|clip| clip.text)
        .collect()
}

#[test]
fn newest_items_come_first() {
    let (_dir, store) = store();
    store.add(&text("first", 1)).unwrap();
    store.add(&text("second", 2)).unwrap();
    assert_eq!(texts(&store), ["second", "first"]);
}

#[test]
fn history_survives_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.db");
    let before = Store::open(&path, vault()).unwrap();
    before.add(&text("keep me", 1)).unwrap();
    drop(before);

    let after = Store::open(&path, vault()).unwrap();
    assert_eq!(texts(&after), ["keep me"]);
}

#[test]
fn copying_the_same_thing_again_moves_it_to_the_top_and_keeps_its_pin() {
    let (_dir, store) = store();
    let id = store.add(&text("again", 1)).unwrap();
    store.set_pinned(id, true).unwrap();
    store.add(&text("other", 2)).unwrap();

    assert_eq!(store.add(&text("again", 3)).unwrap(), id);

    let clips = store.recent(100).unwrap();
    assert_eq!(clips.len(), 2);
    assert_eq!(clips[0].text, "again");
    assert_eq!(clips[0].copied_at, 3);
    assert!(clips[0].pinned);
}

#[test]
fn the_source_app_and_whether_we_are_sure_are_remembered() {
    let (_dir, store) = store();
    let source = Source {
        app: "Chrome".into(),
        certain: false,
    };
    store
        .add(&NewClip {
            source: Some(source.clone()),
            ..text("from the web", 1)
        })
        .unwrap();
    assert_eq!(store.recent(1).unwrap()[0].source, Some(source));
}

#[test]
fn formatting_comes_back_exactly() {
    let (_dir, store) = store();
    let formats = vec![
        ("HTML Format".to_string(), b"<b>bold</b>".to_vec()),
        ("Rich Text Format".to_string(), b"{\\rtf1 bold}".to_vec()),
    ];
    let id = store
        .add(&NewClip {
            formats: formats.clone(),
            ..text("bold", 1)
        })
        .unwrap();
    assert_eq!(store.formats(id).unwrap(), formats);
}

#[test]
fn images_and_their_thumbnails_come_back_exactly() {
    let (_dir, store) = store();
    let image = Image {
        width: 1280,
        height: 720,
        png: vec![1, 2, 3, 4],
        thumbnail_png: vec![5, 6],
    };
    let id = store
        .add(&NewClip {
            kind: Kind::Image,
            image: Some(image.clone()),
            copied_at: 1,
            ..NewClip::default()
        })
        .unwrap();

    let clip = &store.recent(1).unwrap()[0];
    assert_eq!(clip.kind, Kind::Image);
    assert_eq!(clip.dimensions, Some((1280, 720)));
    assert_eq!(store.image_png(id).unwrap(), Some(image.png));
    assert_eq!(store.thumbnail_png(id).unwrap(), Some(image.thumbnail_png));
}

#[test]
fn nothing_readable_is_left_in_the_files_on_disk() {
    let (dir, store) = store();
    store
        .add(&NewClip {
            source: Some(Source {
                app: "SecretBrowser".into(),
                certain: true,
            }),
            formats: vec![("HTML Format".into(), b"formatted-hunter2".to_vec())],
            ..text("my password is hunter2", 1)
        })
        .unwrap();
    drop(store);

    let mut checked = 0;
    for file in std::fs::read_dir(dir.path()).unwrap() {
        let bytes = std::fs::read(file.unwrap().path()).unwrap();
        checked += bytes.len();
        for secret in ["hunter2", "SecretBrowser"] {
            assert!(memchr::memmem::find(&bytes, secret.as_bytes()).is_none());
        }
    }
    assert!(checked > 0);
}

#[test]
fn opening_with_the_wrong_key_fails_and_leaves_the_history_alone() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.db");
    let original = Store::open(&path, vault()).unwrap();
    original.add(&text("still here", 1)).unwrap();
    drop(original);

    assert!(Store::open(&path, Vault::new(&[8; 32])).is_err());

    let reopened = Store::open(&path, vault()).unwrap();
    assert_eq!(texts(&reopened), ["still here"]);
}

#[test]
fn cleanup_removes_old_items_but_never_pinned_ones() {
    let (_dir, store) = store();
    let pinned = store.add(&text("old but pinned", 0)).unwrap();
    store.set_pinned(pinned, true).unwrap();
    store.add(&text("old", DAY)).unwrap();
    store.add(&text("new", 9 * DAY)).unwrap();

    assert_eq!(store.remove_older_than(5 * DAY).unwrap(), 1);
    assert_eq!(texts(&store), ["new", "old but pinned"]);
}

#[test]
fn clearing_history_can_keep_or_remove_pinned_items() {
    let (_dir, store) = store();
    let pinned = store.add(&text("pinned", 1)).unwrap();
    store.set_pinned(pinned, true).unwrap();
    store.add(&text("loose", 2)).unwrap();

    store.clear(true).unwrap();
    assert_eq!(texts(&store), ["pinned"]);
    store.clear(false).unwrap();
    assert!(texts(&store).is_empty());
}

#[test]
fn deleting_an_item_removes_its_image_and_formatting_too() {
    let (_dir, store) = store();
    let id = store
        .add(&NewClip {
            kind: Kind::Image,
            image: Some(Image {
                width: 1,
                height: 1,
                png: vec![1],
                thumbnail_png: vec![2],
            }),
            formats: vec![("HTML Format".into(), vec![3])],
            copied_at: 1,
            ..NewClip::default()
        })
        .unwrap();

    store.delete(id, 1).unwrap();

    assert!(store.recent(10).unwrap().is_empty());
    assert_eq!(store.image_png(id).unwrap(), None);
    assert_eq!(store.thumbnail_png(id).unwrap(), None);
    assert!(store.formats(id).unwrap().is_empty());
}

#[test]
fn settings_are_remembered() {
    let (_dir, store) = store();
    assert_eq!(store.setting("hotkey").unwrap(), None);
    store.set_setting("hotkey", "Win+Alt+V").unwrap();
    store.set_setting("hotkey", "Ctrl+Alt+C").unwrap();
    assert_eq!(
        store.setting("hotkey").unwrap().as_deref(),
        Some("Ctrl+Alt+C")
    );
}

#[test]
fn copying_again_without_formatting_drops_the_old_formatting() {
    let (_dir, store) = store();
    let id = store
        .add(&NewClip {
            formats: vec![("HTML Format".into(), b"<b>bold</b>".to_vec())],
            ..text("bold", 1)
        })
        .unwrap();
    store.add(&text("bold", 2)).unwrap();
    assert!(store.formats(id).unwrap().is_empty());
}

#[test]
fn one_damaged_item_does_not_hide_the_rest() {
    let (dir, store) = store();
    store.add(&text("fine", 1)).unwrap();
    let damaged = store.add(&text("damaged", 2)).unwrap();
    rusqlite::Connection::open(dir.path().join("history.db"))
        .unwrap()
        .execute("UPDATE clip SET text = x'00' WHERE id = ?1", [damaged])
        .unwrap();
    assert_eq!(texts(&store), ["fine"]);
}

#[test]
fn an_item_that_was_copied_again_is_not_deleted() {
    let (_dir, store) = store();
    let id = store.add(&text("again", 1)).unwrap();
    store.add(&text("again", 2)).unwrap();
    store.delete(id, 1).unwrap();
    assert_eq!(texts(&store), ["again"]);
}
