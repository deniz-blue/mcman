use mcman_edit::{Entry, EntryField};
use mcman_editing::platform_versions::PlatformVersion;
use mcman_model::platform::PlatformKind;
use tui_input::Input;

use crate::{
    app::{App, Page, PickPage},
    icons::Icon,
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
        let wanted = VersionsWanted {
            platform,
            minecraft: self
                .pack
                .header_of(Some(entry))
                .minecraft()
                .map(str::to_owned),
        };
        let latest = (!field.required).then(|| PickOption::new("latest", "", None));
        self.jobs
            .ask(WorkerRequest::PlatformVersions(wanted.clone()));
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
                    let listed = versions.iter().map(|version| {
                        let value = Some(version.version.clone());

                        PickOption::new(&version.version, version.note, value)
                    });
                    pick.options.extend(listed);
                    pick.select_the_written();
                }
                Err(problem) => pick.problem = Some(problem.clone()),
            }
        }
    }
}
