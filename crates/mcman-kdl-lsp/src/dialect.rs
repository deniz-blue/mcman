use std::{future::Future, ops::Range, path::PathBuf, sync::Arc};

use mcman_kdl::{EntryDescription, NodeDescription};
use url::Url;

#[derive(Clone, Debug)]
pub struct Document {
    pub text: Arc<str>,
    pub path: Option<PathBuf>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DocumentSeverity {
    Error,
    Warning,
    Information,
}

#[derive(Clone, Debug)]
pub struct DocumentFinding {
    pub range: Range<usize>,
    pub severity: DocumentSeverity,
    pub message: String,
}

#[derive(Clone, Debug)]
pub struct Written {
    pub entry: &'static EntryDescription,
    pub text: String,
    pub range: Range<usize>,
}

#[derive(Clone, Debug)]
pub struct NodeAt {
    pub name: String,
    pub variant: Option<String>,
    pub range: Range<usize>,
    pub written: Vec<Written>,
}

impl NodeAt {
    pub fn find_written(&self, matches: impl Fn(&EntryDescription) -> bool) -> Option<&Written> {
        self.written.iter().find(|written| matches(written.entry))
    }
}

#[derive(Clone, Debug)]
pub struct CompletionSite {
    pub node: NodeAt,
    pub entry: &'static EntryDescription,
    pub typed: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SuggestionKind {
    Node,
    Property,
    #[default]
    Value,
    Project,
    Version,
    File,
    Folder,
}

#[derive(Clone, Debug, Default)]
pub struct Suggestion {
    pub label: String,
    pub value: String,
    pub kind: SuggestionKind,
    pub detail: Option<String>,
    pub description: Option<String>,
    pub documentation: Option<String>,
    pub matches: Option<String>,
    pub snippet: Option<String>,
}

#[derive(Clone, Debug)]
pub struct InlineHint {
    pub offset: usize,
    pub label: String,
    pub tooltip: Option<String>,
}

#[derive(Clone, Debug)]
pub struct QuickFix {
    pub title: String,
    pub new_text: String,
}

#[derive(Clone, Debug)]
pub struct TextLink {
    pub range: Range<usize>,
    pub target: Url,
}

pub trait Dialect: Send + Sync + 'static {
    fn name(&self) -> &'static str;

    fn root(&self) -> NodeDescription;

    fn diagnostics(&self, document: &Document) -> Vec<DocumentFinding>;

    fn slow_diagnostics(
        &self,
        _document: &Document,
    ) -> impl Future<Output = Vec<DocumentFinding>> + Send {
        async { Vec::new() }
    }

    fn saved_file_diagnostics(
        &self,
        _document: &Document,
    ) -> impl Future<Output = Vec<DocumentFinding>> + Send {
        async { Vec::new() }
    }

    fn suggestions(
        &self,
        _document: &Document,
        _place: &CompletionSite,
    ) -> impl Future<Output = Vec<Suggestion>> + Send {
        async { Vec::new() }
    }

    fn hover(
        &self,
        _document: &Document,
        _place: &CompletionSite,
    ) -> impl Future<Output = Option<String>> + Send {
        async { None }
    }

    fn hints(&self, _document: &Document) -> impl Future<Output = Vec<InlineHint>> + Send {
        async { Vec::new() }
    }

    fn actions(
        &self,
        _document: &Document,
        _selected: Range<usize>,
    ) -> impl Future<Output = Vec<QuickFix>> + Send {
        async { Vec::new() }
    }

    fn links(&self, _document: &Document) -> Vec<TextLink> {
        Vec::new()
    }
}
