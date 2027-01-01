use std::time::{Duration, Instant};

use mcman_edit::Entry;
use mcman_editing::{
    find::{FindRequest, GitHubListing, NextStep},
    link::Link,
    source_kind::SourceKind,
};
use mcman_model::project_kind::ProjectKind;
use tui_input::Input;

mod keys;

use crate::{
    app::{AddFocus, AddPage, App, ChoosePage, Page, PagesBeside, Results},
    worker::WorkerRequest,
};

fn pause_for(source: SourceKind) -> Duration {
    Duration::from_millis(match source {
        // GitHub allows ten searches a minute without a token.
        SourceKind::GitHub => 800,
        SourceKind::Modrinth | SourceKind::CurseForge | SourceKind::Hangar | SourceKind::Spigot => {
            300
        }
        SourceKind::Maven => 500,
        SourceKind::Url
        | SourceKind::File
        | SourceKind::Folder
        | SourceKind::PaperMc
        | SourceKind::Fabric
        | SourceKind::NeoForge
        | SourceKind::Forge => 0,
    })
}

fn is_picked_from_a_list(source: SourceKind) -> bool {
    matches!(
        source,
        SourceKind::PaperMc | SourceKind::Fabric | SourceKind::NeoForge | SourceKind::Forge
    )
}

fn search_after(add: &mut AddPage, pause: Duration) {
    add.due = Some(Instant::now() + pause);
    add.results.searching = true;
}

impl App {
    pub(crate) fn sources_offered(&self) -> Vec<SourceKind> {
        if self.pack.is_browsing() {
            SourceKind::with_project_pages().collect()
        } else {
            SourceKind::offered(
                &self.pack.header_of(self.tree.anchor(&self.pack)),
                self.pack.document.manifest().is_none(),
            )
        }
    }

    pub(crate) fn start_adding(&mut self, from: SourceKind) {
        let folder = self
            .tree
            .anchor(&self.pack)
            .map(Entry::inner_folder)
            .unwrap_or_default();
        let header = self.pack.header_of(self.tree.anchor(&self.pack));
        let kind = ProjectKind::in_folder(&folder, &header.loaders);
        let sources = self.sources_offered();
        let source = sources
            .iter()
            .position(|source| *source == from)
            .unwrap_or_default();
        let focus = if self.pack.is_browsing() {
            AddFocus::Types
        } else if is_picked_from_a_list(from) {
            AddFocus::Results
        } else {
            AddFocus::Input
        };
        let mut add = AddPage {
            input: Input::default(),
            sources,
            source,
            kind,
            destination: None,
            results: Results::default(),
            due: None,
            opens_the_only_result: false,
            focus,
            beside: PagesBeside::default(),
        };
        search_after(&mut add, Duration::ZERO);
        self.pack.added.clear();
        self.open_page(Page::Add(Box::new(add)));
    }

    pub(crate) fn switch_source(&mut self, to: usize) {
        let Some(Page::Add(add)) = self.page_mut() else {
            return;
        };
        add.source = to % add.sources.len();
        add.results = Results::default();
        add.opens_the_only_result = false;
        search_after(add, Duration::ZERO);
    }

    pub(crate) fn search_again(&mut self) {
        if let Some(add) = self.add_page_mut() {
            add.results = Results::default();
            search_after(add, Duration::ZERO);
        }
    }

    pub(crate) fn typed_into_add(&mut self, was_pasted: bool) {
        let root = self.pack.root().to_owned();
        let is_browsing = self.pack.is_browsing();
        let Some(Page::Add(add)) = self.page_mut() else {
            return;
        };
        add.results = Results::default();
        add.opens_the_only_result = false;

        if let Some(link) = Link::read(add.input.value()) {
            let wanted = link.source(&root);
            if let Some(position) = add.sources.iter().position(|source| *source == wanted) {
                add.source = position;
                add.opens_the_only_result = was_pasted;
            } else {
                add.due = None;
                let problem = if is_browsing {
                    format!("there's nothing to browse at a {} link", wanted.name())
                } else {
                    format!("this pack cannot hold a {}", wanted.name())
                };
                add.results.problem = Some(problem);
                return;
            }
        }
        search_after(add, pause_for(add.source()));
    }

    pub(super) fn search_when_due(&mut self, now: Instant) {
        let is_due = self
            .add_page()
            .is_some_and(|add| add.due.is_some_and(|due| now >= due));
        if !is_due {
            return;
        }
        let generation = self.ui.next_generation();
        let header = self.header_here().as_ref().clone();
        let root = self.pack.root().to_owned();
        let is_browsing = self.pack.is_browsing();
        let Some(add) = self.add_page_mut() else {
            return;
        };
        add.due = None;
        add.results.generation = generation;
        let request = FindRequest {
            header,
            kind: (!is_browsing).then_some(add.kind),
            source: add.source(),
            text: add.input.value().to_owned(),
            root,
        };
        self.ui.worker_requests.push(WorkerRequest::Find {
            generation,
            request: Box::new(request),
        });
    }

    pub(crate) fn open_listing(&mut self, title: String, listing: GitHubListing) {
        let generation = self.ui.next_generation();
        self.ui.worker_requests.push(WorkerRequest::Open {
            generation,
            listing,
        });
        self.open_page(Page::Choose(Box::new(ChoosePage {
            title,
            results: Results {
                generation,
                searching: true,
                ..Results::default()
            },
        })));
    }

    pub(crate) fn open_result(&mut self, is_without_asking: bool) {
        let Some(found) = self
            .results_mut()
            .and_then(|results| results.current().cloned())
        else {
            return;
        };
        let is_without_asking = is_without_asking && found.can_be_added && !self.pack.is_browsing();
        match found.next_step.clone() {
            NextStep::Download(release) => self.save_file(release),
            NextStep::Add(addon) => {
                if is_without_asking {
                    self.add_straight_away(&found.title, addon);
                } else if !self.open_project_of_result(&found) {
                    self.ask_to_add(found, addon);
                }
            }
            NextStep::Open(listing) => {
                if is_without_asking || !self.open_project_of_result(&found) {
                    self.open_listing(found.title, listing);
                }
            }
            NextStep::Type(text) => {
                if let Some(Page::Add(add)) = self.page_mut() {
                    add.input = Input::new(text);
                    add.focus = AddFocus::Input;
                    self.typed_into_add(false);
                }
            }
        }
    }
}
