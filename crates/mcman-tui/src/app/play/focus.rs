use mcman_io::relative_path::RelativePath;
use mcman_ops::play::own_files::OwnFiles;

use crate::app::play::{Game, PlaySession, Question};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PlayAction {
    Launch,
    Kill,
    Restart,
    OpenFolder,
    Keep,
    Replace,
    Pull,
    PlayAnyway,
}

impl PlayAction {
    pub const ABOUT_OWN_FILES: [Self; 2] = [Self::Keep, Self::Replace];
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PlayFocus {
    Instance,
    Action(PlayAction),
    Change(String),
    File(RelativePath),
    Backup,
}

impl PlaySession {
    pub fn game_actions(&self) -> Vec<PlayAction> {
        let launch = match (&self.game, &self.question) {
            _ if self.is_building => Vec::new(),
            (Game::Running(_), _) => vec![PlayAction::Kill, PlayAction::Restart],
            (Game::Stopped, None) => vec![PlayAction::Launch],
            _ => Vec::new(),
        };

        launch.into_iter().chain([PlayAction::OpenFolder]).collect()
    }

    pub fn own_files_to_ask_about(&self) -> Option<&OwnFiles> {
        match &self.question {
            Some(Question::OwnFiles(own)) if !self.is_building => Some(own),
            Some(Question::OwnFiles(_) | Question::PlayUndoesChanges) | None => None,
        }
    }

    pub fn actions_under_the_changes(&self) -> Vec<PlayAction> {
        let mut actions = Vec::new();
        if self.picked_count() > 0 {
            actions.push(PlayAction::Pull);
        }
        if matches!(self.question, Some(Question::PlayUndoesChanges)) && !self.is_building {
            actions.push(PlayAction::PlayAnyway);
        }

        actions
    }

    fn change_rows(&self) -> Vec<Vec<PlayFocus>> {
        let mut rows = Vec::new();

        for change in self.listed_changes() {
            rows.push(vec![PlayFocus::Change(change.path.clone())]);
            if self.shows_the_files_of(change) {
                let files = change.files.iter().cloned();
                rows.extend(files.map(|file| vec![PlayFocus::File(file)]));
            }
        }

        rows
    }

    pub fn focus_rows(&self) -> Vec<Vec<PlayFocus>> {
        let buttons = |actions: &[PlayAction]| -> Vec<PlayFocus> {
            actions.iter().copied().map(PlayFocus::Action).collect()
        };
        let mut rows = vec![vec![PlayFocus::Instance]];
        if self.own_files_to_ask_about().is_some() {
            rows.push(buttons(&PlayAction::ABOUT_OWN_FILES));

            return rows;
        }
        rows.push(buttons(&self.game_actions()));
        rows.extend(self.backup.is_some().then(|| vec![PlayFocus::Backup]));
        rows.extend(self.change_rows());
        let under_the_changes = buttons(&self.actions_under_the_changes());
        if !under_the_changes.is_empty() {
            rows.push(under_the_changes);
        }

        rows
    }

    pub fn selected(&self) -> Option<PlayFocus> {
        let focuses: Vec<PlayFocus> = self.focus_rows().into_iter().flatten().collect();
        if let Some(cursor) = self
            .cursor
            .as_ref()
            .filter(|cursor| focuses.contains(cursor))
        {
            return Some(cursor.clone());
        }
        if matches!(self.question, Some(Question::OwnFiles(_))) || self.is_busy() {
            return None;
        }
        let first_change = || {
            focuses
                .iter()
                .find(|focus| matches!(focus, PlayFocus::Change(_)))
                .cloned()
        };

        match (&self.question, &self.game) {
            (Some(Question::PlayUndoesChanges), _) => first_change(),
            (_, Game::Running(_)) => {
                first_change().or(Some(PlayFocus::Action(PlayAction::OpenFolder)))
            }
            _ => Some(PlayFocus::Action(PlayAction::Launch))
                .filter(|launch| focuses.contains(launch)),
        }
    }

    pub fn move_down(&mut self, by: isize) {
        let rows = self.focus_rows();
        let selected = self.selected();
        let at = selected.as_ref().and_then(|selected| {
            rows.iter().enumerate().find_map(|(row, focuses)| {
                let column = focuses.iter().position(|focus| focus == selected)?;

                Some((row, column))
            })
        });
        let next = match at {
            Some((row, column)) => {
                let row = row.saturating_add_signed(by).min(rows.len() - 1);
                rows[row].get(column).or_else(|| rows[row].last())
            }
            None if by > 0 => rows.get(1).and_then(|row| row.first()),
            None => rows.first().and_then(|row| row.first()),
        };
        self.cursor = next.cloned().or(selected);
    }

    pub fn move_across(&mut self, by: isize) {
        let rows = self.focus_rows();
        let selected = self.selected();
        let next = match &selected {
            Some(selected) => rows
                .iter()
                .find(|row| row.contains(selected))
                .and_then(|row| {
                    let column = row.iter().position(|focus| focus == selected)?;

                    row.get(column.saturating_add_signed(by).min(row.len() - 1))
                }),
            None => rows
                .get(1)
                .and_then(|row| if by > 0 { row.first() } else { row.last() }),
        };
        self.cursor = next.cloned().or(selected);
    }
}
