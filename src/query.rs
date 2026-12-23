//! Turns what someone types in the search box into something we can match.
//!
//! Plain words just work. Power users can add `app:chrome`, `type:link`,
//! `is:pinned` and "exact phrases".

use crate::classify::Kind;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    /// Lowercase words or phrases. An item has to contain all of them.
    pub words: Vec<String>,
    /// Lowercase part of the source app's name.
    pub app: Option<String>,
    pub kind: Option<Kind>,
    pub pinned: bool,
}

pub fn parse(input: &str) -> Query {
    let mut query = Query::default();
    for token in tokens(&input.to_lowercase()) {
        let filter = if token.quoted {
            None
        } else {
            token.text.split_once(':')
        };
        match filter {
            Some(("app" | "type", "")) => {}
            Some(("app", app)) => query.app = Some(app.into()),
            Some(("is", "pinned")) => query.pinned = true,
            Some(("type", name)) if kind_named(name).is_some() => query.kind = kind_named(name),
            _ => query.words.push(token.text),
        }
    }
    query
}

/// The kind behind a name such as "links" or "image".
pub fn kind_named(name: &str) -> Option<Kind> {
    match name.trim_end_matches('s') {
        "text" => Some(Kind::Text),
        "link" => Some(Kind::Link),
        "code" => Some(Kind::Code),
        "image" => Some(Kind::Image),
        "file" => Some(Kind::Files),
        _ => None,
    }
}

struct Token {
    text: String,
    /// It started with a quote, so it's a phrase and never a filter.
    quoted: bool,
}

fn tokens(input: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut text = String::new();
    let mut quoted = false;
    let mut in_quotes = false;
    // The space at the end finishes the last token.
    for c in input.chars().chain([' ']) {
        // Quotes in the middle of a word are part of it, as in print("hi").
        let opens = c == '"' && (text.is_empty() || text == "app:");
        if in_quotes && c == '"' {
            in_quotes = false;
        } else if opens {
            in_quotes = true;
            quoted = text.is_empty();
        } else if c.is_whitespace() && !in_quotes {
            if !text.is_empty() {
                tokens.push(Token {
                    text: std::mem::take(&mut text),
                    quoted,
                });
            }
            quoted = false;
        } else {
            text.push(c);
        }
    }
    // A quote that is still open while typing.
    let rest = text.trim_end();
    if !rest.is_empty() {
        tokens.push(Token {
            text: rest.into(),
            quoted,
        });
    }
    tokens
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(input: &str) -> Vec<String> {
        parse(input).words
    }

    #[test]
    fn words_are_split_and_lowercased() {
        assert_eq!(words("  Git   REBASE "), ["git", "rebase"]);
    }

    #[test]
    fn quoted_phrases_stay_together() {
        assert_eq!(words("\"Hello World\" again"), ["hello world", "again"]);
    }

    #[test]
    fn an_unfinished_quote_still_searches_while_typing() {
        assert_eq!(words("\"hello wor"), ["hello wor"]);
    }

    #[test]
    fn filters_are_recognised_and_removed_from_the_words() {
        let query = parse("app:Chrome type:link is:pinned invoice");
        assert_eq!(
            query,
            Query {
                words: vec!["invoice".into()],
                app: Some("chrome".into()),
                kind: Some(Kind::Link),
                pinned: true,
            }
        );
    }

    #[test]
    fn app_names_with_spaces_can_be_quoted() {
        assert_eq!(
            parse("app:\"Windows Terminal\"").app.as_deref(),
            Some("windows terminal")
        );
    }

    #[test]
    fn every_kind_has_a_filter_and_plurals_work() {
        for (input, kind) in [
            ("type:text", Kind::Text),
            ("type:links", Kind::Link),
            ("type:code", Kind::Code),
            ("type:images", Kind::Image),
            ("type:file", Kind::Files),
        ] {
            assert_eq!(parse(input).kind, Some(kind), "{input}");
        }
    }

    #[test]
    fn unknown_filters_are_searched_as_plain_text() {
        assert_eq!(
            words("https://a.com type:banana"),
            ["https://a.com", "type:banana"]
        );
    }

    #[test]
    fn a_filter_with_no_value_yet_is_ignored() {
        assert_eq!(parse("app: type:"), Query::default());
    }
}
