use ratatui::{
    crossterm::event::KeyEvent,
    layout::{Position, Rect},
};

use crate::settings::Setting;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Row(usize),
    Fold(usize),
    Key(KeyEvent),
    Source(usize),
    Found(usize),
    Side(usize),
    Value(Setting, usize),
    Window,
    Outside,
}

#[derive(Default)]
pub struct Hits(Vec<(Rect, Target)>);

impl Hits {
    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn add(&mut self, area: Rect, target: Target) {
        self.0.push((area, target));
    }

    pub fn at(&self, position: Position) -> Option<&(Rect, Target)> {
        self.0
            .iter()
            .rev()
            .find(|(area, _)| area.contains(position))
    }
}
