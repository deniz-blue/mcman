use ratatui::crossterm::event::KeyCode;

use super::requests::PageRequest;
use crate::app::{commands::Shortcut, pack::KnownPack, ui::Ui};

pub(crate) const ENTER: &[Shortcut] = &[Shortcut::of("enter", KeyCode::Enter)];
pub(crate) const ENTER_OR_SPACE: &[Shortcut] = &[
    Shortcut::of("enter", KeyCode::Enter),
    Shortcut::of("space", KeyCode::Char(' ')),
];
pub(crate) const LEFT: &[Shortcut] =
    &[Shortcut::of("←", KeyCode::Left), Shortcut::letter("h", 'h')];
pub(crate) const RIGHT: &[Shortcut] = &[
    Shortcut::of("→", KeyCode::Right),
    Shortcut::letter("l", 'l'),
];
const ESCAPE: &[Shortcut] = &[
    Shortcut::of("esc", KeyCode::Esc),
    Shortcut::of("backspace", KeyCode::Backspace),
];
const DOWN: &[Shortcut] = &[Shortcut::of("↓", KeyCode::Down)];

pub(crate) struct PageKey<Shown> {
    pub shortcuts: &'static [Shortcut],
    pub words: fn(&Shown, &KnownPack, &Ui) -> Option<&'static str>,
    pub run: Option<fn(&mut Shown, &KnownPack, &mut Ui) -> PageRequest>,
}

impl<Shown> PageKey<Shown> {
    pub(crate) const BACK: Self = Self {
        shortcuts: ESCAPE,
        words: |_, _, _| Some("back"),
        run: Some(|_, _, _| PageRequest::Back),
    };

    pub(crate) const SCROLL: Self = Self {
        shortcuts: DOWN,
        words: |_, _, ui| ui.drawn.page_can_scroll.then_some("scroll"),
        run: None,
    };
}

pub(crate) struct KeyTable<Shown: 'static>(pub &'static [PageKey<Shown>]);

impl<Shown> KeyTable<Shown> {
    pub(crate) fn press(
        &self,
        shown: &mut Shown,
        code: KeyCode,
        pack: &KnownPack,
        ui: &mut Ui,
    ) -> Option<PageRequest> {
        let key = self
            .0
            .iter()
            .find(|key| key.shortcuts.iter().any(|one| one.is_the_key(code)))?;

        key.run.map(|run| run(shown, pack, ui))
    }

    pub(crate) fn hints<'a>(
        &self,
        shown: &'a Shown,
        pack: &'a KnownPack,
        ui: &'a Ui,
    ) -> impl Iterator<Item = (&'static Shortcut, &'static str)> + 'a {
        let keys: &'static [PageKey<Shown>] = self.0;

        keys.iter().filter_map(move |key| {
            let shortcut = key.shortcuts.first()?;

            (key.words)(shown, pack, ui).map(|words| (shortcut, words))
        })
    }
}
