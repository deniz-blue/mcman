use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::Instant,
};

use mcman_edit::{kdl::KdlPack, Entry, EntryId, InsertionPoint, Item, PackDocument, PackHeader};
use mcman_editing::{
    describe::{AddonInfo, DescriptionKey, Descriptions},
    lock::LockedVersions,
    lookup::{EntryKey, ProjectInfo, Projects},
    open::OpenPack,
    save::LockProblem,
};
use mcman_model::{
    addons::{modrinth::ModrinthAddon, AddonKind, AddonSource},
    manifest::Line,
    platform::{Platform, PlatformKind},
};
use mcman_ops::convert::pack_file::PackFile;
use ratatui::layout::{Position, Rect};
use tui_input::Input;

use crate::{
    art::IconArt,
    colors::Colors,
    hits::{ClickTarget, Hits},
    icons::{Icon, IconSet},
    pictures::{Painter, Pictures},
    rows::{below, folded_at_first, EntryRow},
    settings::{Setting, Settings, SortOrder},
    worker::WorkerRequest,
};

mod add;
mod beside;
mod browse;
mod changes;
pub(crate) mod commands;
mod confirm;
pub(crate) mod crumbs;
mod disk;
mod entry_page;
mod keys;
mod mouse;
mod movement;
mod naming;
mod new_node;
mod nudge;
mod pages;
mod panel;
mod pick;
mod play;
mod project;
pub(crate) mod replies;
mod save_as;
mod settings;
mod tree;
mod value_menu;

pub(crate) use beside::PagesBeside;
pub use browse::Browsing;
pub use commands::Palette;
pub(crate) use confirm::ConfirmRow;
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
pub(crate) use pages::SideOf;
pub use pages::{
    AddFocus, AddPage, ChoosePage, ConfirmPage, Details, Page, Preview, Results, SideSetting,
};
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
pub(crate) use settings::groups as settings_groups;
pub(crate) use value_menu::{yes_or_no, ValueMenu};

pub(crate) const SAVING: &str = "saving";

pub struct Notice {
    pub text: String,
    pub is_problem: bool,
}

#[derive(Default)]
pub(crate) struct ToOpen {
    pub(crate) in_editor: Option<PathBuf>,
    pub(crate) url: Option<String>,
}

pub(crate) struct QuickAdd {
    generation: u64,
    place: InsertionPoint,
    addon: AddonSource,
}

pub(crate) enum Lookup {
    WithTheRows,
    OfTheOpened,
}

pub struct App {
    pub(crate) file: PackFile,
    pub(crate) document: Box<dyn PackDocument>,
    pub(crate) locked: LockedVersions,
    pub(crate) history: Vec<(Box<dyn PackDocument>, usize)>,
    pub(crate) entries: Vec<Entry>,
    pub(crate) header: PackHeader,
    pub(crate) problems: Vec<String>,
    pub(crate) top: Entry,
    pub(crate) projects: Projects,
    pub(crate) identified: HashMap<String, ModrinthAddon>,
    pub(crate) asked_to_identify: HashSet<String>,
    pub(crate) descriptions: Descriptions,
    pub(crate) lookups: HashMap<DescriptionKey, Lookup>,
    may_look_up_unasked: Box<dyn Fn(AddonKind) -> bool>,
    pub(crate) folded: HashSet<EntryId>,
    pub(crate) disk: Disk,
    pub(crate) marks: HashSet<EntryId>,
    pub(crate) held: Option<EntryId>,
    pub(crate) cursor: usize,
    pub(crate) scroll: usize,
    pub(crate) follows_cursor: bool,
    pub(crate) page_rows: usize,
    pub(crate) page_can_scroll: bool,
    pub(crate) value_menu: Option<ValueMenu>,
    pub(crate) reached_by_targets: RefCell<HashMap<EntryId, Rc<[EntryId]>>>,
    pub(crate) filter: Input,
    pub(crate) typing_filter: bool,
    pub(crate) asking_to_quit: bool,
    pub(crate) asking_before_editing: Option<&'static str>,
    pub(crate) pages: Vec<Page>,
    pub(crate) notice: Option<Notice>,
    pub(crate) busy: Option<&'static str>,
    pub(crate) commands: Vec<WorkerRequest>,
    pub(crate) generations: u64,
    pub(crate) quick_add: Option<QuickAdd>,
    pub(crate) browsing: Option<Browsing>,
    pub(crate) added: Vec<AddonSource>,
    pub(crate) lock_problem: Option<LockProblem>,
    pub(crate) settings: Settings,
    settings_file: Option<PathBuf>,
    pub(crate) colors: Colors,
    pub(crate) hits: Hits,
    pub(crate) pointer: Option<Position>,
    pub(crate) last_click: Option<(Instant, ClickTarget)>,
    pub(crate) to_open: ToOpen,
    pub(crate) launcher_search: LauncherSearch,
    pub(crate) after_saving: Option<AfterSaving>,
    pub(crate) pictures: Pictures,
    pub(crate) art: IconArt,
    painter: Option<Painter>,
    pub(crate) frame_columns: u16,
    pub(crate) sides_of_the_search: Option<(Rect, Rect)>,
    pub(crate) panel_from: Option<u16>,
    cursor_rest: CursorRest,
    quit: bool,
}

impl App {
    pub fn new(pack: OpenPack) -> Self {
        let mut app = Self::unread(pack);
        let entries = app.read_entries();
        folded_at_first(&entries, &mut app.folded);
        app.regraft(entries);
        app.reread_problems();
        app.cursor = app.first_entry_row();
        app.identify_files();
        app.look_up();
        app.describe_new_rows();

        app
    }

    fn unread(pack: OpenPack) -> Self {
        Self {
            top: pack.document.pack_entry(),
            header: pack.document.header(),
            problems: Vec::new(),
            entries: Vec::new(),
            asking_before_editing: pack.document.warning_before_editing(),
            file: pack.file,
            document: pack.document,
            locked: pack.locked,
            history: Vec::new(),
            projects: Projects::new(),
            identified: HashMap::new(),
            asked_to_identify: HashSet::new(),
            descriptions: Descriptions::new(),
            lookups: HashMap::new(),
            may_look_up_unasked: Box::new(|_| true),
            folded: HashSet::new(),
            disk: Disk::default(),
            marks: HashSet::new(),
            held: None,
            value_menu: None,
            reached_by_targets: RefCell::default(),
            cursor: 0,
            scroll: 0,
            follows_cursor: true,
            page_rows: 10,
            page_can_scroll: false,
            filter: Input::default(),
            typing_filter: false,
            asking_to_quit: false,
            pages: Vec::new(),
            notice: None,
            busy: None,
            commands: Vec::new(),
            generations: 0,
            quick_add: None,
            browsing: None,
            added: Vec::new(),
            lock_problem: None,
            settings: Settings::default(),
            settings_file: None,
            colors: Colors::default(),
            hits: Hits::default(),
            pointer: None,
            last_click: None,
            to_open: ToOpen::default(),
            launcher_search: LauncherSearch::default(),
            after_saving: None,
            pictures: Pictures::default(),
            art: IconArt::default(),
            painter: None,
            frame_columns: 80,
            sides_of_the_search: None,
            panel_from: None,
            cursor_rest: CursorRest::default(),
            quit: false,
        }
    }

    pub(crate) fn read_header(&mut self) {
        self.header = self.document.header();
        if let Some(browsing) = &self.browsing {
            let minecraft = browsing.minecraft.clone().map(|version| Platform {
                version: Some(version),
                ..Platform::unpinned(PlatformKind::Minecraft)
            });
            self.header.platforms = minecraft.into_iter().collect();
            self.header.loaders = browsing.loader.iter().cloned().collect();
        }
    }

    pub fn with_settings(mut self, settings: Settings, file: Option<PathBuf>) -> Self {
        self.settings = settings;
        self.settings_file = file;
        self.reread();
        self.apply_picture_setting();

        self
    }

    pub fn with_unasked_lookups(mut self, may: impl Fn(AddonKind) -> bool + 'static) -> Self {
        self.may_look_up_unasked = Box::new(may);

        self
    }

    pub fn with_colors(mut self, colors: Colors) -> Self {
        self.colors = colors;

        self
    }

    pub fn with_painter(mut self, painter: Option<Painter>) -> Self {
        self.painter = painter;
        self.apply_picture_setting();

        self
    }

    pub(crate) fn row_icon_painter(&self) -> Option<Painter> {
        self.painter.clone().filter(Painter::draws_row_icons)
    }

    pub(crate) fn icon_painter(&self) -> Option<Painter> {
        self.row_icon_painter()
            .filter(|_| self.icons().is_drawn_as_images())
    }

    fn can_draw_image_icons(&self) -> bool {
        self.row_icon_painter().is_some()
    }

    pub(crate) fn offered_choices(&self, setting: Setting) -> Vec<&'static str> {
        let mut choices = setting.choices();

        if setting == Setting::Icons && !self.can_draw_image_icons() {
            choices.truncate(IconSet::Original as usize);
        }

        choices
    }

    pub(crate) fn apply_picture_setting(&mut self) {
        let painter = self.painter.clone().filter(|_| self.settings.images);
        if painter.is_some() != self.pictures.are_shown() {
            self.pictures.paint_with(painter);
        }
    }

    pub fn has_quit(&self) -> bool {
        self.quit
    }

    pub(crate) fn quit(&mut self) {
        self.quit = true;
    }

    pub fn is_asking_to_quit(&self) -> bool {
        self.asking_to_quit
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn document(&self) -> &(dyn PackDocument + 'static) {
        self.document.as_ref()
    }

    pub fn take_commands(&mut self, now: Instant) -> Vec<WorkerRequest> {
        self.watch_the_cursor(now);
        self.search_when_due(now);
        self.follow_the_selected_result(now);
        self.watch_the_game(now);
        self.show_body_when_ready(now);
        self.ask_for_pictures();
        std::mem::take(&mut self.commands)
    }

    pub(crate) fn fit_to(&mut self, columns: u16) {
        if self.frame_columns != columns {
            self.frame_columns = columns;
            self.pictures.forget_which_were_shown_empty();
        }
    }

    fn ask_for_pictures(&mut self) {
        let Some(painter) = self.pictures.painter().cloned() else {
            return;
        };
        let asked = self.pictures.take_asked();
        self.commands
            .extend(asked.into_iter().map(|key| WorkerRequest::Picture {
                key,
                painter: painter.clone(),
            }));
    }

    pub fn take_editor_request(&mut self) -> Option<PathBuf> {
        self.to_open.in_editor.take()
    }

    pub(crate) fn next_generation(&mut self) -> u64 {
        self.generations += 1;

        self.generations
    }

    pub(crate) fn icons(&self) -> IconSet {
        let images_by_default = self.settings.images && self.can_draw_image_icons();

        self.settings.icons.unwrap_or(if images_by_default {
            IconSet::Original
        } else {
            IconSet::Emoji
        })
    }

    pub(crate) fn glyphed(&self, glyph: &str, text: &str) -> String {
        if self.icons().has_pictures() {
            format!("{glyph} {text}")
        } else {
            text.to_owned()
        }
    }

    pub(crate) fn say(&mut self, icon: Icon, text: &str) {
        self.notice = Some(Notice {
            text: self.icons().before(icon, text),
            is_problem: false,
        });
    }

    pub(crate) fn complain(&mut self, text: impl std::fmt::Display) {
        self.notice = Some(Notice {
            text: self.icons().before(Icon::Error, &text.to_string()),
            is_problem: true,
        });
    }

    pub(crate) fn save_settings(&mut self) {
        let Some(file) = &self.settings_file else {
            return;
        };
        if let Err(error) = self.settings.save(file) {
            let problem = format!("settings not saved: {error}");
            self.complain(problem);
        }
    }

    pub(crate) fn is_unsaved(&self) -> bool {
        let document = self.document_as_kept();

        let resolves_again = |manifest: &KdlPack| !manifest.entries_to_resolve_again().is_empty();

        !document.changes().is_empty() || document.manifest().is_some_and(resolves_again)
    }

    pub(crate) fn file_path(&self) -> &Path {
        self.file.path()
    }

    pub(crate) fn root(&self) -> &Path {
        match self.file_path().parent() {
            Some(parent) if !parent.as_os_str().is_empty() => parent,
            _ => Path::new("."),
        }
    }

    pub(crate) fn info(&self, entry: &Entry) -> Option<&ProjectInfo> {
        self.projects.get(&EntryKey::of(entry)?)
    }

    pub(crate) fn problem_of(&self, entry: &Entry) -> Option<String> {
        let nothing_matches = || self.info(entry)?.why_no_version_matches.clone();

        entry.problem.clone().or_else(nothing_matches)
    }

    pub(crate) fn description(&self, entry: &Entry) -> Option<&AddonInfo> {
        let key = DescriptionKey::of(entry.addon()?);

        self.descriptions.get(&key)?.as_deref()
    }

    pub(crate) fn is_being_described(&self, entry: &Entry) -> bool {
        let Some(addon) = entry.addon() else {
            return false;
        };

        match self.lookups.get(&DescriptionKey::of(addon)) {
            Some(Lookup::OfTheOpened) => true,
            Some(Lookup::WithTheRows) => (self.may_look_up_unasked)(addon.kind()),
            None => false,
        }
    }

    pub(crate) fn title(&self, entry: &Entry) -> String {
        match self.description(entry) {
            Some(description) => description.title.clone(),
            None => entry.name.clone(),
        }
    }

    pub(crate) fn header_of(&self, entry: Option<&Entry>) -> Arc<PackHeader> {
        self.header_for(entry.map(|entry| &entry.id))
    }

    pub(crate) fn header_for(&self, id: Option<&EntryId>) -> Arc<PackHeader> {
        id.and_then(|id| Entry::find(&self.entries, id)?.group_header.clone())
            .unwrap_or_else(|| Arc::new(self.header.clone()))
    }

    pub(crate) fn header_here(&self) -> Arc<PackHeader> {
        self.header_for(self.place().as_ref())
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
                _ => {}
            }
        }

        self.anchor().map(|entry| entry.id.clone())
    }

    pub(crate) fn is_the_pack(&self, id: &EntryId) -> bool {
        self.top.id == *id
    }

    pub(crate) fn is_title_selected(&self) -> bool {
        self.shows_the_tree() && self.cursor == 0
    }

    pub(crate) fn can_fold(&self, entry: &Entry) -> bool {
        entry.holds_entries() && !self.is_the_pack(&entry.id)
    }

    pub(crate) fn rows(&self) -> Vec<EntryRow<'_>> {
        let wanted = self.filter.value().to_lowercase();
        let matches = |entry: &Entry| {
            self.title(entry).to_lowercase().contains(&wanted)
                || entry.name.to_lowercase().contains(&wanted)
        };

        below(
            &self.top,
            &self.entries,
            &self.folded,
            &matches,
            !wanted.is_empty(),
        )
    }

    pub(crate) fn first_entry_row(&self) -> usize {
        let rows = self.rows();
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
        self.rows().get(self.cursor).map(|row| row.entry)
    }

    pub(crate) fn sorted(&self, entries: &mut [Entry]) {
        if self.settings.sort == SortOrder::File {
            return;
        }
        sort_by_name(entries, &|entry| self.title(entry).to_lowercase());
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
