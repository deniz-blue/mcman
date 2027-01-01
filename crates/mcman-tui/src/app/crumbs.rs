use mcman_edit::{Entry, EntryId, Item};
use mcman_kdl::KdlNamedNode;
use mcman_model::{manifest::Line, package::build::PackageBuild};

use crate::{
    app::{pack::KnownPack, App, EntryPage, Page},
    icons::Icon,
    view::{addon_icon, contents_of, icons_of},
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

fn crumb(icon: impl Into<Option<Icon>>, label: impl Into<String>, go: Go) -> Crumb {
    Crumb {
        icons: icon.into().into_iter().collect(),
        label: label.into(),
        go,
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
            self.add_crumbs_of(page, index + 1, &mut crumbs);
        }

        crumbs
    }

    fn add_crumbs_of(&self, page: &Page, depth: usize, crumbs: &mut Vec<Crumb>) {
        let here = Go::Depth(depth);

        match page {
            Page::Tree | Page::AddMenu(_) | Page::Naming(_) | Page::Commands(_) => {}
            Page::SaveAs(_) => crumbs.push(crumb(Icon::Save, "save as", here)),
            Page::Details(details) => self.add_crumbs_down_to(&details.id, here, crumbs),
            Page::Preview(preview) => match self.entry_page_under(depth) {
                Some(_) => crumbs.push(crumb(None, "file", here)),
                None => self.add_crumbs_down_to(&preview.id, here, crumbs),
            },
            Page::Entry(page) if self.pack.is_the_pack(&page.id) => {
                crumbs.push(crumb(None, "info", here));
            }
            Page::Entry(page) => {
                self.add_crumbs_down_to(&page.id, here, crumbs);
            }
            Page::Play(page) => {
                if self.entry_page_under(depth).is_none() {
                    self.add_crumbs_down_to(&page.entry, Go::Entry(page.entry.clone()), crumbs);
                }
                crumbs.push(crumb(None, "play", here));
            }
            Page::Pick(pick) => crumbs.push(crumb(None, pick.label(), here)),
            Page::Project(view) => {
                let name = match view.opened_from {
                    Some(_) => view.request.source.name().to_owned(),
                    None => view
                        .loaded()
                        .map_or(&view.title, |page| &page.title)
                        .clone(),
                };
                crumbs.push(crumb(None, name, here));
            }
            Page::Add(_) if self.pack.is_browsing() => {}
            Page::Add(add) => {
                let source = add.source();
                let icon = addon_icon(source.addon_kind(), "", false);
                self.add_destination_crumbs(crumbs);
                crumbs.push(crumb(icon, source.name(), here));
            }
            Page::Choose(choose) => crumbs.push(crumb(None, choose.title.clone(), here)),
            Page::Confirm(confirm) => {
                let title = &confirm.found.title;
                let label = if crumbs.last().is_some_and(|last| &last.label == title) {
                    "add".to_owned()
                } else {
                    title.clone()
                };
                crumbs.push(crumb(None, label, here));
            }
            Page::Destination(_) => crumbs.push(crumb(None, "into", here)),
            Page::Diff { .. } => crumbs.push(crumb(Icon::Save, "changes", here)),
            Page::Help(_) => crumbs.push(crumb(None, "keys", here)),
            Page::Findings(_) => crumbs.push(crumb(Icon::Run, "check", here)),
            Page::Settings(_) => crumbs.push(crumb(Icon::Settings, "settings", here)),
            Page::SettingChoice(page) => crumbs.push(crumb(None, page.setting.label(), here)),
        }
    }

    fn entry_page_under(&self, depth: usize) -> Option<&EntryPage> {
        match self.pages.get(depth.checked_sub(2)?)? {
            Page::Entry(page) => Some(page),
            _ => None,
        }
    }

    fn add_crumbs_down_to(&self, id: &EntryId, here: Go, crumbs: &mut Vec<Crumb>) {
        let mut above = Entry::lineage(&self.pack.entries, id).unwrap_or_default();
        let Some(entry) = above.pop() else {
            return;
        };
        for folder in above {
            crumbs.push(self.pack.folder_crumb(folder, Go::Entry(folder.id.clone())));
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
            label: self.pack.title(entry),
            go: here,
        });
    }

    fn add_destination_crumbs(&self, crumbs: &mut Vec<Crumb>) {
        let folders = self
            .destination_shown()
            .and_then(|id| Entry::lineage(&self.pack.entries, &id))
            .unwrap_or_default();

        if folders.is_empty() {
            let folder = self
                .add_page()
                .map(|add| add.kind.install_folder(add.source().addon_kind()));
            let crumb = match folder {
                Some(folder) if !folder.is_empty() => {
                    crumb(Icon::FolderOpen, folder, Go::Destination)
                }
                _ => crumb(Icon::FolderOpen, "./", Go::Destination),
            };
            crumbs.push(crumb);
        }
        for folder in folders {
            crumbs.push(self.pack.folder_crumb(folder, Go::Destination));
        }
    }

    pub(crate) fn go(&mut self, go: Go) {
        self.ui.asking_to_quit = false;

        match go {
            Go::Depth(depth) => self.back_to(depth),
            Go::Entry(id) => {
                self.back_to(0);
                self.reveal(&id);
            }
            Go::Destination => self.choose_destination(),
        }
    }
}

impl KnownPack {
    fn folder_crumb(&self, entry: &Entry, go: Go) -> Crumb {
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
            _ => self.title(entry).trim_start_matches("./").to_owned(),
        };

        crumb(icon, name, go)
    }
}
