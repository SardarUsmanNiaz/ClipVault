//! Turns clipboard content into a history item.

use crate::classify::{Kind, classify};
use crate::clipboard::Content;
use crate::picture;
use crate::store::{Image, NewClip, Source};

/// Longest side of a thumbnail, sharp on high-resolution screens.
pub const THUMBNAIL_SIZE: u32 = 96;

/// Prepares content for the history, or `None` if there is nothing worth keeping.
pub fn to_clip(content: Content, source: Option<Source>, copied_at: i64) -> Option<NewClip> {
    let clip = NewClip {
        source,
        copied_at,
        ..NewClip::default()
    };
    match content {
        Content::Text { text, formats } => (!text.trim().is_empty()).then(|| NewClip {
            kind: classify(&text),
            text,
            formats,
            ..clip
        }),
        Content::Files(paths) => (!paths.is_empty()).then(|| NewClip {
            kind: Kind::Files,
            text: paths.join("\n"),
            ..clip
        }),
        Content::Image(pixels) => Some(NewClip {
            kind: Kind::Image,
            image: Some(Image {
                width: pixels.width,
                height: pixels.height,
                png: picture::to_png(&pixels),
                thumbnail_png: picture::to_png(&picture::thumbnail(&pixels, THUMBNAIL_SIZE)),
            }),
            ..clip
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classify::Kind;
    use crate::picture::{self, Pixels};

    fn text(text: &str) -> Content {
        Content::Text {
            text: text.into(),
            formats: vec![("HTML Format".into(), b"<b>".to_vec())],
        }
    }

    #[test]
    fn text_is_recognised_and_keeps_its_formatting_source_and_time() {
        let source = Some(Source {
            app: "Chrome".into(),
            certain: true,
        });
        let clip = to_clip(text("https://example.com"), source.clone(), 5).unwrap();
        assert_eq!(clip.kind, Kind::Link);
        assert_eq!(clip.text, "https://example.com");
        assert_eq!(clip.formats.len(), 1);
        assert_eq!(clip.source, source);
        assert_eq!(clip.copied_at, 5);
    }

    #[test]
    fn text_is_kept_exactly_as_it_was_copied() {
        assert_eq!(
            to_clip(text("  a\r\n\tb \n"), None, 0).unwrap().text,
            "  a\r\n\tb \n"
        );
    }

    #[test]
    fn blank_text_is_not_worth_keeping() {
        assert!(to_clip(text(""), None, 0).is_none());
        assert!(to_clip(text(" \r\n\t"), None, 0).is_none());
    }

    #[test]
    fn files_are_listed_one_per_line() {
        let files = Content::Files(vec!["C:\\a.txt".into(), "C:\\b.txt".into()]);
        let clip = to_clip(files, None, 0).unwrap();
        assert_eq!(clip.kind, Kind::Files);
        assert_eq!(clip.text, "C:\\a.txt\nC:\\b.txt");
        assert!(to_clip(Content::Files(vec![]), None, 0).is_none());
    }

    #[test]
    fn images_get_a_small_thumbnail_and_keep_the_original() {
        let pixels = Pixels {
            width: 400,
            height: 200,
            rgba: vec![255; 400 * 200 * 4],
        };
        let clip = to_clip(Content::Image(pixels.clone()), None, 0).unwrap();
        assert_eq!(clip.kind, Kind::Image);
        let image = clip.image.unwrap();
        assert_eq!((image.width, image.height), (400, 200));
        assert_eq!(picture::from_png(&image.png), Some(pixels));
        let thumbnail = picture::from_png(&image.thumbnail_png).unwrap();
        assert_eq!((thumbnail.width, thumbnail.height), (96, 48));
    }
}
