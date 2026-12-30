use std::collections::BTreeMap;

use mcman_io::relative_path::RelativePath;
use mcman_kdl::Spanned;
use mcman_model::{
    addons::{Addon, AddonMeta, AddonSource},
    manifest::Directory,
};
use mcman_types::Side;

pub(crate) struct PlacedAddon {
    pub directory: RelativePath,
    pub addon: Addon,
}

impl PlacedAddon {
    pub fn new(directory: RelativePath, side: Side, source: AddonSource) -> Self {
        let meta = AddonMeta {
            side: side.narrowed(),
            ..AddonMeta::default()
        };

        Self {
            directory,
            addon: Addon { source, meta },
        }
    }
}

pub(crate) fn directories_of(placed: Vec<PlacedAddon>) -> Vec<Spanned<Directory>> {
    let mut directories: BTreeMap<(RelativePath, Option<Side>), Directory> = BTreeMap::new();

    for PlacedAddon { directory, addon } in placed {
        directories
            .entry((directory, addon.meta.side))
            .or_insert_with_key(|(path, _)| Directory {
                path: path.clone(),
                ..Directory::default()
            })
            .addons
            .push(addon.into());
    }

    directories.into_values().map(Spanned::from).collect()
}
