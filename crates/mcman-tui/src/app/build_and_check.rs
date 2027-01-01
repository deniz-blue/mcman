use mcman_check::summary::CheckSummary;
use mcman_edit::Entry;
use mcman_editing::lock::{locked_versions, LockedVersions};

use crate::{
    app::{commands::Screen, App, FindingsPage, Page},
    icons::Icon,
    view::text::TextScroll,
    worker::{build_target, check_targets_of, message},
};

pub(crate) enum AfterSaving {
    Quit,
    Play(String),
    Build(String),
    Check,
}

impl App {
    pub(crate) fn saves_first(&mut self, then: AfterSaving) -> bool {
        if !self.is_unsaved() {
            return false;
        }
        self.back_to(0);
        self.save(Some(then));

        true
    }

    pub(crate) fn carry_on_after_saving(&mut self) {
        let Some(then) = self.jobs.after_saving.take() else {
            return;
        };
        let name = match &then {
            AfterSaving::Quit => return self.ui.quit(),
            AfterSaving::Check => return self.check_the_pack(),
            AfterSaving::Play(name) | AfterSaving::Build(name) => name,
        };
        let Some(target) = Entry::target_named(&self.pack.entries, name).cloned() else {
            return;
        };
        self.tree.reveal(&self.pack, &target.id);
        match then {
            AfterSaving::Play(_) => self.open_play(&target),
            AfterSaving::Build(_) => self.build_target(&target),
            AfterSaving::Quit | AfterSaving::Check => {}
        }
    }

    pub(crate) fn build(&mut self, screen: Screen) {
        if let Some(target) = self.target_of(screen) {
            self.build_target(&target);
        }
    }

    pub(crate) fn build_target(&mut self, target: &Entry) {
        if self.jobs.busy.is_some() || self.saves_first(AfterSaving::Build(target.name.clone())) {
            return;
        }
        self.ui.notice = None;
        self.jobs.busy = Some("building");
        let manifest = self.pack.file_path().to_owned();
        let name = target.name.clone();
        let wanted = name.clone();
        self.jobs.ask_then(
            move |ctx| async move { build_target(&ctx, manifest, wanted).await.map_err(message) },
            move |app, built| app.built(&name, built),
        );
    }

    fn built(&mut self, target: &str, built: Result<(), String>) {
        self.jobs.busy = None;
        match built {
            Ok(()) => {
                self.ui.say(Icon::Done, &format!("built {target}"));
                self.read_the_lockfile_again();
            }
            Err(error) => self.ui.complain(error),
        }
    }

    pub(crate) fn check_the_pack(&mut self) {
        if self.jobs.busy.is_some() || self.saves_first(AfterSaving::Check) {
            return;
        }
        self.ui.notice = None;
        self.jobs.busy = Some("checking");
        let manifest = self.pack.file_path().to_owned();
        self.jobs.ask_then(
            move |ctx| async move { check_targets_of(&ctx, manifest).await.map_err(message) },
            App::checked,
        );
    }

    fn checked(&mut self, checked: Result<(CheckSummary, Option<String>), String>) {
        self.jobs.busy = None;
        let (summary, problem) = match checked {
            Ok(checked) => checked,
            Err(error) => return self.ui.complain(error),
        };
        self.read_the_lockfile_again();
        if summary.groups.is_empty() {
            self.ui.say(Icon::Done, &summary.counts());
        } else {
            self.back_to(0);
            self.open_page(Page::Findings(Box::new(FindingsPage {
                summary,
                scroll: TextScroll::default(),
            })));
        }
        if let Some(problem) = problem {
            self.ui.complain(problem);
        }
    }

    pub(crate) fn read_the_lockfile_again(&mut self) {
        let manifest = self.pack.file_path().to_owned();
        self.jobs.ask_then(
            move |_| async move { locked_versions(&manifest).map_err(message) },
            App::lockfile_read,
        );
    }

    fn lockfile_read(&mut self, locked: Result<LockedVersions, String>) {
        if let Ok(locked) = locked {
            self.pack.locked = locked;
            self.reread();
        }
    }

    pub(crate) fn target_of(&self, screen: Screen) -> Option<Entry> {
        screen
            .entry(self)
            .filter(|entry| entry.target().is_some() && self.pack.document.manifest().is_some())
    }
}
