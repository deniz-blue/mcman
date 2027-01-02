use std::ops::Range;

use kdl::{KdlDocument, KdlError, KdlNode};
use mcman_kdl::{
    indent_unit,
    loose::{tokens, TokenKind},
    newline_of,
};
use miette::SourceSpan;

use crate::{
    kdl::{nodes, KdlPack},
    EditError, EntryId, InsertionPoint,
};

pub struct ManifestDraft {
    pub text: String,
    pub document: KdlDocument,
}

impl ManifestDraft {
    pub fn of(pack: &KdlPack) -> Result<Self, EditError> {
        let read = &pack.analysis.read;
        if let Some(error) = &read.syntax_error {
            return Err(EditError::Invalid(error.message.clone()));
        }

        Ok(Self {
            document: read.document.clone(),
            text: pack.text.clone(),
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

        self.replace(self.row_of(line), "")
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
        )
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
        let cut = self.row_with_comments(line);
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

        self.insert(offset, &written)
    }

    fn place_of(&self, place: &InsertionPoint) -> Result<(usize, String), EditError> {
        Ok(match place {
            InsertionPoint::Before(id) | InsertionPoint::After(id) => {
                let line = nodes::node(&self.document, id)?;
                let offset = if matches!(place, InsertionPoint::Before(_)) {
                    self.row_with_comments(line).start
                } else {
                    row_end(&self.text, end_of(line.span()))
                };

                (offset, self.indent_of(line).to_owned())
            }
            InsertionPoint::Into(id) => {
                let owner = nodes::node(&self.document, id)?;
                let close = self.closing_brace(owner)?;
                let indent = match nodes::children(owner)
                    .last()
                    .filter(|last| self.starts_a_row(self.row_of(last).start))
                {
                    Some(last) => self.indent_of(last).to_owned(),
                    None => format!("{}{}", self.indent_of(owner), indent_unit(&self.text)),
                };
                let offset = self.text[..close].trim_end_matches([' ', '\t']).len();

                (offset, indent)
            }
            InsertionPoint::InFolder(_) => (self.text.len(), String::new()),
        })
    }

    fn row_of(&self, line: &KdlNode) -> Range<usize> {
        let start = nodes::start(line);
        let indented = self.text[..start].trim_end_matches([' ', '\t']).len();
        let end = row_end(&self.text, end_of(line.span()));
        if self.starts_a_row(indented) {
            indented..end
        } else {
            start..start + self.text[start..end].trim_end_matches(['\r', '\n']).len()
        }
    }

    fn row_with_comments(&self, line: &KdlNode) -> Range<usize> {
        let own = self.row_of(line);
        let leading = line.format().map_or("", |format| format.leading.as_str());
        let above = nodes::start(line) - leading.len();
        let mut mid_row = !self.starts_a_row(above);
        let (mut from, mut row_is_blank) = (above, true);
        for token in tokens(leading) {
            match token.kind {
                TokenKind::Space => {}
                TokenKind::Slashdash => return own,
                TokenKind::Newline => {
                    if row_is_blank {
                        from = above + token.range.end;
                    }
                    (row_is_blank, mid_row) = (true, false);
                }
                _ => row_is_blank = mid_row,
            }
        }
        if mid_row {
            own
        } else {
            from..row_end(&self.text, end_of(line.span()))
        }
    }

    fn insert(&mut self, offset: usize, rows: &str) -> Result<EntryId, EditError> {
        let broken = if self.starts_a_row(offset) {
            ""
        } else {
            newline_of(&self.text)
        };
        self.replace(offset..offset, &format!("{broken}{rows}"))?;
        let within = parsed(rows)?.nodes().first().map_or(0, nodes::start);
        let path = nodes::path_at(&self.document, offset + broken.len() + within);

        Ok(nodes::id_of(&path))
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
        let row = format!("{}{}", newline_of(&self.text), self.indent_of(line));
        if line.children().is_some() {
            let close = self.closing_brace(line)?;
            let last = self.text[..close].trim_end_matches([' ', '\t']).len();
            if !self.starts_a_row(last) {
                self.replace(last..close, &row)?;
            }

            return Ok(());
        }
        let start = nodes::start(line);
        let header_end = start + self.text[start..end_of(line.span())].trim_end().len();

        self.replace(header_end..header_end, &format!(" {{{row}}}"))
    }

    fn closing_brace(&self, owner: &KdlNode) -> Result<usize, EditError> {
        let start = nodes::start(owner);
        let written = &self.text[start..end_of(owner.span())];
        let disabled_after = owner
            .format()
            .map_or("", |format| &format.before_terminator);
        let block_end = written.rfind(disabled_after).unwrap_or(written.len());

        tokens(&written[..block_end])
            .into_iter()
            .rfind(|token| token.kind == TokenKind::Close)
            .map(|token| start + token.range.start)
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
