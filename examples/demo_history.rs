//! Fills a folder with made-up history, for trying the interface:
//!
//!     cargo run --example demo_history -- <folder> [extra items]
//!     set PASTEJAY_DATA=<folder>

use pastejay::capture::to_clip;
use pastejay::clipboard::Content;
use pastejay::picture::Pixels;
use pastejay::setup::open_history;
use pastejay::store::Source;
use pastejay::watcher::now;

const MINUTE: i64 = 60 * 1000;

fn main() {
    let mut arguments = std::env::args().skip(1);
    let folder = arguments.next().expect("a folder for the history");
    let extra: i64 = arguments
        .next()
        .map_or(0, |count| count.parse().expect("a number"));
    let store = open_history(folder.as_ref())
        .expect("the history opens")
        .store;

    let text = |text: &str| Content::Text {
        text: text.into(),
        formats: Vec::new(),
    };
    let items = [
        (
            2,
            "Windows Terminal",
            text("git rebase --onto main feature/search"),
        ),
        (
            6,
            "Google Chrome",
            text("https://example.com/invoices/4411"),
        ),
        (14, "Snipping Tool", Content::Image(picture(1280, 720))),
        (
            31,
            "Visual Studio Code",
            text(
                "pub fn thumbnail(pixels: &Pixels, size: u32) -> Pixels {\n    \
                 let longest = pixels.width.max(pixels.height);\n    \
                 if longest <= size {\n        return pixels.clone();\n    }\n    \
                 // Scale both sides by the same amount.\n    \
                 resize(pixels, size, longest)\n}",
            ),
        ),
        (
            55,
            "Microsoft Outlook",
            text(
                "Hi Sara,\n\nThanks for sending the figures over. I went through them this \
                 morning and everything adds up, apart from the travel costs for October. Could \
                 you check those again?\n\nBest,\nAdam",
            ),
        ),
        (
            60 * 3,
            "File Explorer",
            Content::Files(vec![
                "C:\\Users\\adam\\Documents\\Budget 2027.xlsx".into(),
                "C:\\Users\\adam\\Documents\\Notes.docx".into(),
            ]),
        ),
        (60 * 5, "Slack", text("Meeting room 4, second floor, 14:30")),
        (
            60 * 26,
            "Microsoft Word",
            text("لاہور میں ملاقات کا وقت دوپہر دو بجے ہے۔"),
        ),
        (
            60 * 50,
            "Google Chrome",
            text("https://doc.rust-lang.org/std/collections/"),
        ),
        (60 * 24 * 9, "Notepad", text("12 Main Street, Springfield")),
    ];
    for (index, (minutes, app, content)) in items.into_iter().enumerate() {
        let source = Source {
            app: app.into(),
            certain: index != 2,
        };
        let clip = to_clip(content, Some(source), now() - minutes * MINUTE).expect("an item");
        let id = store.add(&clip).expect("the item is saved");
        if index == 6 {
            store.set_pinned(id, true).expect("the item is pinned");
        }
    }
    // Skips the questions for new users.
    for question in ["welcomed", "offered-win-v"] {
        store
            .set_setting(question, "yes")
            .expect("the setting is saved");
    }
    let filler = "The quick brown fox jumps over the lazy dog. ".repeat(10);
    for number in 0..extra {
        let content = text(&format!("Note {number}: {filler}"));
        let clip = to_clip(content, None, now() - (20_000 + number) * MINUTE).expect("an item");
        store.add(&clip).expect("the item is saved");
    }
}

/// A simple landscape, so there is something to look at.
fn picture(width: u32, height: u32) -> Pixels {
    let mut rgba = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let hill = (height as f32 * 0.68 + (x as f32 / 130.0).sin() * 60.0) as u32;
            let sun = (x as f32 - 960.0).hypot(y as f32 - 190.0) < 80.0;
            let shade = (y * 90 / height) as u8;
            rgba.extend(if y > hill {
                [30, 110 - shade / 2, 100, 255]
            } else if sun {
                [255, 214, 120, 255]
            } else {
                [120 + shade, 185 + shade / 2, 225, 255]
            });
        }
    }
    Pixels {
        width,
        height,
        rgba,
    }
}
