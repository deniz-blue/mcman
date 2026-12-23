use std::{collections::HashMap, ops::Range, path::PathBuf, sync::Arc};

use line_index::{LineCol, LineIndex, TextSize, WideEncoding, WideLineCol};
use lsp_types::{Position, Uri};
use url::Url;

use crate::Document;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    Utf8,
    Utf16,
}

#[derive(Clone)]
pub struct OpenDocument {
    pub document: Document,
    pub version: i32,
    lines: Arc<LineIndex>,
    encoding: Encoding,
}

impl OpenDocument {
    pub fn position(&self, offset: usize) -> Position {
        let offset = offset.min(self.document.text.len());
        let offset = (0..=offset)
            .rev()
            .find(|at| self.document.text.is_char_boundary(*at))
            .unwrap_or_default();
        let found = self.lines.line_col(TextSize::new(offset as u32));

        match self.encoding {
            Encoding::Utf8 => Position::new(found.line, found.col),
            Encoding::Utf16 => {
                let wide = self.lines.to_wide(WideEncoding::Utf16, found);
                let column = wide.map_or(found.col, |wide| wide.col);

                Position::new(found.line, column)
            }
        }
    }

    pub fn range(&self, range: &Range<usize>) -> lsp_types::Range {
        lsp_types::Range::new(self.position(range.start), self.position(range.end))
    }

    pub fn offset(&self, position: Position) -> usize {
        let end = self.document.text.len();
        let Some(line) = self.lines.line(position.line) else {
            return end;
        };
        let narrow = match self.encoding {
            Encoding::Utf8 => Some(LineCol {
                line: position.line,
                col: position.character,
            }),
            Encoding::Utf16 => self.lines.to_utf8(
                WideEncoding::Utf16,
                WideLineCol {
                    line: position.line,
                    col: position.character,
                },
            ),
        };
        let offset = narrow
            .and_then(|narrow| self.lines.offset(narrow))
            .map_or(end, usize::from);
        let line_end = usize::from(line.end());
        let before_break = self.document.text[..line_end]
            .trim_end_matches(['\n', '\r'])
            .len();

        offset.min(before_break.max(usize::from(line.start())))
    }
}

pub struct Documents {
    open: HashMap<Uri, OpenDocument>,
    encoding: Encoding,
}

impl Documents {
    pub fn new(encoding: Encoding) -> Self {
        Self {
            open: HashMap::new(),
            encoding,
        }
    }

    pub fn set(&mut self, uri: Uri, text: String, version: i32) -> OpenDocument {
        let open = OpenDocument {
            lines: Arc::new(LineIndex::new(&text)),
            document: Document {
                text: text.into(),
                path: file_path(&uri),
            },
            version,
            encoding: self.encoding,
        };
        self.open.insert(uri, open.clone());

        open
    }

    pub fn get(&self, uri: &Uri) -> Option<&OpenDocument> {
        self.open.get(uri)
    }

    pub fn close(&mut self, uri: &Uri) {
        self.open.remove(uri);
    }
}

fn file_path(uri: &Uri) -> Option<PathBuf> {
    Url::parse(uri.as_str()).ok()?.to_file_path().ok()
}
