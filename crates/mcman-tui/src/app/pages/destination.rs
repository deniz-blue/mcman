use mcman_edit::{Entry, EntryId};
use ratatui::text::{Line, Span};

use super::{
    keys::{KeyTable, PageKey, ENTER_OR_SPACE},
    requests::PageRequest,
};
use crate::{
    app::{movement::Movable, pack::KnownPack, ui::Ui},
    icons::{Icon, IconSet},
    view::{after_icon, list::ListItem},
};

pub struct DestinationPage {
    pub selected: usize,
    pub moving: Option<EntryId>,
}

impl DestinationPage {
    pub(crate) const KEYS: KeyTable<Self> = KeyTable(&[
        PageKey {
            shortcuts: ENTER_OR_SPACE,
            words: |_, _, _| Some("choose"),
            run: Some(|page, pack, _| page.pick(pack)),
        },
        PageKey::BACK,
    ]);

    pub(crate) fn movable(&mut self, pack: &KnownPack) -> Movable<'_> {
        let length = pack.destinations(self.moving.as_ref()).len();

        Movable::List {
            selected: &mut self.selected,
            length,
        }
    }

    fn pick(&self, pack: &KnownPack) -> PageRequest {
        match pack.destinations(self.moving.as_ref()).get(self.selected) {
            None => PageRequest::Nothing,
            Some(lineage) => PageRequest::DestinationPicked {
                moving: self.moving.clone(),
                folder: lineage.last().map(|entry| entry.id.clone()),
            },
        }
    }

    pub(crate) fn items(
        &self,
        pack: &KnownPack,
        ui: &Ui,
        marked: Option<EntryId>,
    ) -> Vec<ListItem> {
        let icons = ui.icons();

        pack.destinations(self.moving.as_ref())
            .into_iter()
            .enumerate()
            .map(|(index, lineage)| {
                let label = if lineage.is_empty() {
                    after_icon(ui, Icon::Pack, &format!("{}/", pack.header.name))
                } else {
                    path_text(ui, &lineage, "")
                };
                let item = ListItem::choice(index, Line::from(label));

                if lineage.last().map(|entry| entry.id.clone()) == marked {
                    item.with_value(Span::styled(icons.icon(Icon::Chosen), ui.colors.accent))
                } else {
                    item
                }
            })
            .collect()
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
