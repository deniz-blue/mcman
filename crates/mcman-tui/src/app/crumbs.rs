use mcman_edit::{Entry, EntryId, Item};
use mcman_kdl::KdlNamedNode;
use mcman_model::{manifest::Line, package::build::PackageBuild};

use crate::{
    app::{pack::KnownPack, App, EntryPage, Page},
    icons::Icon,
    view::{contents_of, icons_of},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Go {
    Depth(usize),
    Entry(EntryId),
    Destination,
}

pub(crate) struct Crumb {
    pub icons: Vec<Icon>,
    pub label: String,
    pub go: Go,
}

pub(crate) fn crumb(icon: impl Into<Option<Icon>>, label: impl Into<String>, go: Go) -> Crumb {
    Crumb {
        icons: icon.into().into_iter().collect(),
        label: label.into(),
        go,
    }
}

impl Crumb {
    fn of_folder(pack: &KnownPack, entry: &Entry, go: Go) -> Self {
        let icon = match entry.item {
            Item::Line(Line::Group(_)) => Icon::Group,
            Item::Line(Line::Package(_)) => Icon::Box,
            _ if entry.is_copied_folder() => Icon::Box,
            Item::AsWritten(PackageBuild::NODE_NAME) => Icon::Build,
            _ => Icon::FolderOpen,
        };
        let name = match entry.name.as_str() {
            written if entry.is_copied_folder() => contents_of(written),
            "." => "./".to_owned(),
            _ => pack
                .looked_up
                .title(entry)
                .trim_start_matches("./")
                .to_owned(),
        };

        crumb(icon, name, go)
    }
}

impl App {
    pub(crate) fn crumbs(&self) -> Vec<Crumb> {
        let root = if self.pack.is_browsing() {
            crumb(Icon::Details, "browse", Go::Depth(1))
        } else {
            crumb(Icon::Pack, self.pack.header.name.clone(), Go::Depth(0))
        };
        let mut crumbs = vec![root];
        if self.has_panel() {
            return crumbs;
        }

        for (index, page) in self.pages.iter().enumerate() {
            page.behaviour().add_crumbs(self, index + 1, &mut crumbs);
        }

        crumbs
    }

    pub(crate) fn entry_page_under(&self, depth: usize) -> Option<&EntryPage> {
        match self.pages.get(depth.checked_sub(2)?)? {
            Page::Entry(page) => Some(page),
            _ => None,
        }
    }

    pub(crate) fn add_crumbs_down_to(&self, id: &EntryId, here: Go, crumbs: &mut Vec<Crumb>) {
        let mut above = Entry::lineage(&self.pack.entries, id).unwrap_or_default();
        let Some(entry) = above.pop() else {
            return;
        };
        for folder in above {
            crumbs.push(Crumb::of_folder(
                &self.pack,
                folder,
                Go::Entry(folder.id.clone()),
            ));
        }
        let is_a_node_with_its_own_icon = matches!(
            entry.item,
            Item::Line(Line::Target(_) | Line::Platform(_) | Line::Include(_) | Line::Group(_))
        );
        let icons = if is_a_node_with_its_own_icon {
            icons_of(self, entry).collect()
        } else {
            Vec::new()
        };
        crumbs.push(Crumb {
            icons,
            label: self.pack.looked_up.title(entry),
            go: here,
        });
    }

    pub(crate) fn add_destination_crumbs(&self, crumbs: &mut Vec<Crumb>) {
        let folders = self
            .destination_shown()
            .and_then(|id| Entry::lineage(&self.pack.entries, &id))
            .unwrap_or_default();

        if folders.is_empty() {
            let folder = self
                .add_page()
                .map(|add| add.kind.install_folder(add.source()));
            let crumb = match folder {
                Some(folder) if !folder.is_empty() => {
                    crumb(Icon::FolderOpen, folder, Go::Destination)
                }
                _ => crumb(Icon::FolderOpen, "./", Go::Destination),
            };
            crumbs.push(crumb);
        }
        for folder in folders {
            crumbs.push(Crumb::of_folder(&self.pack, folder, Go::Destination));
        }
    }

    pub(crate) fn go(&mut self, go: Go) {
        self.ui.asking_to_quit = false;

        match go {
            Go::Depth(depth) => self.back_to(depth),
            Go::Entry(id) => {
                self.back_to(0);
                self.tree.reveal(&self.pack, &id);
            }
            Go::Destination => self.choose_destination(),
        }
    }
}
