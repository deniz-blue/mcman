use std::path::PathBuf;

use mcman_edit::{kdl::KdlPack, ProjectVersion};
use mcman_editing::{
    download::download_release,
    find::{NextStep, SearchResult},
    lock::LockedVersions,
    open::OpenPack,
    providers::PublishedRelease,
};
use mcman_ops::convert::pack_file::PackFile;

use crate::{
    app::{AddFocus, App, ChoosePage, Page, Results},
    icons::Icon,
    worker::message,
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
        let named = typed.and_then(|add| add.input.value().parse().ok());

        named.is_some_and(|addon| self.open_page_of(&addon))
    }

    pub(crate) fn download(&mut self, release: &PublishedRelease) {
        let first = release.version.clone();
        if release.other_files.is_empty() {
            return self.save_file(first);
        }
        let title = first.number.clone();
        let found = first
            .file
            .iter()
            .chain(&release.other_files)
            .map(|file| {
                let offered = ProjectVersion {
                    file: Some(file.clone()),
                    ..first.clone()
                };

                SearchResult::new(file.path.to_string(), NextStep::Download(Box::new(offered)))
            })
            .collect();

        self.open_page(Page::Choose(Box::new(ChoosePage {
            title,
            results: Results {
                found,
                ..Results::default()
            },
        })));
    }

    pub(crate) fn save_file(&mut self, release: ProjectVersion) {
        let Some(browsing) = &self.pack.browsing else {
            return;
        };
        if self.jobs.busy.is_some() {
            return;
        }
        let folder = browsing.folder.clone();
        self.jobs.busy = Some(DOWNLOADING);
        self.jobs.ask_then(
            move |ctx| async move {
                download_release(&ctx, &release, &folder)
                    .await
                    .map_err(message)
            },
            App::downloaded,
        );
    }

    fn downloaded(&mut self, saved: Result<PathBuf, String>) {
        self.jobs.busy = None;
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
