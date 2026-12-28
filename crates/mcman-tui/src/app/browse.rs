use std::path::PathBuf;

use mcman_edit::{kdl::KdlPack, Release};
use mcman_ops::editing::{
    Found, ListedChannel, LockedVersions, OpenPack, PackFile, PageRelease, ProjectAddress, Then,
};

use crate::{
    app::{AddFocus, App, ChoosePage, Page, ProjectView, Results},
    icons::Icon,
    worker::Command,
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
        let document = KdlPack::parse(file.clone(), "browse".to_owned(), String::new())
            .expect("an empty manifest reads");
        let mut app = App::new(OpenPack {
            file: PackFile::Manifest(file),
            document: Box::new(document),
            locked: LockedVersions::default(),
        });
        app.browsing = Some(browsing);
        app.read_header();

        app
    }

    pub fn search_or_open(&mut self, text: &str) {
        self.start_adding(self.settings.add_from);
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

    pub(crate) fn is_browsing(&self) -> bool {
        self.browsing.is_some()
    }

    pub fn saved_files(&self) -> &[PathBuf] {
        self.browsing
            .as_ref()
            .map_or(&[], |browsing| &browsing.saved)
    }

    pub(crate) fn open_typed_address(&mut self) -> bool {
        let typed = self.add_page().filter(|_| self.is_browsing());
        let Some(address) = typed.and_then(|add| ProjectAddress::read(add.input.value())) else {
            return false;
        };
        self.open_address(address);

        true
    }

    pub(crate) fn release_to_download<'a>(&self, view: &'a ProjectView) -> Option<&'a PageRelease> {
        let releases = &view.loaded()?.releases;
        let wanted = view.wanted_version.as_deref();
        let is_wanted = |release: &&PageRelease| {
            let release = &release.dated.release;

            wanted.is_some_and(|wanted| {
                wanted == release.version_number || wanted == release.version_id
            })
        };
        let is_stable = |release: &&PageRelease| release.dated.channel == ListedChannel::Release;

        releases
            .iter()
            .find(is_wanted)
            .or_else(|| releases.iter().find(is_stable))
            .or_else(|| releases.first())
    }

    pub(crate) fn download(&mut self, release: &PageRelease) {
        let first = release.dated.release.clone();
        if release.other_files.is_empty() {
            return self.save_file(first);
        }
        let title = first.version_number.clone();
        let found = std::iter::once(first)
            .chain(release.other_files.iter().cloned())
            .map(|file| Found::new(file.file_name.clone(), Then::Download(file)))
            .collect();

        self.open_page(Page::Choose(Box::new(ChoosePage {
            title,
            results: Results {
                found,
                ..Results::default()
            },
        })));
    }

    pub(crate) fn save_file(&mut self, release: Release) {
        let Some(browsing) = &self.browsing else {
            return;
        };
        if self.busy.is_some() {
            return;
        }
        let folder = browsing.folder.clone();
        self.busy = Some(DOWNLOADING);
        self.commands.push(Command::Download { release, folder });
    }

    pub(crate) fn downloaded(&mut self, saved: Result<PathBuf, String>) {
        self.busy = None;
        match saved {
            Ok(path) => {
                self.say(Icon::Done, &format!("saved {}", path.display()));
                if let Some(browsing) = &mut self.browsing {
                    browsing.saved.push(path);
                }
            }
            Err(error) => self.complain(error),
        }
    }
}
