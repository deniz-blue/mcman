use std::ops::Range;

use mcman_kdl::NodeDescription;
use mcman_kdl_lsp::{
    serve_stdio, CompletionSite, Dialect, Document, DocumentFinding, InlineHint, QuickFix,
    ServeError, Suggestion, TextLink,
};
use mcman_model::manifest::Manifest;
use mcman_resolve::context::AppContext;
use tokio::{runtime::Handle, task::spawn_blocking};

mod actions;
mod entries;
mod findings;
mod hints;
mod hover;
mod links;
mod lookups;
mod pack;
mod suggestions;

pub struct McmanDialect {
    context: AppContext,
}

impl McmanDialect {
    pub fn new(context: AppContext) -> Self {
        Self { context }
    }

    pub async fn serve_stdio(self) -> Result<(), ServeError> {
        serve_stdio(self).await
    }
}

impl Dialect for McmanDialect {
    fn name(&self) -> &'static str {
        "mcman"
    }

    fn root(&self) -> NodeDescription {
        Manifest::describe()
    }

    fn diagnostics(&self, document: &Document) -> Vec<DocumentFinding> {
        findings::in_text(&document.text)
    }

    async fn slow_diagnostics(&self, document: &Document) -> Vec<DocumentFinding> {
        findings::from_services(&self.context, document).await
    }

    async fn saved_file_diagnostics(&self, document: &Document) -> Vec<DocumentFinding> {
        let (context, document) = (self.context.clone(), document.clone());
        let runtime = Handle::current();
        let checked =
            spawn_blocking(move || runtime.block_on(findings::from_lockfile(&context, &document)));

        checked.await.unwrap_or_default()
    }

    async fn suggestions(&self, document: &Document, place: &CompletionSite) -> Vec<Suggestion> {
        suggestions::for_place(&self.context, document, place).await
    }

    async fn hover(&self, document: &Document, place: &CompletionSite) -> Option<String> {
        hover::about(&self.context, document, place).await
    }

    async fn hints(&self, document: &Document) -> Vec<InlineHint> {
        hints::of_versions(&self.context, document).await
    }

    async fn actions(&self, document: &Document, selected: Range<usize>) -> Vec<QuickFix> {
        actions::for_selection(&self.context, document, selected).await
    }

    fn links(&self, document: &Document) -> Vec<TextLink> {
        links::to_pages(document)
    }
}
