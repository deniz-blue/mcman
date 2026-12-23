use ratatui::crossterm::event::KeyCode;

use crate::{
    app::{App, Mode},
    icons::IconSet,
    settings::Setting,
};

pub(crate) fn rows() -> Vec<(Setting, Option<usize>)> {
    Setting::ALL
        .into_iter()
        .flat_map(|setting| match setting {
            Setting::Icons => (0..IconSet::ALL.len())
                .map(|choice| (setting, Some(choice)))
                .collect(),
            _ => vec![(setting, None)],
        })
        .collect()
}

impl App {
    pub(crate) fn on_settings_key(&mut self, code: KeyCode) {
        let rows = rows();
        let Mode::Settings { selected } = &mut self.mode else {
            return;
        };
        let (setting, choice) = rows[*selected];
        let count = setting.choices().len();
        let chosen = setting.chosen(&self.settings);

        match code {
            KeyCode::Up | KeyCode::Char('k') => *selected = selected.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => *selected = (*selected + 1).min(rows.len() - 1),
            KeyCode::Right | KeyCode::Char('l') => self.choose(setting, (chosen + 1) % count),
            KeyCode::Left | KeyCode::Char('h') => {
                self.choose(setting, (chosen + count - 1) % count);
            }
            KeyCode::Enter | KeyCode::Char(' ') => {
                self.choose(setting, choice.unwrap_or((chosen + 1) % count));
            }
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char(',') => self.mode = Mode::Tree,
            _ => {}
        }
    }

    pub(crate) fn choose(&mut self, setting: Setting, choice: usize) {
        setting.choose(&mut self.settings, choice);
        self.save_settings();
        self.reread();
    }
}
