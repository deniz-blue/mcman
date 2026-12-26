// `KdlDocument::autoformat` deletes a comment at the end of a line (kdl-org/kdl-rs#179, open as of
// kdl 6.7.1) and every blank line.

use std::borrow::Cow;

use kdl::{KdlDocument, KdlEntry, KdlError, KdlIdentifier};
use miette::Diagnostic;
use thiserror::Error;

const SPACES: &str = "    ";
const TAB: &str = "\t";
const BYTE_ORDER_MARK: char = '\u{feff}';

#[derive(Debug, Error, Diagnostic)]
pub enum FormatError {
    #[error(transparent)]
    #[diagnostic(transparent)]
    Syntax(#[from] KdlError),

    #[error("left as it is, because formatting it would change what it says")]
    WouldChangeMeaning,
}

pub fn format(text: &str) -> Result<String, FormatError> {
    let before: KdlDocument = text.parse()?;
    let body = text.strip_prefix(BYTE_ORDER_MARK).unwrap_or(text);
    let mark = &text[..text.len() - body.len()];
    let formatted = format!("{mark}{}", lay_out(body));
    let says_the_same = formatted
        .parse()
        .is_ok_and(|after| same_content(&before, &after));

    match says_the_same {
        true => Ok(formatted),
        false => Err(FormatError::WouldChangeMeaning),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TokenKind {
    Word,
    LineComment,
    BlockComment,
    Slashdash,
    Continuation,
    Open,
    Close,
    Equals,
    OpenParen,
    CloseParen,
    Semicolon,
    Newline,
    Space,
}

struct Placed<'a> {
    kind: TokenKind,
    text: &'a str,
    newlines_before: usize,
    follows_semicolon: bool,
}

fn lay_out(text: &str) -> String {
    let indent = indent_of(text);
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut laid_out = String::with_capacity(text.len());
    let mut depth = 0usize;
    let mut previous = None;
    let mut is_continued = false;

    let tokens: Vec<Placed> = placed_tokens(text).collect();
    let on_a_one_line_block = on_a_one_line_block(&tokens);

    for (token, stays_on_the_line) in tokens.iter().zip(on_a_one_line_block) {
        if token.kind == TokenKind::Close {
            depth = depth.saturating_sub(1);
        }
        if let Some(previous) = previous {
            let newlines = match stays_on_the_line {
                true => 0,
                false => newlines_between(previous, token),
            };
            match newlines {
                0 if is_joined(previous, token.kind) => {}
                0 => laid_out.push(' '),
                newlines => {
                    let continuation = usize::from(is_continued && newlines == 1);
                    laid_out.push_str(&newline.repeat(newlines));
                    laid_out.push_str(&indent.repeat(depth + continuation));
                    is_continued = false;
                }
            }
        }
        match token.kind {
            TokenKind::Word => laid_out.push_str(&quoted_only_if_needed(token.text)),
            TokenKind::LineComment => laid_out.push_str(token.text.trim_end()),
            _ => laid_out.push_str(token.text),
        }
        depth += usize::from(token.kind == TokenKind::Open);
        is_continued |= token.kind == TokenKind::Continuation;
        previous = Some(token.kind);
    }
    if previous.is_some() {
        laid_out.push_str(newline);
    }

    laid_out
}

fn on_a_one_line_block(tokens: &[Placed]) -> Vec<bool> {
    let mut staying = vec![false; tokens.len()];

    for (open, _) in tokens
        .iter()
        .enumerate()
        .filter(|(_, token)| token.kind == TokenKind::Open)
    {
        let inside = &tokens[open + 1..];
        let ending = inside.iter().position(|token| {
            use TokenKind::{BlockComment, Close, LineComment, Open, Slashdash};

            token.newlines_before > 0
                || matches!(
                    token.kind,
                    Close | Open | LineComment | BlockComment | Slashdash
                )
        });
        let Some(length) = ending.filter(|length| *length > 0) else {
            continue;
        };
        let close = &inside[length];
        let is_one_node = inside[1..length]
            .iter()
            .all(|token| !token.follows_semicolon);
        if close.kind == TokenKind::Close && close.newlines_before == 0 && is_one_node {
            staying[open + 1] = true;
            staying[open + 1 + length] = true;
        }
    }

    staying
}

fn newlines_between(previous: TokenKind, next: &Placed) -> usize {
    use TokenKind::{Close, LineComment, Open, OpenParen, Word};

    let must_break = match (previous, next.kind) {
        (Open, Close) => return 0,
        (Open, LineComment) => false,
        (Open, _) | (_, Close) | (Close, Word | OpenParen) => true,
        (_, LineComment) => false,
        _ => next.follows_semicolon,
    };

    next.newlines_before.clamp(usize::from(must_break), 2)
}

fn is_joined(previous: TokenKind, next: TokenKind) -> bool {
    use TokenKind::{Close, CloseParen, Equals, Open, OpenParen, Slashdash, Word};

    matches!(previous, Equals | OpenParen | CloseParen)
        || matches!(next, Equals | CloseParen)
        || matches!(
            (previous, next),
            (Open, Close) | (Slashdash, Word | Open | OpenParen)
        )
}

fn indent_of(text: &str) -> &'static str {
    let lines_starting_with = |indent: char| {
        text.lines()
            .filter(|line| line.starts_with(indent) && !line.trim().is_empty())
            .count()
    };

    match lines_starting_with('\t') > lines_starting_with(' ') {
        true => TAB,
        false => SPACES,
    }
}

fn placed_tokens(text: &str) -> impl Iterator<Item = Placed<'_>> {
    let mut rest = text;
    let mut newlines_before = 0;
    let mut follows_semicolon = false;

    std::iter::from_fn(move || {
        while let Some((kind, length)) = first_token(rest) {
            let (text, after) = rest.split_at(length);
            rest = after;

            match kind {
                TokenKind::Space => {}
                TokenKind::Newline => newlines_before += 1,
                TokenKind::Semicolon => follows_semicolon = true,
                _ => {
                    return Some(Placed {
                        kind,
                        text,
                        newlines_before: std::mem::take(&mut newlines_before),
                        follows_semicolon: std::mem::take(&mut follows_semicolon),
                    })
                }
            }
        }

        None
    })
}

fn is_newline(c: char) -> bool {
    matches!(
        c,
        '\r' | '\n' | '\u{85}' | '\u{b}' | '\u{c}' | '\u{2028}' | '\u{2029}'
    )
}

fn is_space(c: char) -> bool {
    c.is_whitespace() && !is_newline(c)
}

fn length_while(text: &str, wanted: impl Fn(char) -> bool) -> usize {
    text.find(|c| !wanted(c)).unwrap_or(text.len())
}

fn first_token(text: &str) -> Option<(TokenKind, usize)> {
    let first = text.chars().next()?;
    let alone = |kind| (kind, first.len_utf8());

    Some(match first {
        '\r' if text.starts_with("\r\n") => (TokenKind::Newline, 2),
        _ if is_newline(first) => alone(TokenKind::Newline),
        _ if is_space(first) => (TokenKind::Space, length_while(text, is_space)),
        '/' if text.starts_with("//") => (
            TokenKind::LineComment,
            length_while(text, |c| !is_newline(c)),
        ),
        '/' if text.starts_with("/*") => (TokenKind::BlockComment, block_comment_length(text)),
        '/' if text.starts_with("/-") => (TokenKind::Slashdash, 2),
        '\\' => alone(TokenKind::Continuation),
        '{' => alone(TokenKind::Open),
        '}' => alone(TokenKind::Close),
        '=' => alone(TokenKind::Equals),
        '(' => alone(TokenKind::OpenParen),
        ')' => alone(TokenKind::CloseParen),
        ';' => alone(TokenKind::Semicolon),
        _ => (TokenKind::Word, word_length(text).max(first.len_utf8())),
    })
}

fn block_comment_length(text: &str) -> usize {
    let mut depth = 0usize;
    let mut at = 0;

    while let Some(next) = text[at..].chars().next() {
        if text[at..].starts_with("/*") {
            depth += 1;
            at += 2;
        } else if text[at..].starts_with("*/") {
            depth -= 1;
            at += 2;
            if depth == 0 {
                return at;
            }
        } else {
            at += next.len_utf8();
        }
    }

    text.len()
}

fn word_length(text: &str) -> usize {
    let hashes = text.len() - text.trim_start_matches('#').len();
    if text[hashes..].starts_with('"') {
        return string_length(text, hashes);
    }

    hashes
        + length_while(&text[hashes..], |c| {
            !c.is_whitespace() && !is_newline(c) && !"{}()=;\\/\"#".contains(c)
        })
}

fn string_length(text: &str, hashes: usize) -> usize {
    let quote = match text[hashes..].starts_with("\"\"\"") {
        true => "\"\"\"",
        false => "\"",
    };
    let closing = format!("{quote}{}", &text[..hashes]);
    let mut at = hashes + quote.len();

    while !text[at..].starts_with(&closing) {
        let mut rest = text[at..].chars();
        let Some(next) = rest.next() else {
            return text.len();
        };
        at += next.len_utf8();
        if next == '\\' && hashes == 0 {
            at += rest.next().map_or(0, char::len_utf8);
        }
    }

    at + closing.len()
}

fn quoted_only_if_needed(word: &str) -> Cow<'_, str> {
    let opening = word.trim_start_matches('#');
    if !opening.starts_with('"') || opening.starts_with("\"\"\"") {
        return word.into();
    }
    let bare = KdlEntry::parse(word).ok().and_then(|quoted| {
        let bare = quoted.value().to_string();
        let reads_back = KdlEntry::parse(&bare).is_ok_and(|read| read.value() == quoted.value());

        (!bare.starts_with('"') && reads_back).then_some(bare)
    });

    bare.map_or(word.into(), Cow::Owned)
}

fn same_content(one: &KdlDocument, other: &KdlDocument) -> bool {
    let named = |name: Option<&KdlIdentifier>| name.map(|name| name.value().to_owned());

    one.nodes().len() == other.nodes().len()
        && one.nodes().iter().zip(other.nodes()).all(|(one, other)| {
            one.name().value() == other.name().value()
                && named(one.ty()) == named(other.ty())
                && one.entries().len() == other.entries().len()
                && one
                    .entries()
                    .iter()
                    .zip(other.entries())
                    .all(|(one, other)| {
                        named(one.name()) == named(other.name())
                            && named(one.ty()) == named(other.ty())
                            && one.value() == other.value()
                    })
                && match (one.children(), other.children()) {
                    (Some(one), Some(other)) => same_content(one, other),
                    (one, other) => one.is_none() && other.is_none(),
                }
        })
}
