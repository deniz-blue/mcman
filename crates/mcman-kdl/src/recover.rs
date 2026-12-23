use std::ops::Range;

use kdl::{KdlDocument, KdlEntry};
use miette::SourceSpan;

use crate::{
    loose::{LooseDocument, LooseEntry, TokenKind},
    DecodeError,
};

const ATTEMPTS: usize = 8;

pub struct Recovered {
    pub document: KdlDocument,
    pub text: String,
    pub errors: Vec<DecodeError>,
    pub blanked: Vec<Range<usize>>,
}

impl Recovered {
    pub fn is_blanked(&self, span: SourceSpan) -> bool {
        let start = span.offset();
        let end = start + span.len();

        self.blanked
            .iter()
            .any(|blanked| start < blanked.end && blanked.start < end)
    }
}

pub fn parse_recovering(text: &str) -> Recovered {
    let mut repair = Recovered {
        document: KdlDocument::new(),
        text: text.to_owned(),
        errors: Vec::new(),
        blanked: Vec::new(),
    };

    if let Ok(document) = text.parse::<KdlDocument>() {
        repair.document = document;
        return repair;
    }

    repair.close_structure();
    repair.drop_invalid_entries();
    repair.parse_until_it_holds();
    repair.errors.sort_by_key(|error| error.at.offset());

    repair
}

impl Recovered {
    fn report(&mut self, range: Range<usize>, message: impl Into<String>) {
        self.errors.push(DecodeError {
            message: message.into(),
            at: (range.start, range.len()).into(),
        });
    }

    fn blank(&mut self, range: Range<usize>) {
        let spaces: String = self.text[range.clone()]
            .bytes()
            .map(|byte| match byte {
                b'\n' | b'\r' => byte as char,
                _ => ' ',
            })
            .collect();

        self.text.replace_range(range.clone(), &spaces);
        self.blanked.push(range);
    }

    fn close_structure(&mut self) {
        let loose = LooseDocument::parse(&self.text);

        for range in loose.stray_closes.clone() {
            self.report(range.clone(), "this `}` closes no block");
            self.blank(range);
        }

        for token in &loose.unterminated {
            let what = match token.kind {
                TokenKind::BlockComment { .. } => "comment",
                _ => "string",
            };
            self.report(token.range.clone(), format!("this {what} is never closed"));
            self.blank(token.range.clone());
        }

        for open in LooseDocument::parse(&self.text).unclosed_blocks() {
            self.report(open..open + 1, "this `{` is never closed");
            self.blanked.push(self.text.len()..self.text.len() + 2);
            self.text.push_str("\n}");
        }
    }

    fn drop_invalid_entries(&mut self) {
        let loose = LooseDocument::parse(&self.text);
        let invalid: Vec<(Range<usize>, String)> = loose
            .walk()
            .into_iter()
            .flat_map(|(_, node)| &node.entries)
            .filter(|entry| !entry.disabled)
            .filter_map(|entry| Some((entry.range.clone(), why_invalid(&self.text, entry)?)))
            .collect();

        for (range, message) in invalid {
            self.report(range.clone(), message);
            self.blank(range);
        }
    }

    fn parse_until_it_holds(&mut self) {
        for _ in 0..ATTEMPTS {
            let error = match self.text.parse::<KdlDocument>() {
                Ok(document) => {
                    self.document = document;
                    return;
                }
                Err(error) => error,
            };

            for diagnostic in error.diagnostics {
                self.drop_around(diagnostic.span, diagnostic.message);
            }
        }
    }

    fn drop_around(&mut self, span: SourceSpan, message: Option<String>) {
        let offset = span.offset().min(self.text.len());

        if self.is_blanked((offset, 1).into()) {
            return;
        }

        let loose = LooseDocument::parse(&self.text);
        let node = loose
            .walk()
            .into_iter()
            .map(|(_, node)| node)
            .filter(|node| node.range.start <= offset && offset <= node.range.end)
            .next_back();
        let dropped = match node {
            Some(node) if node.name.range.end < node.header_end && offset <= node.header_end => {
                node.name.range.end..node.header_end
            }
            Some(node) => node.range.clone(),
            None => line_around(&self.text, offset),
        };
        let end = (offset + span.len().max(1)).min(self.text.len());

        self.report(
            offset..end.max(offset),
            message.unwrap_or_else(|| "syntax error".to_owned()),
        );
        self.blank(dropped);
    }
}

fn line_around(text: &str, offset: usize) -> Range<usize> {
    let before = &text.as_bytes()[..offset];
    let start = before
        .iter()
        .rposition(|byte| *byte == b'\n')
        .map_or(0, |newline| newline + 1);
    let end = text.as_bytes()[offset..]
        .iter()
        .position(|byte| *byte == b'\n')
        .map_or(text.len(), |newline| offset + newline);

    start..end
}

fn why_invalid(text: &str, entry: &LooseEntry) -> Option<String> {
    let error = KdlEntry::parse(&text[entry.range.clone()]).err()?;

    Some(match (&entry.key, &entry.value) {
        (Some(key), None) => format!("`{}` needs a value", key.text),
        (_, Some(value))
            if !value.quoted && value.text.starts_with(|first: char| first.is_ascii_digit()) =>
        {
            format!("`{}` needs quotes", value.text)
        }
        (_, Some(value)) if !value.quoted && value.text.contains('/') => {
            format!("`{}` needs quotes", value.text)
        }
        _ => error
            .diagnostics
            .into_iter()
            .find_map(|diagnostic| diagnostic.message)
            .unwrap_or_else(|| "syntax error".to_owned()),
    })
}
