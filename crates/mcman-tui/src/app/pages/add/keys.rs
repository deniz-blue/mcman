use mcman_editing::find::SearchResult;
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent};
use tui_input::backend::crossterm::EventHandler;

use crate::{
    app::{
        pack::KnownPack,
        pages::{
            behaviour::HasKeyTable,
            keys::{KeyTable, PageKey, ALT_ENTER, BACK_TAB, CONTROL_T, ENTER, ESCAPE_KEY, TAB},
            PageRequest,
        },
        AddFocus, AddPage,
    },
    view::results::{can_be_added_at_once, opening_verb},
};

impl HasKeyTable for AddPage {
    const KEYS: KeyTable<Self> = KeyTable(&[
        PageKey {
            shortcuts: ENTER,
            words: |page, _, _| page.result_the_keys_act_on().map(opening_verb),
            run: Some(|page, _, _| page.enter(false)),
        },
        PageKey {
            shortcuts: ALT_ENTER,
            words: |page, pack, _| {
                let found = page.result_the_keys_act_on()?;

                can_be_added_at_once(found, pack).then_some("add")
            },
            run: Some(|page, _, _| page.enter(true)),
        },
        PageKey {
            shortcuts: CONTROL_T,
            words: |_, pack, _| (!pack.is_browsing()).then_some("into"),
            run: Some(|_, _, _| PageRequest::ChooseDestination),
        },
        PageKey {
            shortcuts: ESCAPE_KEY,
            words: |_, pack, _| Some(if pack.is_browsing() { "quit" } else { "back" }),
            run: Some(|_, _, _| PageRequest::Back),
        },
        PageKey {
            shortcuts: TAB,
            words: |_, _, _| None,
            run: Some(|page, pack, _| page.cycle_source(pack, 1)),
        },
        PageKey {
            shortcuts: BACK_TAB,
            words: |_, _, _| None,
            run: Some(|page, pack, _| page.cycle_source(pack, -1)),
        },
    ]);

    fn press_unlisted(&mut self, key: KeyEvent, pack: &KnownPack) -> Option<PageRequest> {
        match (self.focused(), key.code) {
            (AddFocus::Types, KeyCode::Left) => self.step_source(-1),
            (AddFocus::Types, KeyCode::Right) => self.step_source(1),
            (AddFocus::Types, KeyCode::Down) => self.focus = AddFocus::Input,
            (AddFocus::Input, KeyCode::Up) if pack.is_browsing() => self.focus = AddFocus::Types,
            (AddFocus::Input, KeyCode::Down) => self.focus = AddFocus::Results,
            (AddFocus::Input, KeyCode::PageUp | KeyCode::PageDown) => {
                self.focus = AddFocus::Results;
                return None;
            }
            (AddFocus::Results, KeyCode::Up) if self.results.selected == 0 => {
                self.focus = AddFocus::Input;
            }
            (
                AddFocus::Results,
                KeyCode::Up
                | KeyCode::Down
                | KeyCode::PageUp
                | KeyCode::PageDown
                | KeyCode::Home
                | KeyCode::End,
            ) => return None,
            _ => return Some(self.type_into_the_field(key, pack)),
        }

        Some(PageRequest::Nothing)
    }
}

impl AddPage {
    fn result_the_keys_act_on(&self) -> Option<&SearchResult> {
        self.results
            .current()
            .filter(|_| self.focused() != AddFocus::Types)
    }

    fn enter(&mut self, is_without_asking: bool) -> PageRequest {
        match self.focused() {
            AddFocus::Types => {
                self.focus = AddFocus::Input;
                PageRequest::Nothing
            }
            AddFocus::Input => PageRequest::SubmitSearch { is_without_asking },
            AddFocus::Results => PageRequest::OpenResult { is_without_asking },
        }
    }

    fn step_source(&mut self, by: isize) {
        let wanted = self.source.saturating_add_signed(by);
        if wanted != self.source && wanted < self.sources.len() {
            self.switch_source(wanted);
        }
    }

    fn cycle_source(&mut self, pack: &KnownPack, by: isize) -> PageRequest {
        if pack.is_browsing() {
            let count = self.sources.len() as isize;
            self.switch_source((self.source as isize + by).rem_euclid(count) as usize);
        }

        PageRequest::Nothing
    }

    fn type_into_the_field(&mut self, key: KeyEvent, pack: &KnownPack) -> PageRequest {
        if key.code == KeyCode::Backspace && self.input.value().is_empty() {
            return if pack.is_browsing() {
                PageRequest::Nothing
            } else {
                PageRequest::Back
            };
        }
        if matches!(
            key.code,
            KeyCode::Char(_) | KeyCode::Backspace | KeyCode::Delete
        ) {
            self.focus = AddFocus::Input;
        }
        let changed = self.input.handle_event(&Event::Key(key));

        if changed.is_some_and(|changed| changed.value) {
            PageRequest::SearchAsTyped
        } else {
            PageRequest::Nothing
        }
    }
}
