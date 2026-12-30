use mcman_mmc::LauncherKind;
use mcman_ops::play::ListedInstance;
use tui_input::Input;

use crate::app::play::{PlayOptions, PlaySession};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChoiceRow {
    New,
    Launcher(LauncherKind),
    Instance(usize),
    OtherVersions(usize),
}

impl ChoiceRow {
    pub fn is_selectable(self) -> bool {
        !matches!(self, Self::Launcher(_))
    }
}

pub(crate) struct Chooser {
    pub listing: PlayOptions,
    pub filter: Input,
    pub shows_others: bool,
    pub selected: usize,
    pub was_playing: Option<Box<PlaySession>>,
}

impl Chooser {
    pub fn new(listing: PlayOptions, was_playing: Option<Box<PlaySession>>) -> Self {
        Self {
            listing,
            filter: Input::default(),
            shows_others: false,
            selected: 0,
            was_playing,
        }
    }

    fn matches(&self, listed: &ListedInstance) -> bool {
        let wanted = self.filter.value().to_lowercase();

        listed.instance.name.to_lowercase().contains(&wanted)
    }

    fn is_offered_at_once(&self, listed: &ListedInstance) -> bool {
        listed.fits_target || listed.is_picked || !self.filter.value().is_empty()
    }

    pub fn rows(&self) -> Vec<ChoiceRow> {
        let found = || {
            self.listing
                .instances
                .iter()
                .enumerate()
                .filter(|(_, listed)| self.matches(listed))
        };
        let mut rows = vec![ChoiceRow::New];

        for launcher in &self.listing.launchers {
            let here: Vec<ChoiceRow> = found()
                .filter(|(_, listed)| listed.launcher.kind == launcher.kind)
                .filter(|(_, listed)| self.shows_others || self.is_offered_at_once(listed))
                .map(|(index, _)| ChoiceRow::Instance(index))
                .collect();
            if !here.is_empty() {
                rows.push(ChoiceRow::Launcher(launcher.kind));
                rows.extend(here);
            }
        }
        let others = found()
            .filter(|(_, listed)| !self.is_offered_at_once(listed))
            .count();
        if others > 0 {
            rows.push(ChoiceRow::OtherVersions(others));
        }

        rows
    }

    pub fn selectable(&self) -> Vec<ChoiceRow> {
        let mut rows = self.rows();
        rows.retain(|row| row.is_selectable());

        rows
    }

    pub fn current(&self) -> Option<ChoiceRow> {
        self.selectable().get(self.selected).copied()
    }

    pub fn select_the_first_match(&mut self) {
        let first_instance = self
            .selectable()
            .iter()
            .position(|row| matches!(row, ChoiceRow::Instance(_)));

        self.selected = if self.filter.value().is_empty() {
            0
        } else {
            first_instance.unwrap_or(0)
        };
    }
}
