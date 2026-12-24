use ratatui::{
    crossterm::event::KeyEvent,
    layout::{Position, Rect},
};

use crate::app::{crumbs::Go, PlayFocus, Tab};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    Row(usize),
    Fold(usize),
    Key(KeyEvent),
    Crumb(Go),
    Source(usize),
    Item(usize),
    MenuItem(usize),
    Popup,
    QuickAdd(usize),
    Link(String),
    Input,
    Tab(Tab),
    PageAction,
    TurnPicture(isize),
    Play(PlayFocus),
    Choice(usize),
    Unfold(String),
}

#[derive(Default)]
pub(crate) struct Hits(Vec<(Rect, Target)>);

impl Hits {
    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn add(&mut self, area: Rect, target: Target) {
        self.0.push((area, target));
    }

    pub fn area_of(&self, wanted: &Target) -> Option<Rect> {
        self.0
            .iter()
            .rev()
            .find(|(_, target)| target == wanted)
            .map(|(area, _)| *area)
    }

    pub fn at(&self, position: Position) -> Option<&(Rect, Target)> {
        self.0
            .iter()
            .rev()
            .find(|(area, _)| area.contains(position))
    }
}
