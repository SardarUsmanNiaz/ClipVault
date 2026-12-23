//! Short, readable descriptions of items for the list and the preview.

use crate::classify::Kind;
use crate::store::{Clip, Source};

const TITLE_LENGTH: usize = 200;

/// One line that represents the item in the list.
pub fn title(clip: &Clip) -> String {
    match clip.kind {
        Kind::Image => match clip.dimensions {
            Some((width, height)) => format!("Image {width} x {height}"),
            None => "Image".into(),
        },
        Kind::Files => {
            let mut paths = clip.text.lines();
            let first = paths.next().unwrap_or_default();
            let name = first.rsplit(['\\', '/']).find(|part| !part.is_empty());
            let name = name.unwrap_or(first);
            match paths.count() {
                0 => name.into(),
                more => format!("{name} and {more} more"),
            }
        }
        Kind::Text | Kind::Link | Kind::Code => {
            let line = clip.text.lines().find(|line| !line.trim().is_empty());
            let Some(line) = line else {
                return "Blank text".into();
            };
            let mut title = String::new();
            for word in line.split_whitespace() {
                if !title.is_empty() {
                    title.push(' ');
                }
                title.push_str(word);
                if title.len() > TITLE_LENGTH * 4 {
                    break;
                }
            }
            title.chars().take(TITLE_LENGTH).collect()
        }
    }
}

/// How long ago something was copied. Both times are in milliseconds.
pub fn age(copied_at: i64, now: i64) -> String {
    let minutes = (now - copied_at).max(0) / 60_000;
    let hours = minutes / 60;
    let days = hours / 24;
    if minutes == 0 {
        "Just now".into()
    } else if hours == 0 {
        format!("{minutes} min ago")
    } else if days == 0 {
        format!("{} ago", count(hours, "hour"))
    } else if days < 30 {
        format!("{} ago", count(days, "day"))
    } else if days < 365 {
        format!("{} ago", count(days / 30, "month"))
    } else {
        format!("{} ago", count(days / 365, "year"))
    }
}

/// Where an item came from. Says "Probably" when Windows wasn't sure.
pub fn source(source: Option<&Source>) -> String {
    match source {
        Some(source) if source.certain => source.app.clone(),
        Some(source) => format!("Probably {}", source.app),
        None => "Unknown app".into(),
    }
}

/// How big an item is, in the unit that suits its kind.
pub fn size(clip: &Clip) -> String {
    let lines = clip.text.lines().count() as i64;
    let characters = || count(clip.text.chars().count() as i64, "character");
    match clip.kind {
        Kind::Image => match clip.dimensions {
            Some((width, height)) => format!("{width} x {height} pixels"),
            None => "Unknown size".into(),
        },
        Kind::Files => count(lines, "item"),
        Kind::Code => format!("{}, {}", characters(), count(lines, "line")),
        Kind::Text | Kind::Link => characters(),
    }
}

/// A readable amount of storage.
pub fn bytes(count: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    let size = count as f64;
    if size < MB {
        format!("{} KB", count.div_ceil(1024))
    } else if size < 1024.0 * MB {
        format!("{:.1} MB", size / MB)
    } else {
        format!("{:.1} GB", size / (1024.0 * MB))
    }
}

fn count(number: i64, unit: &str) -> String {
    let plural = if number == 1 { "" } else { "s" };
    format!("{number} {unit}{plural}")
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: i64 = 60 * 1000;
    const HOUR: i64 = 60 * MINUTE;
    const DAY: i64 = 24 * HOUR;

    fn clip(kind: Kind, text: &str) -> Clip {
        Clip {
            id: 1,
            kind,
            text: text.into(),
            source: None,
            copied_at: 0,
            pinned: false,
            dimensions: (kind == Kind::Image).then_some((1280, 720)),
        }
    }

    #[test]
    fn titles_are_the_first_line_with_content_and_tidy_spacing() {
        assert_eq!(
            title(&clip(Kind::Text, "\n\n  Hello \t  there  \nmore")),
            "Hello there"
        );
    }

    #[test]
    fn long_titles_are_cut_without_breaking_characters() {
        let shown = title(&clip(Kind::Text, &"é".repeat(5000)));
        assert_eq!(shown.chars().count(), 200);
    }

    #[test]
    fn text_that_is_only_spaces_still_gets_a_title() {
        assert_eq!(title(&clip(Kind::Text, " \n ")), "Blank text");
    }

    #[test]
    fn images_and_files_have_helpful_titles() {
        assert_eq!(title(&clip(Kind::Image, "")), "Image 1280 x 720");
        assert_eq!(title(&clip(Kind::Files, "C:\\docs\\plan.pdf")), "plan.pdf");
        assert_eq!(
            title(&clip(Kind::Files, "C:\\a\\one.txt\nC:\\a\\two.txt\nC:\\b")),
            "one.txt and 2 more"
        );
    }

    #[test]
    fn ages_read_naturally() {
        for (elapsed, expected) in [
            (0, "Just now"),
            (59 * 1000, "Just now"),
            (MINUTE, "1 min ago"),
            (59 * MINUTE, "59 min ago"),
            (HOUR, "1 hour ago"),
            (23 * HOUR, "23 hours ago"),
            (DAY, "1 day ago"),
            (29 * DAY, "29 days ago"),
            (30 * DAY, "1 month ago"),
            (364 * DAY, "12 months ago"),
            (800 * DAY, "2 years ago"),
        ] {
            assert_eq!(age(1000, 1000 + elapsed), expected, "{elapsed}");
        }
    }

    #[test]
    fn a_clock_that_moved_backwards_is_not_shown_as_a_negative_age() {
        assert_eq!(age(10 * MINUTE, 0), "Just now");
    }

    #[test]
    fn sources_never_claim_more_than_we_know() {
        let from = |certain| Source {
            app: "Chrome".into(),
            certain,
        };
        assert_eq!(source(Some(&from(true))), "Chrome");
        assert_eq!(source(Some(&from(false))), "Probably Chrome");
        assert_eq!(source(None), "Unknown app");
    }

    #[test]
    fn sizes_suit_the_kind() {
        assert_eq!(size(&clip(Kind::Text, "é")), "1 character");
        assert_eq!(size(&clip(Kind::Code, "a\nb")), "3 characters, 2 lines");
        assert_eq!(size(&clip(Kind::Image, "")), "1280 x 720 pixels");
        assert_eq!(size(&clip(Kind::Files, "C:\\a")), "1 item");
        assert_eq!(size(&clip(Kind::Files, "C:\\a\nC:\\b")), "2 items");
    }

    #[test]
    fn storage_is_readable() {
        assert_eq!(bytes(900), "1 KB");
        assert_eq!(bytes(340 * 1024), "340 KB");
        assert_eq!(bytes(5 * 1024 * 1024 / 2), "2.5 MB");
        assert_eq!(bytes(3 * 1024 * 1024 * 1024), "3.0 GB");
    }
}
