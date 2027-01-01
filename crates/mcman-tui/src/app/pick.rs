use mcman_edit::{Entry, EntryField};
use mcman_editing::platform_versions;
use mcman_model::platform::PlatformKind;
use tui_input::Input;

use crate::{
    app::{App, Page, PickPage},
    icons::Icon,
    worker::message,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PickOption {
    pub label: String,
    pub note: String,
    pub value: Option<String>,
    pub logos: Vec<Icon>,
}

impl PickOption {
    pub(crate) fn new(label: &str, note: &str, value: Option<String>) -> Self {
        Self {
            label: label.to_owned(),
            note: note.to_owned(),
            value,
            logos: Vec::new(),
        }
    }
}

impl App {
    pub(crate) fn pick_version(
        &mut self,
        entry: &Entry,
        field: &EntryField,
        platform: PlatformKind,
    ) {
        let minecraft = self
            .pack
            .header_of(Some(entry))
            .minecraft()
            .map(str::to_owned);
        let latest = (!field.required).then(|| PickOption::new("latest", "", None));
        let awaited = self.jobs.ask_while_awaited(move |ctx| async move {
            let listed = platform_versions::list(&ctx, platform, minecraft.as_deref()).await;
            listed.map_err(message)
        });
        self.open_page(Page::Pick(Box::new(PickPage {
            id: entry.id.clone(),
            field: field.name.clone(),
            options: latest.into_iter().collect(),
            awaited,
            problem: None,
            typed: Some(Input::default()),
            selected: 0,
            written: field.value.clone(),
        })));
    }
}
