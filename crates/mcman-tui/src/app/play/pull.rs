use std::{sync::Arc, time::Instant};

use mcman_edit::Entry;
use mcman_editing::open::OpenPack;
use mcman_ops::pull::FolderChanges;

use crate::{
    app::{changes::same_entry, pages::AfterReload, play::Question, App, Page},
    icons::Icon,
    play_jobs::pull,
    worker::message_with_a_reason_per_line,
};

impl App {
    pub(super) fn listed_the_changes(&mut self, found: Result<Option<FolderChanges>, String>) {
        let Some(session) = self.session_mut() else {
            return;
        };
        session.changes_poll.ended(Instant::now());
        if session.is_building || session.is_pulling {
            return;
        }
        match found {
            Ok(found) => {
                if let Some(settled) = session.problem_listing_changes.take() {
                    session.problem.take_if(|problem| *problem == settled);
                }
                let has_none = found.as_ref().is_none_or(|found| found.changes.is_empty());
                if has_none && matches!(session.question, Some(Question::PlayUndoesChanges)) {
                    session.question = None;
                }
                session.changes = found.map(Arc::new);
            }
            Err(error) => session.problem_listing_changes = Some(error),
        }
    }

    pub(crate) fn pull_the_picked(&mut self) {
        let file = self.pack.file.clone();
        let manifest = self.pack.file_path().to_owned();
        let Some(page) = self.play_page() else {
            return;
        };
        let generation = page.generation;
        let played = page.played_target(manifest);
        let Some(session) = self.session_mut() else {
            return;
        };
        if session.is_pulling || session.is_building {
            return;
        }
        let taken = match session.picked_changes() {
            Ok(taken) => taken,
            Err(error) => {
                session.problem = Some(error.to_string());
                return;
            }
        };
        let Some(found) = session.changes.clone().filter(|_| !taken.is_empty()) else {
            return;
        };
        session.is_pulling = true;
        session.problem = None;
        self.jobs.ask_then(
            move |ctx| async move {
                let pulled = pull(&ctx, played, file, &found, &taken).await;

                pulled.map_err(message_with_a_reason_per_line)
            },
            move |app, pulled| app.pulled(generation, pulled),
        );
    }

    fn pulled(&mut self, generation: u64, pulled: Result<(Box<OpenPack>, usize), String>) {
        let is_for_this_page = self.is_the_play_page(generation);
        match pulled {
            Ok((pack, count)) => {
                self.take_in_the_pulled_pack(*pack);
                self.ui.say(Icon::Done, &format!("pulled {count}"));
                if let Some(session) = self.session_mut().filter(|_| is_for_this_page) {
                    session.is_pulling = false;
                    session.changes = None;
                    session.question = None;
                    session.cursor = None;
                    session.picks.clear();
                    session.changes_poll.ask_again_at_once();
                }
            }
            Err(error) => {
                if let Some(session) = self.session_mut().filter(|_| is_for_this_page) {
                    session.is_pulling = false;
                    session.changes_poll.ask_again_at_once();
                    session.problem = Some(error);
                } else {
                    self.ui.complain(error);
                }
            }
        }
    }

    fn take_in_the_pulled_pack(&mut self, pack: OpenPack) {
        if self.is_unsaved() {
            return;
        }
        let entries_before = self.pack.entries.clone();
        let open_pages = std::mem::take(&mut self.pages);
        self.replace_the_pack(pack);

        for mut page in open_pages {
            if !self.point_at_the_same_entries(&mut page, &entries_before) {
                break;
            }
            self.pages.push(page);
        }
    }

    fn point_at_the_same_entries(&mut self, page: &mut Page, entries_before: &[Entry]) -> bool {
        match page.behaviour_mut().after_a_reload() {
            AfterReload::Stays => true,
            AfterReload::Closes => false,
            AfterReload::FollowsTarget { name, entry } => {
                let Some(target) = Entry::target_named(&self.pack.entries, name) else {
                    return false;
                };
                *entry = target.id.clone();
                self.tree.reveal(&self.pack, entry);
                true
            }
            AfterReload::Follows(id) => match same_entry(entries_before, &self.pack.entries, id) {
                Some(found) => {
                    *id = found;
                    true
                }
                None => false,
            },
        }
    }
}
