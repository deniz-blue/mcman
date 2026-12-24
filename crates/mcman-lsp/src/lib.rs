use std::ops::Range;

use kdl_language_server::{
    serve_stdio, Action, Dialect, Document, Finding, Hint, Link, Place, ServeError, Suggestion,
};
use mcman_kdl::NodeDescription;
use mcman_model::manifest::Manifest;
use mcman_ops::context::AppContext;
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

    fn diagnostics(&self, document: &Document) -> Vec<Finding> {
        findings::in_text(&document.text)
    }

    async fn slow_diagnostics(&self, document: &Document) -> Vec<Finding> {
        findings::from_services(&self.context, document).await
    }

    async fn saved_file_diagnostics(&self, document: &Document) -> Vec<Finding> {
        let (context, document) = (self.context.clone(), document.clone());
        let runtime = Handle::current();
        let checked =
            spawn_blocking(move || runtime.block_on(findings::from_lockfile(&context, &document)));

        checked.await.unwrap_or_default()
    }

    async fn suggestions(&self, document: &Document, place: &Place) -> Vec<Suggestion> {
        suggestions::for_place(&self.context, document, place).await
    }

    async fn hover(&self, document: &Document, place: &Place) -> Option<String> {
        hover::about(&self.context, document, place).await
    }

    async fn hints(&self, document: &Document) -> Vec<Hint> {
        hints::of_versions(&self.context, document).await
    }

    async fn actions(&self, document: &Document, selected: Range<usize>) -> Vec<Action> {
        actions::for_selection(&self.context, document, selected).await
    }

    fn links(&self, document: &Document) -> Vec<Link> {
        links::to_pages(document)
    }
}
