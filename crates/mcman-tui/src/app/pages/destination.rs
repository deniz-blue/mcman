use mcman_edit::{Entry, EntryId};
use ratatui::{
    crossterm::event::{KeyCode, KeyEvent},
    layout::Rect,
    text::Span,
    Frame,
};

use super::{
    behaviour::{AfterReload, DrawFromTheApp, HasKeyTable, PageBehaviour},
    keys::{KeyTable, PageKey, ENTER_OR_SPACE},
    requests::PageRequest,
    AddChoices,
};
use crate::{
    app::{
        crumbs::{crumb, Crumb, Go},
        movement::Movable,
        pack::KnownPack,
        ui::Ui,
        App,
    },
    icons::{Icon, IconSet},
    view::{
        after_icon,
        list::{label_row::LabelRow, ItemList, ListPosition},
    },
};

pub struct DestinationPage {
    pub selected: usize,
    pub(crate) picking: FolderFor,
}

pub(crate) enum FolderFor {
    Moved(EntryId),
    Addition(AddChoices),
}

impl HasKeyTable for DestinationPage {
    const KEYS: KeyTable<Self> = KeyTable(&[
        PageKey {
            shortcuts: ENTER_OR_SPACE,
            words: |_, _, _| Some("choose"),
            run: Some(|page, pack, _| page.pick(pack)),
        },
        PageKey::BACK,
    ]);
}

impl DestinationPage {
    pub(crate) fn offered<'a>(
        pack: &'a KnownPack,
        moving: Option<&EntryId>,
    ) -> Vec<Vec<&'a Entry>> {
        let moved_node = moving
            .and_then(|id| Entry::find(&pack.entries, id))
            .map(Entry::node_name);
        let is_offered = |holder: &Entry| match moved_node {
            Some(node) => pack.document.takes(holder).contains(&node),
            None => holder.is_a_directory(),
        };
        let is_offered_at_the_top =
            moved_node.is_none_or(|node| pack.document.takes(&pack.top).contains(&node));
        let mut found = if is_offered_at_the_top {
            vec![Vec::new()]
        } else {
            Vec::new()
        };
        folders_below(&pack.entries, &[], moving, &is_offered, &mut found);

        found
    }

    pub(crate) fn can_move(pack: &KnownPack, entry: &Entry) -> bool {
        let held_by = Entry::holder_of(&pack.entries, &entry.id);
        let is_elsewhere =
            |lineage: &Vec<&Entry>| lineage.last().map(|folder| &folder.id) != held_by.as_ref();

        pack.document.actions(entry).relocate
            && Self::offered(pack, Some(&entry.id))
                .iter()
                .any(is_elsewhere)
    }

    fn moving(&self) -> Option<&EntryId> {
        match &self.picking {
            FolderFor::Moved(id) => Some(id),
            FolderFor::Addition(_) => None,
        }
    }

    fn marked(&self, pack: &KnownPack) -> Option<EntryId> {
        match &self.picking {
            FolderFor::Moved(id) => Entry::holder_of(&pack.entries, id),
            FolderFor::Addition(add_choices) => add_choices.folder_shown(pack),
        }
    }

    fn pick(&self, pack: &KnownPack) -> PageRequest {
        match Self::offered(pack, self.moving()).get(self.selected) {
            None => PageRequest::Nothing,
            Some(lineage) => PageRequest::DestinationPicked {
                moving: self.moving().cloned(),
                folder: lineage.last().map(|entry| entry.id.clone()),
            },
        }
    }

    fn list(&self, pack: &KnownPack, ui: &Ui) -> ItemList {
        let icons = ui.icons();
        let marked = self.marked(pack);

        Self::offered(pack, self.moving())
            .into_iter()
            .enumerate()
            .map(|(index, lineage)| {
                let label = if lineage.is_empty() {
                    after_icon(ui, Icon::Pack, &format!("{}/", pack.header.name))
                } else {
                    path_text(ui, &lineage, "")
                };
                let row = LabelRow::new(index, label);

                if lineage.last().map(|entry| entry.id.clone()) == marked {
                    row.with_words(Span::styled(icons.icon(Icon::Chosen), ui.colors.accent))
                } else {
                    row
                }
            })
            .collect()
    }
}

impl PageBehaviour for DestinationPage {
    fn movable(&mut self, pack: &KnownPack, _ui: &Ui) -> Option<Movable<'_>> {
        let length = Self::offered(pack, self.moving()).len();

        Some(Movable::List {
            selected: &mut self.selected,
            length,
        })
    }

    fn draw(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        pack: &KnownPack,
        ui: &mut Ui,
    ) -> Option<DrawFromTheApp> {
        let list = self
            .list(pack, ui)
            .at(ListPosition::Selected(self.selected));
        frame.render_stateful_widget(list, area, ui);

        None
    }

    fn add_crumbs(&self, _app: &App, depth: usize, crumbs: &mut Vec<Crumb>) {
        crumbs.push(crumb(None, "into", Go::Depth(depth)));
    }

    fn choose_selected_row(&mut self, pack: &KnownPack, ui: &mut Ui) -> Option<PageRequest> {
        Self::KEYS.press(self, KeyEvent::from(KeyCode::Enter), pack, ui)
    }

    fn rows_per_notch(&self) -> isize {
        1
    }

    fn leaves_room_for_the_panel(&self, depth: usize) -> bool {
        depth > 0 && self.moving().is_some()
    }

    fn after_a_reload(&mut self) -> AfterReload<'_> {
        AfterReload::Closes
    }
}

fn folders_below<'a>(
    entries: &'a [Entry],
    above: &[&'a Entry],
    moving: Option<&EntryId>,
    is_offered: &dyn Fn(&Entry) -> bool,
    found: &mut Vec<Vec<&'a Entry>>,
) {
    for entry in entries {
        if !entry.is_a_directory_or_group() || moving == Some(&entry.id) {
            continue;
        }
        let mut here = above.to_vec();
        here.push(entry);
        if is_offered(entry) {
            found.push(here.clone());
        }
        folders_below(&entry.children, &here, moving, is_offered, found);
    }
}

fn folder_label(ui: &Ui, entry: &Entry) -> Vec<Span<'static>> {
    let icons = ui.icons();
    let name = match entry.name.as_str() {
        "." => "./".to_owned(),
        name => format!("{}/", name.trim_start_matches("./").trim_end_matches('/')),
    };
    let mut label = match icons {
        _ if entry.is_a_group() => after_icon(ui, Icon::Group, &entry.name),
        IconSet::Plain => vec![Span::raw(name)],
        IconSet::Emoji | IconSet::NerdFont | IconSet::Original | IconSet::Stroke => {
            after_icon(ui, Icon::FolderOpen, &name)
        }
    };
    label.extend(
        entry
            .meta
            .side
            .map(|side| Span::raw(format!(" ({})", side.name()))),
    );

    label
}

pub(crate) fn path_text(ui: &Ui, lineage: &[&Entry], folder: &str) -> Vec<Span<'static>> {
    let icons = ui.icons();
    let parts: Vec<Vec<Span>> = lineage
        .iter()
        .map(|entry| folder_label(ui, entry))
        .collect();

    match (parts.is_empty(), folder) {
        (false, _) => parts.join(&Span::raw(format!(" {} ", icons.icon(Icon::Next)))),
        (true, "") => after_icon(ui, Icon::FolderOpen, "./"),
        (true, folder) => after_icon(ui, Icon::FolderOpen, &format!("{folder}/")),
    }
}
