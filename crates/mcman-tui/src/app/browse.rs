use std::path::PathBuf;

use mcman_edit::{kdl::KdlPack, ReleaseFile};
use mcman_editing::{
    address::ProjectAddress,
    find::{NextStep, SearchResult},
    lock::LockedVersions,
    open::OpenPack,
    project_page::PageRelease,
};
use mcman_ops::convert::pack_file::PackFile;

use crate::{
    app::{pack::KnownPack, AddFocus, App, ChoosePage, Page, Results},
    icons::Icon,
    worker::WorkerRequest,
};

pub(crate) const DOWNLOADING: &str = "downloading";

#[derive(Clone, Debug, Default)]
pub struct Browsing {
    pub folder: PathBuf,
    pub minecraft: Option<String>,
    pub loader: Option<String>,
    pub saved: Vec<PathBuf>,
}

impl App {
    pub fn browsing(browsing: Browsing) -> Self {
        let file = browsing.folder.join("mcman.kdl");
        let document = KdlPack::new(file.clone(), "browse".to_owned(), String::new());
        let mut app = App::new(OpenPack {
            file: PackFile::Manifest(file),
            document: Box::new(document),
            locked: LockedVersions::default(),
        });
        app.pack.browsing = Some(browsing);
        app.pack.read_header();

        app
    }

    pub fn search_or_open(&mut self, text: &str) {
        self.start_adding(self.ui.settings.add_from);
        if let Some(add) = self.add_page_mut() {
            add.input = text.into();
            if !text.is_empty() {
                add.focus = AddFocus::Input;
            }
        }
        if !self.open_typed_address() && !text.is_empty() {
            self.typed_into_add(false);
        }
    }

    pub fn saved_files(&self) -> &[PathBuf] {
        self.pack
            .browsing
            .as_ref()
            .map_or(&[], |browsing| &browsing.saved)
    }

    pub(crate) fn open_typed_address(&mut self) -> bool {
        let typed = self.add_page().filter(|_| self.pack.is_browsing());
        let Some(address) = typed.and_then(|add| ProjectAddress::read(add.input.value())) else {
            return false;
        };
        self.open_address(address);

        true
    }

    pub(crate) fn download(&mut self, release: &PageRelease) {
        let first = release.dated.release.clone();
        if release.other_files.is_empty() {
            return self.save_file(first);
        }
        let title = first.version_number.clone();
        let found = std::iter::once(first)
            .chain(release.other_files.iter().cloned())
            .map(|file| SearchResult::new(file.file_name.clone(), NextStep::Download(file)))
            .collect();

        self.open_page(Page::Choose(Box::new(ChoosePage {
            title,
            results: Results {
                found,
                ..Results::default()
            },
        })));
    }

    pub(crate) fn save_file(&mut self, release: ReleaseFile) {
        let Some(browsing) = &self.pack.browsing else {
            return;
        };
        if self.ui.busy.is_some() {
            return;
        }
        let folder = browsing.folder.clone();
        self.ui.busy = Some(DOWNLOADING);
        self.ui
            .worker_requests
            .push(WorkerRequest::Download { release, folder });
    }

    pub(crate) fn downloaded(&mut self, saved: Result<PathBuf, String>) {
        self.ui.busy = None;
        match saved {
            Ok(path) => {
                self.ui
                    .say(Icon::Done, &format!("saved {}", path.display()));
                if let Some(browsing) = &mut self.pack.browsing {
                    browsing.saved.push(path);
                }
            }
            Err(error) => self.ui.complain(error),
        }
    }
}

impl KnownPack {
    pub(crate) fn is_browsing(&self) -> bool {
        self.browsing.is_some()
    }
}
