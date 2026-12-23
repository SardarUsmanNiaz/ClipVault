//! Works out what kind of thing a piece of copied content is.

/// The numbers are saved in the history, so they must never change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Text = 0,
    Link = 1,
    Code = 2,
    Image = 3,
    Files = 4,
}

impl Kind {
    pub const ALL: [Kind; 5] = [Kind::Text, Kind::Link, Kind::Code, Kind::Image, Kind::Files];

    pub fn from_number(number: u8) -> Option<Kind> {
        Kind::ALL.into_iter().find(|kind| *kind as u8 == number)
    }
}

/// Looking at the start of a long text is enough to recognise it.
const LINES_TO_CHECK: usize = 200;

/// Guesses the kind of a copied piece of text.
pub fn classify(text: &str) -> Kind {
    let text = text.trim();
    if is_link(text) {
        Kind::Link
    } else if is_command(text) || is_code(text) {
        Kind::Code
    } else {
        Kind::Text
    }
}

fn is_link(text: &str) -> bool {
    let starts_like_one = ["https://", "http://", "ftp://", "mailto:", "www."]
        .iter()
        .any(|start| text.len() > start.len() && text.starts_with(start));
    starts_like_one && !text.contains(char::is_whitespace)
}

fn is_command(text: &str) -> bool {
    const TOOLS: [&str; 24] = [
        "apt", "az", "brew", "cargo", "choco", "curl", "docker", "dotnet", "gh", "git", "go",
        "kubectl", "node", "npm", "npx", "pip", "pnpm", "python", "rustup", "ssh", "sudo", "uv",
        "winget", "yarn",
    ];
    const ACTIONS: [&str; 20] = [
        "add", "apply", "branch", "build", "checkout", "clone", "commit", "exec", "fetch", "get",
        "init", "install", "log", "merge", "pull", "push", "run", "stash", "status", "test",
    ];
    if text.lines().count() != 1 {
        return false;
    }
    let mut words = text.split_whitespace();
    let is_tool = words.next().is_some_and(|word| TOOLS.contains(&word));
    is_tool
        && words
            .enumerate()
            .any(|(i, word)| word.starts_with('-') || (i == 0 && ACTIONS.contains(&word)))
}

fn is_code(text: &str) -> bool {
    let encloses = |open, close| text.starts_with(open) && text.ends_with(close);
    let is_json = (encloses('{', '}') || encloses('[', ']')) && text.contains("\":");
    let is_markup = encloses('<', '>') && (text.contains("</") || text.contains("/>"));
    let is_sql = text.starts_with("SELECT ") && text.contains("FROM ");
    let starts_like_code = ["#include", "#!/", "<?php", "<?xml", "<!DOCTYPE"]
        .iter()
        .any(|start| text.starts_with(start));
    if is_json || is_markup || is_sql || starts_like_code {
        return true;
    }

    // Any one of these can appear in normal writing, so look for two.
    const LINE_STARTS: [&str; 17] = [
        "async ",
        "class ",
        "const ",
        "def ",
        "export ",
        "fn ",
        "for (",
        "function ",
        "if (",
        "impl ",
        "import ",
        "let ",
        "private ",
        "pub ",
        "public ",
        "return ",
        "var ",
    ];
    const SYMBOLS: [&str; 8] = ["=>", "->", "::", "==", "!=", "&&", "||", "()"];
    let lines = || text.lines().take(LINES_TO_CHECK).map(str::trim);

    let starts = LINE_STARTS
        .iter()
        .filter(|start| lines().any(|line| line.starts_with(**start)))
        .count();
    let symbols = SYMBOLS
        .iter()
        .filter(|symbol| lines().any(|line| line.contains(**symbol)))
        .count();
    let endings = [';', '{', '}']
        .iter()
        .filter(|ending| lines().any(|line| line.ends_with(**ending)))
        .count();
    starts + symbols + endings >= 2
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_single_web_address_is_a_link() {
        assert_eq!(classify("https://example.com/invoice/4411"), Kind::Link);
        assert_eq!(classify("  http://localhost:3000/a?b=c \r\n"), Kind::Link);
        assert_eq!(classify("www.example.com"), Kind::Link);
    }

    #[test]
    fn a_sentence_containing_a_web_address_is_text() {
        assert_eq!(classify("See https://example.com for details"), Kind::Text);
    }

    #[test]
    fn everyday_writing_is_text() {
        for text in [
            "Hi Sara, thanks for the update. Let's meet on Monday (10am).",
            "Shopping: milk, eggs; bread",
            "12 Main Street\nLahore\nPakistan",
            "Let me know if you want to import the furniture.",
            "",
        ] {
            assert_eq!(classify(text), Kind::Text, "{text:?}");
        }
    }

    #[test]
    fn program_source_is_code() {
        for text in [
            "fn main() {\n    println!(\"hi\");\n}",
            "const total = items.reduce((a, b) => a + b, 0);",
            "def greet(name):\n    return f\"Hello {name}\"",
            "SELECT id, name FROM users WHERE active = 1;",
            "{\n  \"name\": \"clipvault\",\n  \"private\": true\n}",
            "<div class=\"card\">\n  <p>Hello</p>\n</div>",
            "#include <stdio.h>",
        ] {
            assert_eq!(classify(text), Kind::Code, "{text:?}");
        }
    }

    #[test]
    fn terminal_commands_are_code() {
        for text in [
            "git rebase --onto main feature",
            "npm install --save-dev vite",
            "docker run -it ubuntu bash",
            "cargo build --release",
        ] {
            assert_eq!(classify(text), Kind::Code, "{text:?}");
        }
    }
}
