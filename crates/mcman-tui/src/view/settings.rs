use mcman_editing::source_kind::SourceKind;
use ratatui::{layout::Rect, text::Span, Frame};

use crate::{
    app::{settings_groups, App, Page},
    icons::{Icon, IconSet},
    settings::Setting,
    view::{
        bold,
        list::{self, blank, ListItem},
        results::source_icon,
    },
};

const WIDEST: u16 = 64;

fn narrowed(area: Rect) -> Rect {
    Rect {
        width: area.width.min(WIDEST),
        ..area
    }
}

fn icons_in(icons: IconSet) -> String {
    let parts = [
        icons.before(Icon::FolderOpen, "mods/"),
        icons.icon(Icon::Box).to_owned(),
        icons.icon(Icon::CurseForge).to_owned(),
        icons.icon(Icon::Git).to_owned(),
        icons.icon(Icon::Newer).to_owned(),
    ];
    let parts: Vec<String> = parts.into_iter().filter(|part| !part.is_empty()).collect();

    parts.join(" ")
}

fn example(app: &App, setting: Setting) -> String {
    let icons = app.icons();
    let chosen = setting.chosen(&app.settings, app.icons());
    let then = icons.icon(Icon::Next);

    match (setting, chosen) {
        (Setting::Icons, _) => icons_in(icons),
        (Setting::Versions, 0) => "6.0.10".to_owned(),
        (Setting::Versions, _) => "tu1NUnTE".to_owned(),
        (Setting::Sort, 0) => "sodium, create, iris".to_owned(),
        (Setting::Sort, _) => "create, iris, sodium".to_owned(),
        (Setting::AddFrom, choice) => {
            let source = SourceKind::ALL[choice];
            let source = if icons.has_pictures() {
                icons.before(source_icon(source), source.name())
            } else {
                source.name().to_owned()
            };

            format!("a {then} {source}")
        }
        (Setting::Saving, 0) => format!("ctrl+s {then} changes {then} {}", icons.icon(Icon::Save)),
        (Setting::Saving, _) => format!("ctrl+s {then} {}", icons.icon(Icon::Save)),
        (Setting::Mouse, 0) => "click, wheel".to_owned(),
        (Setting::Mouse, _) => "keys only".to_owned(),
        (Setting::Images, 0) if app.pictures.are_shown() => "icons, galleries".to_owned(),
        (Setting::Images, 0) => String::new(),
        (Setting::Images, _) => "names only".to_owned(),
    }
}

pub fn draw(frame: &mut Frame, body: Rect, app: &mut App) {
    let Page::Settings { selected } = *app.page() else {
        return;
    };
    let mut items = Vec::new();
    let mut index = 0;

    for (heading, settings) in settings_groups() {
        if !items.is_empty() {
            items.push(blank());
        }
        items.push(ListItem::text(Span::styled(heading, bold())));
        for &setting in settings {
            let value = setting.choices()[setting.chosen(&app.settings, app.icons())];
            let mark = setting.opens_a_page().then_some(Icon::Next);
            let item = ListItem::choice(index, format!("  {}", setting.label()))
                .with_field(value, mark)
                .with_below(Span::styled(example(app, setting), app.colors.dim), 2);
            items.push(item);
            index += 1;
        }
    }

    list::draw(
        frame,
        narrowed(body),
        app,
        items,
        list::At::Selected(selected),
    );
}

pub fn choice(frame: &mut Frame, body: Rect, app: &mut App) {
    let Page::Choice { setting, selected } = *app.page() else {
        return;
    };
    let icons = app.icons();
    let chosen = setting.chosen(&app.settings, app.icons());
    let items = app
        .offered_choices(setting)
        .into_iter()
        .enumerate()
        .map(|(index, name)| {
            let name = match setting {
                Setting::AddFrom if icons.has_pictures() => {
                    icons.before(source_icon(SourceKind::ALL[index]), name)
                }
                _ => name.to_owned(),
            };
            let mut item = ListItem::choice(index, name);
            if index == chosen {
                let mark = Span::styled(icons.icon(Icon::Chosen), app.colors.accent);
                item = item.with_value(mark);
            }
            if setting == Setting::Icons {
                let sample = icons_in(IconSet::ALL[index]);
                item = item.with_below(Span::styled(sample, app.colors.dim), 2);
            }

            item
        })
        .collect();

    list::draw(
        frame,
        narrowed(body),
        app,
        items,
        list::At::Selected(selected),
    );
}
