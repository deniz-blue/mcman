use miette::SourceSpan;

use crate::{
    kdl::{nodes, KdlPack},
    EntryId,
};

impl KdlPack {
    pub fn entries_in_target(&self, target: &EntryId) -> Vec<EntryId> {
        let id_at = |span: SourceSpan| {
            let document = &self.analysis.read.document;
            let id = nodes::id_of(&nodes::path_at(document, span.offset()));
            let found = nodes::node(document, &id).ok()?;

            (nodes::start(found) == span.offset()).then_some(id)
        };
        let targets = &self.analysis.flat.targets;
        let Some(reached) = targets
            .iter()
            .find(|reached| id_at(reached.target.span).as_ref() == Some(target))
        else {
            return Vec::new();
        };
        let scope = &reached.scope;
        let includes = scope.includes.iter().map(|include| include.span);
        let addons = scope.addons().map(|(addon, _)| addon.span);
        let packages = scope.packages().map(|(package, _)| package.span);

        includes
            .chain(addons)
            .chain(packages)
            .filter_map(id_at)
            .collect()
    }
}
