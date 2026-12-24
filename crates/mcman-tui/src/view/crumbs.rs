use mcman_ops::editing::PackFile;
use ratatui::{
    layout::Rect,
    style::Style,
    text::{Line, Span},
    Frame,
};
use unicode_width::UnicodeWidthStr;

use crate::{
    app::{
        crumbs::{Crumb, Go},
        App,
    },
    hits::Target,
    icons::{Icon, IconSet},
    view::{bold, tinted},
};

struct Shown {
    mark: Option<Icon>,
    text: String,
    go: Go,
}

fn shown(app: &App, crumb: Crumb) -> Shown {
    let icons = app.icons();
    let mark = crumb.icon.filter(|_| icons.has_pictures());
    let text = match (crumb.icon, icons) {
        (Some(Icon::FolderOpen), IconSet::Plain) => format!("{}/", crumb.label),
        (Some(icon), _) if icons.has_pictures() => icons.before(icon, &crumb.label),
        _ => crumb.label,
    };

    Shown {
        mark,
        text,
        go: crumb.go,
    }
}

fn made_for(app: &App) -> String {
    let shows_platforms_as_rows = app.is_on_tree() && matches!(app.file, PackFile::Manifest(_));
    if shows_platforms_as_rows {
        return app
            .minecraft_in_the_title()
            .and_then(|minecraft| minecraft.version.clone())
            .unwrap_or_default();
    }
    let header = app.header_here();
    let platforms = header.platform_names().join(", ");
    let made_for: Vec<&str> = header
        .minecraft
        .iter()
        .chain(Some(&platforms).filter(|names| !names.is_empty()))
        .map(String::as_str)
        .collect();
    let between = match app.icons() {
        IconSet::Plain => " - ",
        _ => " · ",
    };

    made_for.join(between)
}

fn right_side(app: &App, with_platform: bool) -> Line<'static> {
    let icons = app.icons();
    let mut spans = Vec::new();
    let made_for = Some(with_platform)
        .filter(|wanted| *wanted)
        .map(|_| made_for(app))
        .filter(|made_for| !made_for.is_empty());

    spans.extend(made_for.map(|made_for| Span::styled(made_for, app.colors.dim)));
    if app.is_unsaved() {
        let gap = if spans.is_empty() { "" } else { "  " };
        let unsaved = icons.icon(Icon::Unsaved);
        spans.push(Span::styled(format!("{gap}{unsaved}"), bold()));
    }
    if !spans.is_empty() {
        spans.push(Span::raw(" "));
    }

    Line::from(spans)
}

fn width_of(crumbs: &[Shown], between: usize) -> usize {
    let text: usize = crumbs.iter().map(|crumb| crumb.text.width()).sum();

    1 + text + between * crumbs.len().saturating_sub(1)
}

const GAP: &str = "…";

fn drop_the_middle(crumbs: &mut Vec<Shown>, between: usize, room: usize) {
    while width_of(crumbs, between) > room {
        let destination = crumbs.iter().rposition(|crumb| crumb.go == Go::Destination);
        let droppable = (1..crumbs.len().saturating_sub(1))
            .find(|index| Some(*index) != destination && crumbs[*index].text != GAP);
        let Some(index) = droppable else {
            break;
        };
        match crumbs[index - 1].text == GAP {
            true => {
                crumbs.remove(index);
            }
            false => {
                crumbs[index].text = GAP.to_owned();
                crumbs[index].mark = None;
            }
        }
    }
}

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App) {
    let separator = format!(" {} ", app.icons().icon(Icon::Next));
    let between = separator.width();
    let mut crumbs: Vec<Shown> = app
        .crumbs()
        .into_iter()
        .map(|crumb| shown(app, crumb))
        .collect();
    let mut right = right_side(app, true);
    let room = |right: &Line| usize::from(area.width).saturating_sub(right.width() + 1);
    let mut version = app
        .top
        .version
        .as_ref()
        .filter(|_| app.is_on_tree())
        .map(|version| format!(" {version}"))
        .unwrap_or_default();

    drop_the_middle(&mut crumbs, between, room(&right));
    let is_tight = width_of(&crumbs, between) > room(&right);
    if is_tight && crumbs.len() > 1 && app.icons().has_pictures() {
        crumbs[0].text = app.icons().icon(Icon::Pack).trim_end().to_owned();
    }
    if width_of(&crumbs, between) + version.width() > room(&right) {
        right = right_side(app, false);
    }
    if width_of(&crumbs, between) + version.width() > room(&right) {
        version.clear();
    }

    let count = crumbs.len();
    let mut x = area.x + 1;

    for (index, crumb) in crumbs.into_iter().enumerate() {
        if index > 0 {
            let place = Rect::new(x, area.y, between as u16, 1).intersection(area);
            frame.render_widget(Span::styled(separator.clone(), app.colors.dim), place);
            x += between as u16;
        }
        let width = crumb.text.width() as u16;
        let place = Rect::new(x, area.y, width, 1).intersection(area);
        let hovered =
            !app.is_on_tree() && app.pointer.is_some_and(|pointer| place.contains(pointer));
        let style = match (index + 1 == count, hovered) {
            (_, true) => app.colors.hover,
            (true, _) => bold(),
            _ => Style::new(),
        };
        if !app.is_on_tree() {
            app.hits.add(place, Target::Crumb(crumb.go));
        }
        let drawn = crumb.mark.map(|icon| (icon, app.icons().icon(icon)));
        let line = match drawn.and_then(|(icon, drawn)| {
            let rest = crumb.text.strip_prefix(drawn)?;

            Some((icon, drawn, rest))
        }) {
            Some((icon, drawn, rest)) => Line::from(vec![
                Span::styled(drawn, tinted(app, icon).patch(style)),
                Span::styled(rest.to_owned(), style),
            ]),
            None => Line::styled(crumb.text, style),
        };
        frame.render_widget(line, place);
        x += width;
    }

    let width = version.width() as u16;
    let place = Rect::new(x, area.y, width, 1).intersection(area);
    frame.render_widget(Span::styled(version, app.colors.dim), place);
    x += width;
    if app.is_on_tree() {
        app.hits.add(area, Target::Row(0));
    }

    let width = right.width() as u16;
    if x + width <= area.right() {
        let place = Rect::new(area.right() - width, area.y, width, 1);
        frame.render_widget(right, place);
    }

    let is_hovered = app.pointer.is_some_and(|pointer| area.contains(pointer));
    if app.is_title_selected() {
        frame.buffer_mut().set_style(area, app.colors.selected);
    } else if app.is_on_tree() && is_hovered {
        frame.buffer_mut().set_style(area, app.colors.hover);
    }
}
