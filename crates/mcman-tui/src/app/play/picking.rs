use mcman_io::relative_path::RelativePath;
use mcman_ops::pull::change::Change;

use crate::app::play::{PlayFocus, PlaySession};

impl PlaySession {
    pub fn is_file_picked(&self, change: &Change, file: &RelativePath) -> bool {
        change.can_be_taken()
            && self
                .picks
                .get(file)
                .copied()
                .unwrap_or(change.is_picked_by_default)
    }

    pub fn picked_files<'a>(
        &'a self,
        change: &'a Change,
    ) -> impl Iterator<Item = &'a RelativePath> {
        change
            .files
            .iter()
            .filter(|file| self.is_file_picked(change, file))
    }

    pub fn picked_count(&self) -> usize {
        self.listed_changes()
            .iter()
            .filter(|change| self.picked_files(change).next().is_some())
            .count()
    }

    pub fn picked_changes(&self) -> miette::Result<Vec<Change>> {
        let Some(found) = &self.changes else {
            return Ok(Vec::new());
        };
        let mut taken = Vec::new();
        let mut in_part = Vec::new();

        for change in &found.changes {
            let picked: Vec<String> = self.picked_files(change).map(ToString::to_string).collect();
            if picked.len() == change.files.len() {
                taken.push(change.clone());
            } else {
                in_part.extend(picked);
            }
        }
        if !in_part.is_empty() {
            taken.extend(found.named(&in_part)?);
        }

        Ok(taken)
    }

    pub fn toggle(&mut self, focus: &PlayFocus) {
        let Some(found) = self.changes.clone() else {
            return;
        };
        let files: Vec<(&Change, &RelativePath)> = found
            .changes
            .iter()
            .filter(|change| change.can_be_taken())
            .flat_map(|change| change.files.iter().map(move |file| (change, file)))
            .filter(|(change, file)| match focus {
                PlayFocus::Change(path) => change.path == *path,
                PlayFocus::File(wanted) => *file == wanted,
                _ => false,
            })
            .collect();
        let are_all_picked = files
            .iter()
            .all(|(change, file)| self.is_file_picked(change, file));

        for (_, file) in files {
            self.picks.insert(file.clone(), !are_all_picked);
        }
    }

    pub fn unfold(&mut self, open: bool) -> bool {
        let Some(focus) = self.selected() else {
            return false;
        };
        let change = self.listed_changes().iter().find(|change| match &focus {
            PlayFocus::Change(path) => change.path == *path,
            PlayFocus::File(file) => change.files.contains(file),
            PlayFocus::Instance | PlayFocus::Action(_) | PlayFocus::Backup => false,
        });
        let Some(path) = change
            .filter(|change| change.can_be_taken_file_by_file())
            .map(|change| change.path.clone())
        else {
            return false;
        };
        if open {
            self.unfolded.insert(path);
        } else {
            self.unfolded.remove(&path);
            self.cursor = Some(PlayFocus::Change(path));
        }

        true
    }

    pub fn toggle_unfolded(&mut self, path: String) {
        if !self.unfolded.remove(&path) {
            self.unfolded.insert(path);
        }
    }

    pub fn shows_the_files_of(&self, change: &Change) -> bool {
        change.can_be_taken_file_by_file() && self.unfolded.contains(&change.path)
    }
}
