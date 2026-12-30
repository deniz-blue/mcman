use std::{collections::HashMap, ops::Range};

use kdl::{KdlDocument, KdlError, KdlNode};
use mcman_kdl::{
    indent_unit,
    loose::{tokens, LooseDocument, TokenKind},
    newline_of,
};
use miette::SourceSpan;

use crate::{
    kdl::{analysis::map_starts, nodes},
    EditError, EntryId, InsertionPoint,
};

#[derive(Clone, Copy)]
enum CommentsAbove {
    Stay,
    Move,
}

pub struct ManifestDraft {
    pub text: String,
    pub document: KdlDocument,
}

impl ManifestDraft {
    pub fn of(text: &str) -> Result<Self, EditError> {
        Ok(Self {
            document: parsed(text)?,
            text: text.to_owned(),
        })
    }

    pub fn replace(&mut self, range: Range<usize>, with: &str) -> Result<(), EditError> {
        let mut text = self.text.clone();
        text.replace_range(range, with);
        self.document = parsed(&text)?;
        self.text = text;

        Ok(())
    }

    pub fn remove_line(&mut self, id: &EntryId) -> Result<(), EditError> {
        let line = nodes::node(&self.document, id)?;

        self.replace(self.range_of(line, CommentsAbove::Stay), "")
    }

    pub fn put_line(
        &mut self,
        place: &InsertionPoint,
        written: &str,
    ) -> Result<EntryId, EditError> {
        if let InsertionPoint::Into(id) = place {
            self.open_block(id)?;
        }
        let (offset, indent) = self.place_of(place)?;
        self.insert(
            offset,
            &reindented(written, "", &indent, newline_of(&self.text)),
        )?;

        self.entry_after(offset)
    }

    pub fn move_line(
        &mut self,
        id: &EntryId,
        place: &InsertionPoint,
    ) -> Result<EntryId, EditError> {
        if let InsertionPoint::Into(target) = place {
            self.open_block(target)?;
        }
        let line = nodes::node(&self.document, id)?;
        let cut = self.range_of(line, CommentsAbove::Move);
        let (offset, indent) = self.place_of(place)?;
        if cut.start < offset && offset < cut.end {
            return Err(EditError::IntoItself);
        }
        let written = reindented(
            &self.text[cut.clone()],
            self.indent_of(line),
            &indent,
            newline_of(&self.text),
        );

        let offset = if offset < cut.end {
            offset
        } else {
            offset - cut.len()
        };
        self.replace(cut, "")?;
        self.insert(offset, &written)?;

        self.entry_after(offset)
    }

    fn place_of(&self, place: &InsertionPoint) -> Result<(usize, String), EditError> {
        Ok(match place {
            InsertionPoint::Before(id) => {
                let line = nodes::node(&self.document, id)?;
                let offset = self.range_of(line, CommentsAbove::Move).start;

                (offset, self.indent_of(line).to_owned())
            }
            InsertionPoint::After(id) => {
                let line = nodes::node(&self.document, id)?;
                let offset = row_end(&self.text, end_of(line.span()));

                (offset, self.indent_of(line).to_owned())
            }
            InsertionPoint::Into(id) => {
                let owner = nodes::node(&self.document, id)?;
                let close = self.closing_brace(owner)?;
                let indent = match nodes::children(owner).last() {
                    Some(last) => self.indent_of(last).to_owned(),
                    None => format!("{}{}", self.indent_of(owner), indent_unit(&self.text)),
                };
                let offset = self.text[..close].trim_end_matches([' ', '\t']).len();

                (offset, indent)
            }
            InsertionPoint::End => (self.text.len(), String::new()),
        })
    }

    fn range_of(&self, line: &KdlNode, comments: CommentsAbove) -> Range<usize> {
        let leading = line.format().map_or("", |format| format.leading.as_str());
        let above = nodes::start(line) - leading.len();
        let from = above + staying_length(leading, !self.starts_a_row(above), comments);
        let mut to = row_end(&self.text, end_of(line.span()));
        if !self.starts_a_row(from) {
            to = from + self.text[from..to].trim_end_matches(['\r', '\n']).len();
        }

        from..to
    }

    fn insert(&mut self, offset: usize, rows: &str) -> Result<(), EditError> {
        if self.starts_a_row(offset) {
            self.replace(offset..offset, rows)
        } else {
            let broken = format!("{}{rows}", newline_of(&self.text));

            self.replace(offset..offset, &broken)
        }
    }

    fn starts_a_row(&self, at: usize) -> bool {
        self.text[..at].ends_with('\n') || self.text[..at].trim_start_matches('\u{feff}').is_empty()
    }

    fn indent_of(&self, line: &KdlNode) -> &str {
        let before = &self.text[..nodes::start(line)];
        let row = &before[before.rfind('\n').map_or(0, |newline| newline + 1)..];

        &row[..row.len() - row.trim_start_matches([' ', '\t']).len()]
    }

    fn open_block(&mut self, id: &EntryId) -> Result<(), EditError> {
        let line = nodes::node(&self.document, id)?;
        if line.children().is_some() {
            return Ok(());
        }
        let start = nodes::start(line);
        let header_end = start + self.text[start..end_of(line.span())].trim_end().len();
        let block = format!(" {{{}{}}}", newline_of(&self.text), self.indent_of(line));

        self.replace(header_end..header_end, &block)
    }

    fn closing_brace(&self, owner: &KdlNode) -> Result<usize, EditError> {
        let name_start = owner.name().span().offset();
        let loose = LooseDocument::parse(&self.text);
        let found = loose
            .walk()
            .into_iter()
            .find(|(_, node)| node.name.range.start == name_start);

        found
            .and_then(|(_, node)| node.block.as_ref()?.close)
            .ok_or(EditError::NoSuchEntry)
    }

    fn entry_after(&self, offset: usize) -> Result<EntryId, EditError> {
        let mut ids = HashMap::new();
        map_starts(self.document.nodes(), &mut Vec::new(), &mut ids);

        ids.into_iter()
            .filter(|(start, _)| *start >= offset)
            .min_by_key(|(start, _)| *start)
            .map(|(_, id)| id)
            .ok_or(EditError::NoSuchEntry)
    }
}

pub fn end_of(span: SourceSpan) -> usize {
    span.offset() + span.len()
}

fn parsed(text: &str) -> Result<KdlDocument, EditError> {
    text.parse()
        .map_err(|error: KdlError| EditError::Invalid(error.to_string()))
}

fn row_end(text: &str, at: usize) -> usize {
    let mut own_end = at;

    for token in tokens(&text[at..]) {
        match token.kind {
            TokenKind::Newline => return at + token.range.end,
            TokenKind::Semicolon => own_end = at + token.range.end,
            TokenKind::Space | TokenKind::LineComment | TokenKind::BlockComment { .. } => {}
            _ => return own_end,
        }
    }

    text.len()
}

fn staying_length(leading: &str, starts_mid_row: bool, comments: CommentsAbove) -> usize {
    let (mut staying, mut depth, mut is_disabling) = (0, 0_usize, false);
    let (mut row_is_blank, mut mid_row) = (true, starts_mid_row);

    for token in tokens(leading) {
        match token.kind {
            TokenKind::Space => {}
            TokenKind::Newline => {
                let splits = mid_row || row_is_blank || matches!(comments, CommentsAbove::Stay);
                if splits && depth == 0 && !is_disabling {
                    staying = token.range.end;
                }
                (row_is_blank, mid_row) = (true, false);
            }
            TokenKind::LineComment | TokenKind::BlockComment { .. } => row_is_blank = false,
            kind => {
                row_is_blank = false;
                is_disabling = kind == TokenKind::Slashdash;
                depth += usize::from(kind == TokenKind::Open);
                depth = depth.saturating_sub(usize::from(kind == TokenKind::Close));
            }
        }
    }

    if mid_row {
        leading.len()
    } else {
        staying
    }
}

fn reindented(written: &str, old: &str, indent: &str, newline: &str) -> String {
    let keeps_its_rows = tokens(written).into_iter().any(|token| {
        matches!(token.kind, TokenKind::QuotedString { .. })
            && written[token.range]
                .rsplit_once('\n')
                .is_some_and(|(_, closing)| !closing.starts_with(old))
    });

    written
        .trim_end()
        .lines()
        .enumerate()
        .map(|(number, row)| {
            let rest = match number {
                0 => Some(row.trim_start_matches([' ', '\t'])),
                _ if keeps_its_rows => None,
                _ => row.strip_prefix(old),
            };
            match rest.filter(|rest| !rest.is_empty()) {
                Some(rest) => format!("{indent}{rest}{newline}"),
                None => format!("{row}{newline}"),
            }
        })
        .collect()
}
