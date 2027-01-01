use kdl::KdlValue;
use mcman_edit::{Entry, EntryField, EntryId};
use mcman_editing::platform_versions::PlatformVersion;
use mcman_model::platform::PlatformKind;
use ratatui::{
    crossterm::event::{KeyCode, KeyEvent},
    layout::Rect,
    Frame,
};
use tui_input::Input;

use crate::{
    app::{
        crumbs::{crumb, Crumb, Go},
        movement::Movable,
        pack::KnownPack,
        pages::{AfterReload, DrawFromTheApp, PageBehaviour, PageKeys, PageRequest},
        ui::Ui,
        App, Page,
    },
    icons::Icon,
    view::{footer::Hints, pick},
    worker::WorkerRequest,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PickOption {
    pub label: String,
    pub note: String,
    pub value: Option<String>,
    pub logos: Vec<Icon>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VersionsWanted {
    pub platform: PlatformKind,
    pub minecraft: Option<String>,
}

pub struct PickPage {
    pub id: EntryId,
    pub field: String,
    pub options: Vec<PickOption>,
    pub waiting_for: Option<VersionsWanted>,
    pub problem: Option<String>,
    pub typed: Option<Input>,
    pub selected: usize,
    pub written: Option<String>,
}

impl PickPage {
    fn select_the_written(&mut self) {
        let written = self
            .shown()
            .iter()
            .position(|option| option.value == self.written);
        self.selected = written.unwrap_or_default();
    }

    pub(crate) fn label(&self) -> &str {
        self.field.trim_start_matches("meta:")
    }

    pub(crate) fn shown(&self) -> Vec<PickOption> {
        let typed = self.typed.as_ref().map_or("", |input| input.value().trim());
        let mut shown: Vec<PickOption> = self
            .options
            .iter()
            .filter(|option| option.label.contains(typed))
            .cloned()
            .collect();

        if !typed.is_empty() && !shown.iter().any(|option| option.label == typed) {
            shown.push(PickOption {
                label: typed.to_owned(),
                note: "as typed".to_owned(),
                value: Some(typed.to_owned()),
                logos: Vec::new(),
            });
        }

        shown
    }
}

impl App {
    pub(crate) fn pick_version(
        &mut self,
        entry: &Entry,
        field: &EntryField,
        platform: PlatformKind,
    ) {
        let wanted = VersionsWanted {
            platform,
            minecraft: self
                .pack
                .header_of(Some(entry))
                .minecraft()
                .map(str::to_owned),
        };
        let latest = (!field.required).then(|| PickOption {
            label: "latest".to_owned(),
            note: String::new(),
            value: None,
            logos: Vec::new(),
        });
        self.ui
            .worker_requests
            .push(WorkerRequest::PlatformVersions(wanted.clone()));
        self.open_page(Page::Pick(Box::new(PickPage {
            id: entry.id.clone(),
            field: field.name.clone(),
            options: latest.into_iter().collect(),
            waiting_for: Some(wanted),
            problem: None,
            typed: Some(Input::default()),
            selected: 0,
            written: field.value.clone(),
        })));
    }

    pub(crate) fn versions_listed(
        &mut self,
        wanted: &VersionsWanted,
        found: &Result<Vec<PlatformVersion>, String>,
    ) {
        for page in &mut self.pages {
            let Page::Pick(pick) = page else {
                continue;
            };
            if pick.waiting_for.as_ref() != Some(wanted) {
                continue;
            }
            pick.waiting_for = None;
            match found {
                Ok(versions) => {
                    let listed = versions.iter().map(|version| PickOption {
                        label: version.version.clone(),
                        note: version.note.to_owned(),
                        value: Some(version.version.clone()),
                        logos: Vec::new(),
                    });
                    pick.options.extend(listed);
                    pick.select_the_written();
                }
                Err(problem) => pick.problem = Some(problem.clone()),
            }
        }
    }

    pub(crate) fn pick_page(&self) -> Option<&PickPage> {
        match self.page()? {
            Page::Pick(pick) => Some(pick),
            _ => None,
        }
    }

    pub(crate) fn pick_page_mut(&mut self) -> Option<&mut PickPage> {
        match self.page_mut()? {
            Page::Pick(pick) => Some(pick),
            _ => None,
        }
    }

    pub(crate) fn take_picked(&mut self) {
        let Some(pick) = self.pick_page() else {
            return;
        };
        let Some(chosen) = pick.shown().into_iter().nth(pick.selected) else {
            return;
        };
        let (id, field) = (pick.id.clone(), pick.field.clone());
        self.back();
        if let Some(entry) = self.pack.entry_by_id(&id) {
            self.set_field(&entry, field, chosen.value.map(KdlValue::from));
        }
    }

    pub(crate) fn on_pick_key(&mut self, key: KeyEvent) {
        let Some(pick) = self.pick_page_mut() else {
            return;
        };
        let is_typed_into = pick.typed.is_some();
        let is_empty = pick
            .typed
            .as_ref()
            .is_none_or(|input| input.value().is_empty());

        match key.code {
            KeyCode::Backspace if is_empty => self.back(),
            KeyCode::Char(_) | KeyCode::Backspace | KeyCode::Left | KeyCode::Right
                if is_typed_into =>
            {
                self.type_into_focused_input(key);
            }
            KeyCode::Esc | KeyCode::Left | KeyCode::Char('h') => self.back(),
            KeyCode::Enter | KeyCode::Char(' ') => self.take_picked(),
            code => self.move_by_key(code),
        }
    }
}

impl PageKeys for PickPage {
    fn press(&mut self, key: KeyEvent, _pack: &KnownPack, _ui: &mut Ui) -> Option<PageRequest> {
        Some(PageRequest::in_app(move |app| app.on_pick_key(key)))
    }

    fn footer_hints(&self, _app: &App, hints: &mut Hints) {
        hints.word("enter", "choose", KeyCode::Enter);
        hints.back();
    }
}

impl PageBehaviour for PickPage {
    fn movable(&mut self, _pack: &KnownPack, _ui: &Ui) -> Option<Movable<'_>> {
        let length = self.shown().len();

        Some(Movable::List {
            selected: &mut self.selected,
            length,
        })
    }

    fn draw(
        &mut self,
        _frame: &mut Frame,
        _area: Rect,
        _pack: &KnownPack,
        _ui: &mut Ui,
    ) -> Option<DrawFromTheApp> {
        Some(pick::draw)
    }

    fn add_crumbs(&self, _app: &App, depth: usize, crumbs: &mut Vec<Crumb>) {
        crumbs.push(crumb(None, self.label(), Go::Depth(depth)));
    }

    fn text_input(&mut self) -> Option<&mut Input> {
        self.typed.as_mut()
    }

    fn text_edited(&mut self) -> Option<PageRequest> {
        self.selected = 0;

        None
    }

    fn choose_selected_row(&mut self, _pack: &KnownPack, _ui: &mut Ui) -> Option<PageRequest> {
        Some(PageRequest::in_app(App::take_picked))
    }

    fn rows_per_notch(&self) -> isize {
        1
    }

    fn leaves_room_for_the_panel(&self, depth: usize) -> bool {
        depth > 0
    }

    fn after_a_reload(&mut self) -> AfterReload<'_> {
        AfterReload::Follows(&mut self.id)
    }
}
