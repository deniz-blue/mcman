use mcman_types::Side;
use ratatui::{layout::Rect, style::Style, text::Span, Frame};

use crate::{
    app::{settings_rows, App},
    hits::Target,
    icons::{Icon, IconSet},
    settings::Setting,
    view::{bold, tree::side_label, window::window},
};

const WIDTH: u16 = 68;
const LABEL: u16 = 10;

fn preview(icons: IconSet) -> String {
    let folder = icons.before(Icon::FolderOpen, "mods/");
    let parts = [
        folder,
        icons.icon(Icon::Mod).to_owned(),
        icons.icon(Icon::ResourcePack).to_owned(),
        side_label(icons, Side::Both),
        icons.icon(Icon::Newer).to_owned(),
        icons.icon(Icon::Unpinned).to_owned(),
    ];
    let parts: Vec<String> = parts.into_iter().filter(|part| !part.is_empty()).collect();

    parts.join(" ")
}

fn radio(icons: IconSet, is_chosen: bool) -> &'static str {
    match (icons, is_chosen) {
        (IconSet::Plain, true) => "(x)",
        (IconSet::Plain, false) => "( )",
        (_, true) => "●",
        (_, false) => "○",
    }
}

fn put(
    frame: &mut Frame,
    app: &mut App,
    line: Rect,
    x: u16,
    (text, style): (String, Style),
    target: Option<Target>,
) -> u16 {
    let width = Span::raw(text.as_str()).width() as u16;
    let area = Rect::new(x, line.y, width, 1).intersection(line);
    if let Some(target) = target {
        app.hits.add(area, target);
    }
    frame.render_widget(Span::styled(text, style), area);

    x + width
}

pub fn draw(frame: &mut Frame, body: Rect, app: &mut App, selected: usize) {
    let rows = settings_rows();
    let title = app.icons().before(Icon::Settings, "settings");
    let height = rows.len() as u16 + 2;
    let inside = window(frame, app, body, (WIDTH, height), &title);
    let first = (selected + 1).saturating_sub(usize::from(inside.height.max(1)));

    for (at, (setting, choice)) in rows.into_iter().enumerate().skip(first) {
        let y = inside.y + (at - first) as u16;
        if y >= inside.bottom() {
            break;
        }
        let line = Rect {
            y,
            height: 1,
            ..inside
        };
        let hovered = app.pointer.is_some_and(|pointer| line.contains(pointer));
        match (at == selected, hovered) {
            (true, _) => frame.buffer_mut().set_style(line, app.colors.selected),
            (_, true) => frame.buffer_mut().set_style(line, app.colors.hover),
            _ => {}
        }
        if choice.is_none_or(|choice| choice == 0) {
            let label = format!(" {}", setting.label());
            frame.render_widget(Span::styled(label, bold()), line);
        }
        draw_choices(frame, app, line, setting, choice);
    }
}

fn draw_choices(
    frame: &mut Frame,
    app: &mut App,
    line: Rect,
    setting: Setting,
    choice: Option<usize>,
) {
    let icons = app.icons();
    let choices = setting.choices();
    let chosen = setting.chosen(&app.settings);
    let mut x = line.x + LABEL;

    match (setting, choice) {
        (Setting::Icons, Some(which)) => {
            let target = Some(Target::Value(setting, which));
            app.hits.add(line, Target::Value(setting, which));
            let name = format!("{} {:<11}", radio(icons, which == chosen), choices[which]);
            x = put(frame, app, line, x, (name, Style::new()), target.clone());
            let sample = preview(IconSet::ALL[which]);
            put(frame, app, line, x, (sample, Style::new()), target);
        }
        (Setting::AddFrom, _) => {
            let count = choices.len();
            let arrows = match icons {
                IconSet::Plain => ("<", ">"),
                _ => ("‹", "›"),
            };
            let previous = Target::Value(setting, (chosen + count - 1) % count);
            let next = Target::Value(setting, (chosen + 1) % count);
            let text = (format!("{} ", arrows.0), bold());
            x = put(frame, app, line, x, text, Some(previous));
            let value = (choices[chosen].to_owned(), Style::new());
            x = put(frame, app, line, x, value, Some(next.clone()));
            put(
                frame,
                app,
                line,
                x,
                (format!(" {}", arrows.1), bold()),
                Some(next),
            );
        }
        _ => {
            for (which, name) in choices.into_iter().enumerate() {
                let text = format!("{} {name}", radio(icons, which == chosen));
                let style = match which == chosen {
                    true => bold(),
                    false => app.colors.dim,
                };
                let target = Some(Target::Value(setting, which));
                x = put(frame, app, line, x, (text, style), target) + 3;
            }
        }
    }
}
