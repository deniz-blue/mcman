use ratatui::{
    layout::Rect,
    text::{Line, Span},
    Frame,
};

use super::{
    behaviour::{DrawFromTheApp, HasKeyTable, PageBehaviour},
    keys::{KeyTable, PageKey},
};
use crate::{
    app::{
        commands::COMMANDS,
        crumbs::{crumb, Crumb, Go},
        movement::Movable,
        pack::KnownPack,
        ui::Ui,
        App,
    },
    icons::Icon,
    view::{
        text::{ScrolledText, TextScroll},
        tinted,
    },
};

const KEYS_BEFORE_THE_COMMANDS: [(&str, &str); 5] = [
    ("up down", "choose a row"),
    ("right left", "unfold, fold"),
    ("enter", "unfold, or open"),
    ("esc", "back"),
    (": ctrl+p", "commands"),
];

const KEYS_AFTER_THE_COMMANDS: [(&str, &str); 7] = [
    ("j k h l", "as the arrows"),
    ("K", "kill the game"),
    ("o", "open a mod's web page"),
    ("alt+enter", "add without opening"),
    ("ctrl+t", "where to add"),
    ("click", "choose a row, arrow folds"),
    ("twice", "as enter"),
];

const LEGEND: [(Icon, &str); 16] = [
    (Icon::Pack, "the pack"),
    (Icon::Platform, "platform"),
    (Icon::Target, "target"),
    (Icon::Include, "include"),
    (Icon::FolderClosed, "dir"),
    (Icon::Guide, "on disk, inside use folder"),
    (Icon::Group, "group"),
    (Icon::Box, "use, package"),
    (Icon::Config, "config file"),
    (Icon::Overwrite, "overwrites on update"),
    (Icon::Keep, "keeps the player's file"),
    (Icon::Newer, "newer version"),
    (Icon::Unsaved, "unsaved"),
    (Icon::GitHub, "use github"),
    (Icon::Url, "use download"),
    (Icon::Git, "use git"),
];

#[derive(Default)]
pub struct HelpPage {
    pub scroll: TextScroll,
}

impl HasKeyTable for HelpPage {
    const KEYS: KeyTable<Self> = KeyTable(&[PageKey::SCROLL, PageKey::BACK]);
}

impl PageBehaviour for HelpPage {
    fn movable(&mut self, _pack: &KnownPack, _ui: &Ui) -> Option<Movable<'_>> {
        Some(Movable::Text(&mut self.scroll.row))
    }

    fn draw(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        _pack: &KnownPack,
        ui: &mut Ui,
    ) -> Option<DrawFromTheApp> {
        let text = ScrolledText(lines(ui, area.width >= 72));
        frame.render_stateful_widget(text, area, &mut self.scroll);
        ui.drawn.page_can_scroll = self.scroll.can_scroll;

        None
    }

    fn add_crumbs(&self, _app: &App, depth: usize, crumbs: &mut Vec<Crumb>) {
        crumbs.push(crumb(None, "keys", Go::Depth(depth)));
    }
}

fn listed_keys() -> Vec<(String, String)> {
    let written = |(key, what): (&str, &str)| (key.to_owned(), what.to_owned());
    let of_commands = COMMANDS
        .iter()
        .filter(|command| !command.shortcuts.is_empty())
        .map(|command| {
            let shown: Vec<&str> = command
                .shortcuts
                .iter()
                .map(|shortcut| shortcut.shown)
                .collect();

            (shown.join(" "), command.name.to_lowercase())
        });

    KEYS_BEFORE_THE_COMMANDS
        .into_iter()
        .map(written)
        .chain(of_commands)
        .chain(KEYS_AFTER_THE_COMMANDS.into_iter().map(written))
        .collect()
}

fn lines(ui: &Ui, two_columns: bool) -> Vec<Line<'static>> {
    let icons = ui.icons();
    let keys: Vec<Line> = listed_keys()
        .into_iter()
        .map(|(key, what)| {
            Line::from(vec![
                Span::styled(format!("{key:<13}"), ui.colors.dim),
                Span::raw(what),
            ])
        })
        .collect();
    let letters = [
        (Span::styled("C", ui.colors.dim), "client only"),
        (Span::styled("S", ui.colors.dim), "server only"),
    ];
    let drawn = LEGEND
        .into_iter()
        .map(|(icon, what)| (icon, icons.icon(icon), what))
        .filter(|(_, drawn, what)| !drawn.is_empty() && drawn != what)
        .map(|(icon, drawn, what)| (Span::styled(drawn, tinted(ui, icon)), what));
    let marks: Vec<(Span, &str)> = drawn.chain(letters).collect();
    let widest = marks.iter().map(|(mark, _)| mark.width()).max();
    let column = widest.map_or(0, |widest| widest + 1).max(6);
    let legend: Vec<Vec<Span>> = marks
        .into_iter()
        .map(|(mark, what)| {
            let gap = " ".repeat(column - mark.width());

            vec![mark, Span::raw(gap), Span::raw(what)]
        })
        .collect();

    if !two_columns {
        let mut lines = keys;
        lines.push(Line::default());
        lines.extend(legend.into_iter().map(Line::from));
        return lines;
    }
    let rows = keys.len().max(legend.len());
    let mut keys = keys.into_iter();
    let mut legend = legend.into_iter();

    (0..rows)
        .map(|_| {
            let mut spans = keys.next().map(|line| line.spans).unwrap_or_default();
            let used: usize = spans.iter().map(Span::width).sum();
            spans.push(Span::raw(" ".repeat(40usize.saturating_sub(used))));
            spans.extend(legend.next().unwrap_or_default());

            Line::from(spans)
        })
        .collect()
}
