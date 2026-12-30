use kdl::KdlEntry;

use crate::loose::{
    tokens, LooseBlock, LooseDocument, LooseEntry, LooseNode, LooseWord, Token, TokenKind,
};

struct Parser<'a> {
    text: &'a str,
    tokens: Vec<Token>,
    at: usize,
    stray_closes: Vec<std::ops::Range<usize>>,
}

pub fn parse(text: &str) -> LooseDocument {
    let tokens = tokens(text);
    let unterminated = tokens
        .iter()
        .filter(|token| {
            matches!(
                token.kind,
                TokenKind::QuotedString { terminated: false }
                    | TokenKind::BlockComment { terminated: false }
            )
        })
        .cloned()
        .collect();
    let mut parser = Parser {
        text,
        tokens,
        at: 0,
        stray_closes: Vec::new(),
    };
    let (nodes, _) = parser.nodes(false);

    LooseDocument {
        nodes,
        stray_closes: parser.stray_closes,
        unterminated,
    }
}

impl Parser<'_> {
    fn peek(&self) -> Option<Token> {
        self.tokens.get(self.at).cloned()
    }

    fn nodes(&mut self, nested: bool) -> (Vec<LooseNode>, Option<usize>) {
        let mut nodes = Vec::new();
        let mut disabled = false;

        while let Some(token) = self.peek() {
            match token.kind {
                TokenKind::Word | TokenKind::QuotedString { .. } => {
                    nodes.push(self.node(std::mem::take(&mut disabled)));
                    continue;
                }
                TokenKind::Slashdash => disabled = true,
                TokenKind::Close if nested => {
                    self.at += 1;
                    return (nodes, Some(token.range.start));
                }
                TokenKind::Close => self.stray_closes.push(token.range.clone()),
                TokenKind::OpenParen => self.skip_annotation(),
                TokenKind::Open => {
                    self.at += 1;
                    nodes.extend(self.nodes(true).0);
                    continue;
                }
                _ => {}
            }
            self.at += 1;
        }

        (nodes, None)
    }

    fn node(&mut self, disabled: bool) -> LooseNode {
        let name = self.word();
        let mut node = LooseNode {
            range: name.range.start..name.range.end,
            header_end: self.text.len(),
            name,
            entries: Vec::new(),
            block: None,
            disabled,
        };
        self.header(&mut node);
        node.range.end = match &node.block {
            Some(block) => block.close.map_or(self.text.len(), |close| close + 1),
            None => node.header_end,
        };

        node
    }

    fn header(&mut self, node: &mut LooseNode) {
        let mut disabled = false;

        while let Some(token) = self.peek() {
            match token.kind {
                TokenKind::Word | TokenKind::QuotedString { .. } => {
                    let entry = self.entry(std::mem::take(&mut disabled));
                    node.entries.push(entry);
                    continue;
                }
                TokenKind::Newline
                | TokenKind::Semicolon
                | TokenKind::LineComment
                | TokenKind::Close => {
                    node.header_end = token.range.start;
                    return;
                }
                TokenKind::Open if disabled => {
                    disabled = false;
                    self.at += 1;
                    self.nodes(true);
                    continue;
                }
                TokenKind::Open => {
                    node.header_end = token.range.start;
                    self.at += 1;
                    let (nodes, close) = self.nodes(true);
                    node.block = Some(LooseBlock {
                        open: token.range.start,
                        close,
                        nodes,
                    });
                    return;
                }
                TokenKind::Slashdash => disabled = true,
                TokenKind::LineContinuation => self.skip_line(),
                TokenKind::OpenParen => self.skip_annotation(),
                _ => {}
            }
            self.at += 1;
        }
    }

    fn skip_annotation(&mut self) {
        while let Some((at, kind)) = self.next_on_the_line() {
            self.at = at;
            if kind == TokenKind::CloseParen {
                return;
            }
        }
    }

    fn next_on_the_line(&self) -> Option<(usize, TokenKind)> {
        let next = self.tokens.get(self.at + 1)?;

        (next.kind != TokenKind::Newline).then_some((self.at + 1, next.kind))
    }

    fn skip_line(&mut self) {
        while self
            .tokens
            .get(self.at + 1)
            .is_some_and(|token| matches!(token.kind, TokenKind::Space | TokenKind::LineComment))
        {
            self.at += 1;
        }
        if self
            .tokens
            .get(self.at + 1)
            .is_some_and(|token| token.kind == TokenKind::Newline)
        {
            self.at += 1;
        }
    }

    fn next_after_spaces(&self, from: usize) -> Option<(usize, TokenKind)> {
        self.tokens[from..]
            .iter()
            .enumerate()
            .find(|(_, token)| token.kind != TokenKind::Space)
            .map(|(offset, token)| (from + offset, token.kind))
    }

    fn entry(&mut self, disabled: bool) -> LooseEntry {
        let first = self.word();
        let Some((equals, TokenKind::Equals)) = self.next_after_spaces(self.at) else {
            return LooseEntry {
                range: first.range.clone(),
                key: None,
                value: Some(first),
                disabled,
            };
        };
        self.at = equals + 1;
        let mut end = self.tokens[equals].range.end;
        let value = match self.next_after_spaces(self.at) {
            Some((at, TokenKind::Word | TokenKind::QuotedString { .. })) => {
                self.at = at;
                let value = self.word();
                end = value.range.end;
                Some(value)
            }
            _ => None,
        };

        LooseEntry {
            range: first.range.start..end,
            key: Some(first),
            value,
            disabled,
        }
    }

    fn word(&mut self) -> LooseWord {
        let token = self.tokens[self.at].clone();
        self.at += 1;
        let written = &self.text[token.range.clone()];
        let quoted = matches!(token.kind, TokenKind::QuotedString { .. });
        let text = if quoted {
            unquoted(written)
        } else {
            written.to_owned()
        };

        LooseWord {
            text,
            range: token.range,
            quoted,
        }
    }
}

fn unquoted(written: &str) -> String {
    let parsed = KdlEntry::parse(written)
        .ok()
        .and_then(|entry| entry.value().as_string().map(str::to_owned));

    parsed.unwrap_or_else(|| written.trim_start_matches('#').trim_matches('"').to_owned())
}
