use mcman_edit::{Entry, EntryId, EntryKind};

use crate::{
    app::{confirm::lineage, App, EntryPage, Page},
    icons::Icon,
    view::{contents_of, icon_and_name},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Go {
    Depth(usize),
    Entry(EntryId),
    Destination,
}

pub(crate) struct Crumb {
    pub icon: Option<Icon>,
    pub label: String,
    pub go: Go,
}

fn crumb(icon: impl Into<Option<Icon>>, label: impl Into<String>, go: Go) -> Crumb {
    Crumb {
        icon: icon.into(),
        label: label.into(),
        go,
    }
}

impl App {
    pub(crate) fn crumbs(&self) -> Vec<Crumb> {
        let root = match self.is_browsing() {
            true => crumb(Icon::Details, "browse", Go::Depth(1)),
            false => crumb(Icon::Pack, self.header.name.clone(), Go::Depth(0)),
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
            Page::Tree => {}
            Page::Details(details) => self.add_crumbs_down_to(&details.id, here, crumbs),
            Page::Preview(preview) => match self.entry_page_under(depth) {
                Some(_) => crumbs.push(crumb(None, "file", here)),
                None => self.add_crumbs_down_to(&preview.id, here, crumbs),
            },
            Page::Entry(page) if self.is_the_pack(&page.id) => {
                crumbs.push(crumb(None, "info", here));
            }
            Page::Entry(page) => {
                self.add_crumbs_down_to(&page.id, here, crumbs);
                if let (Some(draft), Some(last)) = (&page.draft, crumbs.last_mut()) {
                    last.label = format!("new {}", draft.kind.label);
                }
            }
            Page::AddMenu(menu) => {
                if !self.is_the_pack(&menu.container) {
                    self.add_crumbs_down_to(
                        &menu.container,
                        Go::Entry(menu.container.clone()),
                        crumbs,
                    );
                }
                crumbs.push(crumb(Icon::Add, "add", here));
            }
            Page::Gets(_) => crumbs.push(crumb(None, "gets", here)),
            Page::Pick(pick) => {
                let is_minecraft = self
                    .minecraft_in_the_title()
                    .is_some_and(|entry| entry.id == pick.id);
                let label = match is_minecraft {
                    true => "minecraft",
                    false => pick.label(),
                };
                crumbs.push(crumb(None, label, here));
            }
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
            Page::Add(_) if self.is_browsing() => {}
            Page::Add(_) => {
                self.add_destination_crumbs(crumbs);
                crumbs.push(crumb(Icon::Add, "add", here));
            }
            Page::Choose(choose) => crumbs.push(crumb(None, choose.title.clone(), here)),
            Page::Confirm(confirm) => {
                crumbs.push(crumb(None, confirm.found.title.clone(), here));
            }
            Page::Destination { .. } => crumbs.push(crumb(None, "into", here)),
            Page::Side(_) => crumbs.push(crumb(None, "side", here)),
            Page::Diff { .. } => crumbs.push(crumb(Icon::Save, "changes", here)),
            Page::Help { .. } => crumbs.push(crumb(None, "keys", here)),
            Page::Settings { .. } => crumbs.push(crumb(Icon::Settings, "settings", here)),
            Page::Choice { setting, .. } => crumbs.push(crumb(None, setting.label(), here)),
        }
    }

    fn entry_page_under(&self, depth: usize) -> Option<&EntryPage> {
        match self.pages.get(depth.checked_sub(2)?)? {
            Page::Entry(page) => Some(page),
            _ => None,
        }
    }

    fn add_crumbs_down_to(&self, id: &EntryId, here: Go, crumbs: &mut Vec<Crumb>) {
        let mut above = lineage(&self.entries, id).unwrap_or_default();
        let Some(entry) = above.pop() else {
            return;
        };
        for folder in above {
            crumbs.push(self.folder_crumb(folder, Go::Entry(folder.id.clone())));
        }
        let is_a_node_with_its_own_icon = matches!(
            entry.kind,
            EntryKind::Target | EntryKind::Include | EntryKind::Platform | EntryKind::Group
        );
        let icon = is_a_node_with_its_own_icon.then(|| icon_and_name(self, entry).0);
        crumbs.push(crumb(icon, self.title(entry), here));
    }

    fn folder_crumb(&self, entry: &Entry, go: Go) -> Crumb {
        let icon = match entry.kind {
            EntryKind::Group => Icon::Group,
            EntryKind::Package => Icon::Box,
            EntryKind::CopiedFolder => Icon::Box,
            EntryKind::Build => Icon::Build,
            _ => Icon::FolderOpen,
        };
        let name = match entry.kind {
            EntryKind::CopiedFolder => contents_of(&entry.name),
            _ if entry.name == "." => "./".to_owned(),
            _ => self.title(entry).trim_start_matches("./").to_owned(),
        };

        crumb(icon, name, go)
    }

    fn add_destination_crumbs(&self, crumbs: &mut Vec<Crumb>) {
        let folders = self
            .destination_shown()
            .and_then(|id| lineage(&self.entries, &id))
            .unwrap_or_default();

        if folders.is_empty() {
            let folder = self
                .add_page()
                .map(|add| super::confirm::folder_for(add.source(), add.kind));
            let crumb = match folder {
                Some(folder) if !folder.is_empty() => {
                    crumb(Icon::FolderOpen, folder, Go::Destination)
                }
                _ => crumb(Icon::FolderOpen, "./", Go::Destination),
            };
            crumbs.push(crumb);
        }
        for folder in folders {
            crumbs.push(self.folder_crumb(folder, Go::Destination));
        }
    }

    pub(crate) fn go(&mut self, go: Go) {
        self.asking_to_quit = false;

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
