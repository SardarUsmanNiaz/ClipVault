//! Measures opening and searching a large history:
//!
//!     cargo run --release --example speed -- 50000

use std::time::Instant;

use clipvault::session::{Session, SharedStore};
use clipvault::setup::open_history;
use clipvault::store::NewClip;

fn main() {
    let count: i64 = std::env::args()
        .nth(1)
        .map_or(50_000, |count| count.parse().expect("a number"));
    let folder = tempfile::tempdir().expect("a temporary folder");
    let store = open_history(folder.path())
        .expect("the history opens")
        .store;
    let filler = "The quick brown fox jumps over the lazy dog. ".repeat(10);
    for (time, text) in [format!("Note: {filler}"), "needle in a haystack".into()]
        .into_iter()
        .enumerate()
    {
        let clip = NewClip {
            text,
            copied_at: time as i64,
            ..NewClip::default()
        };
        store.add(&clip).expect("the item is saved");
    }
    // Copying the encrypted row is much faster than saving one item at a time.
    rusqlite::Connection::open(folder.path().join("history.db"))
        .and_then(|db| {
            db.execute(
                "WITH RECURSIVE number (n) AS
                    (SELECT 1 UNION ALL SELECT n + 1 FROM number WHERE n < ?1)
                 INSERT INTO clip (fingerprint, kind, copied_at, text)
                 SELECT randomblob(32), 0, 10 + n, text FROM number, clip WHERE clip.id = 1",
                [count - 2],
            )
        })
        .expect("the history is filled");

    let mut session = Session::new(SharedStore::new(store));
    let time = |label: &str, action: &mut dyn FnMut()| {
        let mut best = f64::MAX;
        for _ in 0..5 {
            let start = Instant::now();
            action();
            best = best.min(start.elapsed().as_secs_f64() * 1000.0);
        }
        println!("{label}: {best:.1} ms");
    };
    time("load the newest items", &mut || {
        session.load_newest().expect("the history loads")
    });
    time("load everything", &mut || {
        session.load().expect("the history loads")
    });
    println!("items: {}", session.len());
    for text in ["needle", "lazy fox", "not there at all"] {
        time(&format!("search \"{text}\""), &mut || {
            session.search(text, "all")
        });
        println!("  results: {}", session.len());
    }
}
