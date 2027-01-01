use ratatui::{
    crossterm::event::KeyEvent,
    layout::{Position, Rect},
};

use crate::app::{crumbs::Go, PlayFocus, Tab};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ClickTarget {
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
pub(crate) struct Hits(Vec<(Rect, ClickTarget)>);

impl Hits {
    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn add(&mut self, area: Rect, target: ClickTarget) {
        self.0.push((area, target));
    }

    pub fn append(&mut self, mut later: Self) {
        self.0.append(&mut later.0);
    }

    pub fn area_of(&self, wanted: &ClickTarget) -> Option<Rect> {
        self.0
            .iter()
            .rev()
            .find(|(_, target)| target == wanted)
            .map(|(area, _)| *area)
    }

    pub fn at(&self, position: Position) -> Option<&(Rect, ClickTarget)> {
        self.0
            .iter()
            .rev()
            .find(|(area, _)| area.contains(position))
    }
}
