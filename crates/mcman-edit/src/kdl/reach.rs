use miette::SourceSpan;

use crate::{kdl::KdlPack, EntryId};

impl KdlPack {
    pub fn entries_in_target(&self, target: &EntryId) -> Vec<EntryId> {
        let id_at = |span: SourceSpan| self.analysis.ids_by_start.get(&span.offset());
        let targets = &self.analysis.flat.targets;
        let Some(reached) = targets
            .iter()
            .find(|reached| id_at(reached.target.span) == Some(target))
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
            .cloned()
            .collect()
    }
}
