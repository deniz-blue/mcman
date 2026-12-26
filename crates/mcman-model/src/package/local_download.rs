use mcman_io::relative_path::RelativePath;

use crate::package::{
    source::{download::Download, PinnedInput},
    ResolvedPackage,
};

impl ResolvedPackage {
    pub fn download_of_local_file(&self, output: &RelativePath) -> Option<Download> {
        if self.recipe.build.is_some() {
            return None;
        }

        let source = self
            .recipe
            .artifacts
            .iter()
            .find(|artifact| artifact.destination() == *output)
            .map_or(output, |artifact| &artifact.from);
        let file = self
            .inputs
            .iter()
            .filter_map(|input| match input {
                PinnedInput::Folder(folder) => Some(&folder.files),
                PinnedInput::Download(_)
                | PinnedInput::Git(_)
                | PinnedInput::Archive(_)
                | PinnedInput::Text(_) => None,
            })
            .flatten()
            .find(|file| file.destination == *source)?;

        Some(Download {
            url: file.url.as_ref()?.to_string(),
            path: output.clone(),
            checksums: file.checksums.clone(),
            size: None,
            modrinth: None,
            curseforge: None,
        })
    }
}
