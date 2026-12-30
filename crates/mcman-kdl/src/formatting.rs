// `KdlDocument::autoformat` deletes a comment at the end of a line (kdl-org/kdl-rs#179, open as of
// kdl 6.7.1) and every blank line.

use std::borrow::Cow;

use kdl::{KdlDocument, KdlEntry, KdlError, KdlIdentifier};
use miette::Diagnostic;
use thiserror::Error;

use crate::loose::{tokens, TokenKind};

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
    let written: KdlDocument = text.parse()?;
    let body = text.strip_prefix(BYTE_ORDER_MARK).unwrap_or(text);
    let mark = &text[..text.len() - body.len()];
    let laid_out = lay_out(body, indent_of(body), 0, quoted_only_if_needed);

    unchanged_in_meaning(&written, format!("{mark}{laid_out}"))
}

pub fn format_at_depth(text: &str, indent: &str, depth: usize) -> Result<String, FormatError> {
    let written: KdlDocument = text.parse()?;
    let laid_out = lay_out(text, indent, depth, |word| word.into());

    unchanged_in_meaning(&written, laid_out)
}

fn unchanged_in_meaning(written: &KdlDocument, laid_out: String) -> Result<String, FormatError> {
    let says_the_same = laid_out
        .parse()
        .is_ok_and(|read| same_content(written, &read));

    if says_the_same {
        Ok(laid_out)
    } else {
        Err(FormatError::WouldChangeMeaning)
    }
}

struct SourceToken<'a> {
    kind: TokenKind,
    text: &'a str,
    newlines_before: usize,
    follows_semicolon: bool,
}

fn lay_out(
    text: &str,
    indent: &str,
    mut depth: usize,
    requoted: fn(&str) -> Cow<'_, str>,
) -> String {
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut laid_out = indent.repeat(depth);
    let mut previous = None;
    let mut is_continued = false;

    let tokens: Vec<SourceToken> = placed_tokens(text).collect();
    let on_a_one_line_block = on_a_one_line_block(&tokens);

    for (token, stays_on_the_line) in tokens.iter().zip(on_a_one_line_block) {
        if token.kind == TokenKind::Close {
            depth = depth.saturating_sub(1);
        }
        if let Some(previous) = previous {
            let newlines = if stays_on_the_line {
                0
            } else {
                newlines_between(previous, token)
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
            TokenKind::Word | TokenKind::QuotedString { .. } => {
                laid_out.push_str(&requoted(token.text));
            }
            TokenKind::LineComment => laid_out.push_str(token.text.trim_end()),
            _ => laid_out.push_str(token.text),
        }
        depth += usize::from(token.kind == TokenKind::Open);
        is_continued |= token.kind == TokenKind::LineContinuation;
        previous = Some(token.kind);
    }
    if previous.is_some() {
        laid_out.push_str(newline);
    }

    laid_out
}

fn on_a_one_line_block(tokens: &[SourceToken]) -> Vec<bool> {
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
                    Close | Open | LineComment | BlockComment { .. } | Slashdash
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

fn newlines_between(previous: TokenKind, next: &SourceToken) -> usize {
    use TokenKind::{Close, LineComment, Open, OpenParen, QuotedString, Word};

    let must_break = match (previous, next.kind) {
        (Open, Close) => return 0,
        (Open, LineComment) => false,
        (Open, _) | (_, Close) | (Close, Word | QuotedString { .. } | OpenParen) => true,
        (_, LineComment) => false,
        _ => next.follows_semicolon,
    };

    next.newlines_before.clamp(usize::from(must_break), 2)
}

fn is_joined(previous: TokenKind, next: TokenKind) -> bool {
    use TokenKind::{Close, CloseParen, Equals, Open, OpenParen, QuotedString, Slashdash, Word};

    matches!(previous, Equals | OpenParen | CloseParen)
        || matches!(next, Equals | CloseParen)
        || matches!(
            (previous, next),
            (Open, Close) | (Slashdash, Word | QuotedString { .. } | Open | OpenParen)
        )
}

fn indent_of(text: &str) -> &'static str {
    let lines_starting_with = |indent: char| {
        text.lines()
            .filter(|line| line.starts_with(indent) && !line.trim().is_empty())
            .count()
    };

    if lines_starting_with('\t') > lines_starting_with(' ') {
        TAB
    } else {
        SPACES
    }
}

fn placed_tokens(text: &str) -> impl Iterator<Item = SourceToken<'_>> {
    let mut newlines_before = 0;
    let mut follows_semicolon = false;

    tokens(text).into_iter().filter_map(move |token| {
        match token.kind {
            TokenKind::Space => {}
            TokenKind::Newline => newlines_before += 1,
            TokenKind::Semicolon => follows_semicolon = true,
            kind => {
                return Some(SourceToken {
                    kind,
                    text: &text[token.range],
                    newlines_before: std::mem::take(&mut newlines_before),
                    follows_semicolon: std::mem::take(&mut follows_semicolon),
                })
            }
        }

        None
    })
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
