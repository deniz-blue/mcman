use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    Space,
    Newline,
    LineComment,
    BlockComment { terminated: bool },
    Slashdash,
    LineContinuation,
    Semicolon,
    Open,
    Close,
    Equals,
    TypeAnnotation,
    Word,
    QuotedString { terminated: bool },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub range: Range<usize>,
}

pub fn tokens(text: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut start = 0;

    while start < text.len() {
        let (kind, length) = next(&text[start..]);
        tokens.push(Token {
            kind,
            range: start..start + length,
        });
        start += length;
    }

    tokens
}

fn next(rest: &str) -> (TokenKind, usize) {
    let first = rest.chars().next().unwrap_or_default();

    match first {
        '{' => (TokenKind::Open, 1),
        '}' => (TokenKind::Close, 1),
        ';' => (TokenKind::Semicolon, 1),
        '=' => (TokenKind::Equals, 1),
        '\\' => (TokenKind::LineContinuation, 1),
        '\r' if rest.starts_with("\r\n") => (TokenKind::Newline, 2),
        first if is_newline(first) => (TokenKind::Newline, first.len_utf8()),
        first if is_space(first) => (TokenKind::Space, length_while(rest, is_space)),
        '/' if rest.starts_with("//") => (TokenKind::LineComment, line_length(rest)),
        '/' if rest.starts_with("/*") => block_comment(rest),
        '/' if rest.starts_with("/-") => (TokenKind::Slashdash, 2),
        '(' => (TokenKind::TypeAnnotation, annotation_length(rest)),
        '"' => string(rest, 0),
        '#' if opens_raw_string(rest) => {
            string(rest, length_while(rest, |character| character == '#'))
        }
        _ => (TokenKind::Word, word_length(rest)),
    }
}

fn is_newline(character: char) -> bool {
    matches!(
        character,
        '\n' | '\r' | '\u{85}' | '\u{b}' | '\u{c}' | '\u{2028}' | '\u{2029}'
    )
}

fn is_space(character: char) -> bool {
    character == '\u{feff}' || (character.is_whitespace() && !is_newline(character))
}

fn length_while(rest: &str, keeps: impl Fn(char) -> bool) -> usize {
    rest.find(|character| !keeps(character))
        .unwrap_or(rest.len())
}

fn line_length(rest: &str) -> usize {
    length_while(rest, |character| !is_newline(character))
}

fn block_comment(rest: &str) -> (TokenKind, usize) {
    let mut depth = 0usize;
    let mut at = 0;

    while at < rest.len() {
        let here = &rest[at..];

        if here.starts_with("/*") {
            depth += 1;
            at += 2;
        } else if here.starts_with("*/") {
            depth -= 1;
            at += 2;
            if depth == 0 {
                return (TokenKind::BlockComment { terminated: true }, at);
            }
        } else {
            at += here.chars().next().map_or(1, char::len_utf8);
        }
    }

    (TokenKind::BlockComment { terminated: false }, rest.len())
}

fn annotation_length(rest: &str) -> usize {
    let line = &rest[..line_length(rest)];

    line.find(')').map_or(line.len(), |close| close + 1)
}

fn opens_raw_string(rest: &str) -> bool {
    rest.trim_start_matches('#').starts_with('"')
}

fn string(rest: &str, hashes: usize) -> (TokenKind, usize) {
    let body = &rest[hashes..];
    let quotes = if body.starts_with("\"\"\"") { 3 } else { 1 };
    let closing = format!("{}{}", &"\"\"\""[..quotes], "#".repeat(hashes));
    let mut at = hashes + quotes;

    while at < rest.len() {
        let here = &rest[at..];

        if here.starts_with(&closing) {
            return (
                TokenKind::QuotedString { terminated: true },
                at + closing.len(),
            );
        }

        let character = here.chars().next().unwrap_or_default();
        if quotes == 1 && is_newline(character) {
            break;
        }

        at += character.len_utf8();
        if character == '\\' && hashes == 0 {
            let after = &rest[at..];
            at += match length_while(after, |next| is_space(next) || is_newline(next)) {
                0 => after.chars().next().map_or(0, char::len_utf8),
                blank => blank,
            };
        }
    }

    (TokenKind::QuotedString { terminated: false }, at)
}

fn word_length(rest: &str) -> usize {
    let ends_a_word = |at: usize, character: char| {
        let comment = ["//", "/*", "/-"]
            .iter()
            .any(|start| rest[at..].starts_with(start));
        let in_a_url = rest[..at].ends_with(':');

        is_space(character)
            || is_newline(character)
            || "{};=\"\\()".contains(character)
            || (comment && !in_a_url)
    };

    rest.char_indices()
        .skip(1)
        .find(|(at, character)| ends_a_word(*at, *character))
        .map_or(rest.len(), |(at, _)| at)
}
