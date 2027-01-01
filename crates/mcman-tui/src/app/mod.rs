use std::{path::PathBuf, sync::Arc, time::Instant};

use mcman_edit::{kdl::KdlPack, Entry, EntryId, Item, PackDocument, PackHeader};
use mcman_editing::open::OpenPack;
use mcman_model::{addons::AddonKind, manifest::Line};

use crate::{
    app::{pack::KnownPack, tree::TreePage, ui::Ui},
    colors::Colors,
    pictures::Painter,
    rows::folded_at_first,
    settings::{Settings, SortOrder},
    worker::WorkerRequest,
};

mod add;
mod adding;
mod beside;
mod browse;
mod changes;
pub(crate) mod commands;
pub(crate) mod crumbs;
mod disk;
mod entry_page;
mod keys;
mod mouse;
mod movement;
mod naming;
mod new_node;
mod nudge;
pub(crate) mod pack;
mod pages;
mod panel;
mod pick;
mod play;
mod project;
pub(crate) mod replies;
mod save_as;
pub(crate) mod tree;
pub(crate) mod ui;
mod value_menu;

pub(crate) use beside::PagesBeside;
pub use browse::Browsing;
pub use commands::Palette;
pub use disk::Disk;
pub(crate) use disk::{path_of as disk_path, readable_size};
pub use entry_page::EntryPage;
pub(crate) use entry_page::{
    contents_summary, entries_by_id, version_is_picked_from_a_list, PageRow, OVERWRITE_PROPERTY,
};
pub(crate) use movement::Movement;
pub(crate) use naming::NameToType;
pub use naming::{Folder, Naming};
pub(crate) use new_node::{AddMenu, MenuChoice};
pub use pages::{
    AddFocus, AddPage, ChoosePage, ConfirmPage, DestinationPage, DetailsPage, FindingsPage,
    HelpPage, Page, PreviewPage, Results, SettingChoicePage, SettingsPage, SideSetting,
};
pub(crate) use pages::{Placement, SideOf};
pub(crate) use panel::CursorRest;
pub use pick::{PickOption, PickPage, VersionsWanted};
pub(crate) use play::LauncherSearch;
pub(crate) use play::{
    holds_separate_files, is_a_client_target, AfterSaving, ChoiceRow, Chooser, Game, PlayFocus,
    PlaySession, PlayView, Question,
};
pub use play::{PlayOptions, PlayPage};
pub(crate) use project::{bases_of, project_of, PageAction, ROWS_KEPT_FOR_A_LATE_PICTURE};
pub use project::{ProjectFocus, ProjectView, Tab};
pub use save_as::SaveAsPage;
pub(crate) use value_menu::{yes_or_no, ValueMenu};

pub(crate) const SAVING: &str = "saving";

pub struct App {
    pub(crate) pack: KnownPack,
    pub(crate) ui: Ui,
    pub(crate) tree: TreePage,
    pub(crate) pages: Vec<Page>,
}

impl App {
    pub fn new(pack: OpenPack) -> Self {
        let mut app = Self::unread(pack);
        let entries = app.read_entries();
        folded_at_first(&entries, &mut app.tree.folded);
        app.regraft(entries);
        app.pack.reread_problems();
        app.tree.cursor = app.first_entry_row();
        app.identify_files();
        app.look_up();
        app.describe_new_rows();

        app
    }

    fn unread(pack: OpenPack) -> Self {
        Self {
            ui: Ui::new(pack.document.warning_before_editing()),
            pack: KnownPack::unread(pack),
            tree: TreePage::default(),
            pages: Vec::new(),
        }
    }

    pub fn with_settings(mut self, settings: Settings, file: Option<PathBuf>) -> Self {
        self.ui.settings = settings;
        self.ui.settings_file = file;
        self.reread();
        self.ui.apply_picture_setting();

        self
    }

    pub fn with_unasked_lookups(mut self, may: impl Fn(AddonKind) -> bool + 'static) -> Self {
        self.pack.may_look_up_unasked = Box::new(may);

        self
    }

    pub fn with_colors(mut self, colors: Colors) -> Self {
        self.ui.colors = colors;

        self
    }

    pub fn with_painter(mut self, painter: Option<Painter>) -> Self {
        self.ui.painter = painter;
        self.ui.apply_picture_setting();

        self
    }

    pub fn has_quit(&self) -> bool {
        self.ui.quit
    }

    pub fn is_asking_to_quit(&self) -> bool {
        self.ui.asking_to_quit
    }

    pub fn settings(&self) -> &Settings {
        &self.ui.settings
    }

    pub fn document(&self) -> &(dyn PackDocument + 'static) {
        self.pack.document.as_ref()
    }

    pub fn take_commands(&mut self, now: Instant) -> Vec<WorkerRequest> {
        self.watch_the_cursor(now);
        self.search_when_due(now);
        self.follow_the_selected_result(now);
        self.watch_the_game(now);
        self.show_body_when_ready(now);
        self.ui.ask_for_pictures();
        std::mem::take(&mut self.ui.worker_requests)
    }

    pub fn take_editor_request(&mut self) -> Option<PathBuf> {
        self.ui.to_open.in_editor.take()
    }

    pub(crate) fn is_unsaved(&self) -> bool {
        let document = self.document_as_kept();

        let resolves_again = |manifest: &KdlPack| !manifest.entries_to_resolve_again().is_empty();

        !document.changes().is_empty() || document.manifest().is_some_and(resolves_again)
    }

    pub(crate) fn header_here(&self) -> Arc<PackHeader> {
        self.pack.header_for(self.place().as_ref())
    }

    fn place(&self) -> Option<EntryId> {
        for page in self.pages.iter().rev() {
            match page {
                Page::Add(_) => return self.destination_shown(),
                Page::Entry(page) => return Some(page.id.clone()),
                Page::Details(details) => return Some(details.id.clone()),
                Page::Preview(preview) => return Some(preview.id.clone()),
                Page::Project(view) if view.opened_from.is_some() => {
                    return view.opened_from.clone();
                }
                Page::Tree
                | Page::AddMenu(_)
                | Page::Naming(_)
                | Page::Play(_)
                | Page::Pick(_)
                | Page::Project(_)
                | Page::Choose(_)
                | Page::Confirm(_)
                | Page::Destination(_)
                | Page::Diff { .. }
                | Page::Help(_)
                | Page::Settings(_)
                | Page::SettingChoice(_)
                | Page::Commands(_)
                | Page::Findings(_)
                | Page::SaveAs(_) => {}
            }
        }

        self.tree.anchor(&self.pack).map(|entry| entry.id.clone())
    }

    pub(crate) fn is_title_selected(&self) -> bool {
        self.shows_the_tree() && self.tree.cursor == 0
    }

    pub(crate) fn first_entry_row(&self) -> usize {
        let rows = self.tree.rows(&self.pack);
        let is_setting = |entry: &Entry| {
            matches!(
                entry.item,
                Item::Pack | Item::Line(Line::Platform(_) | Line::Meta(_))
            )
        };

        rows.iter()
            .position(|row| !is_setting(row.entry))
            .unwrap_or(rows.len().saturating_sub(1).min(1))
    }

    pub(crate) fn current(&self) -> Option<&Entry> {
        self.tree
            .rows(&self.pack)
            .get(self.tree.cursor)
            .map(|row| row.entry)
    }

    pub(crate) fn sorted(&self, entries: &mut [Entry]) {
        if self.ui.settings.sort == SortOrder::File {
            return;
        }
        sort_by_name(entries, &|entry| self.pack.title(entry).to_lowercase());
    }
}

fn rank_by_name(entry: &Entry) -> u8 {
    match entry.item {
        Item::Line(Line::Platform(_) | Line::Meta(_)) => 0,
        Item::Line(Line::Target(_)) => 3,
        _ if entry.holds_entries() => 1,
        _ => 2,
    }
}

fn sort_by_name(entries: &mut [Entry], name: &dyn Fn(&Entry) -> String) {
    entries.sort_by_cached_key(|entry| {
        let rank = rank_by_name(entry);
        let is_in_file_order = matches!(rank, 0 | 3);
        let name = (!is_in_file_order).then(|| name(entry));

        (rank, name)
    });

    for entry in entries {
        if !entry.is_on_disk() {
            sort_by_name(&mut entry.children, name);
        }
    }
}
