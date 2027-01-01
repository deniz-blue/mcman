use mcman_ops::convert::pack_file::PackFile;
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
    hits::ClickTarget,
    icons::{Icon, IconSet},
    view::{bold, minecraft_mark, tinted},
};

struct ShownCrumb {
    icons: Vec<Icon>,
    label: String,
    go: Go,
}

impl ShownCrumb {
    fn width(&self, set: IconSet) -> usize {
        let icons: usize = self
            .icons
            .iter()
            .map(|icon| set.icon(*icon).width() + 1)
            .sum();

        icons + self.label.width()
    }

    fn line(self, app: &App, style: Style) -> Line<'static> {
        let mut spans: Vec<Span> = self
            .icons
            .into_iter()
            .flat_map(|icon| {
                let drawn = Span::styled(
                    app.ui.icons().icon(icon),
                    tinted(&app.ui, icon).patch(style),
                );

                [drawn, Span::styled(" ", style)]
            })
            .collect();
        spans.push(Span::styled(self.label, style));

        Line::from(spans)
    }
}

fn shown(app: &App, crumb: Crumb) -> ShownCrumb {
    let is_a_plain_folder =
        app.ui.icons() == IconSet::Plain && crumb.icons.first() == Some(&Icon::FolderOpen);
    let label = if is_a_plain_folder {
        format!("{}/", crumb.label)
    } else {
        crumb.label
    };
    let icons = if app.ui.icons().has_pictures() {
        crumb.icons
    } else {
        Vec::new()
    };

    ShownCrumb {
        icons,
        label,
        go: crumb.go,
    }
}

fn made_for(app: &App) -> Vec<Span<'static>> {
    let shows_platforms_as_rows =
        app.shows_the_tree() && matches!(app.pack.file, PackFile::Manifest(_));
    if shows_platforms_as_rows {
        return Vec::new();
    }
    let header = app.header_here();
    let minecraft = header.minecraft().map(str::to_owned);
    let platforms = Some(header.platform_names().join(", ")).filter(|names| !names.is_empty());
    let between = match app.ui.icons() {
        IconSet::Plain => " - ",
        _ => " · ",
    };
    let mut spans = Vec::new();
    if let Some(minecraft) = minecraft {
        spans.extend(minecraft_mark(&app.ui));
        spans.push(Span::raw(minecraft));
    }
    if let Some(platforms) = platforms {
        let gap = if spans.is_empty() { "" } else { between };
        spans.push(Span::styled(format!("{gap}{platforms}"), app.ui.colors.dim));
    }

    spans
}

fn right_side(app: &App, with_platform: bool) -> Line<'static> {
    let icons = app.ui.icons();
    let mut spans = Vec::new();
    if with_platform {
        spans.extend(made_for(app));
    }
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

fn width_of(crumbs: &[ShownCrumb], set: IconSet, between: usize) -> usize {
    let text: usize = crumbs.iter().map(|crumb| crumb.width(set)).sum();

    1 + text + between * crumbs.len().saturating_sub(1)
}

const GAP: &str = "…";

fn drop_the_middle(crumbs: &mut Vec<ShownCrumb>, set: IconSet, between: usize, room: usize) {
    while width_of(crumbs, set, between) > room {
        let destination = crumbs.iter().rposition(|crumb| crumb.go == Go::Destination);
        let droppable = (1..crumbs.len().saturating_sub(1))
            .find(|index| Some(*index) != destination && crumbs[*index].label != GAP);
        let Some(index) = droppable else {
            break;
        };
        if crumbs[index - 1].label == GAP {
            crumbs.remove(index);
        } else {
            crumbs[index].label = GAP.to_owned();
            crumbs[index].icons.clear();
        }
    }
}

struct TitleBar {
    crumbs: Vec<ShownCrumb>,
    version: String,
    right: Line<'static>,
}

impl TitleBar {
    fn fitting(app: &App, width: u16) -> Self {
        let between = separator(app).width();
        let mut crumbs: Vec<ShownCrumb> = app
            .crumbs()
            .into_iter()
            .map(|crumb| shown(app, crumb))
            .collect();
        let mut right = right_side(app, true);
        let room = |right: &Line| usize::from(width).saturating_sub(right.width() + 1);
        let mut version = app
            .pack
            .top
            .version
            .as_ref()
            .filter(|_| app.shows_the_tree())
            .map(|version| format!(" {version}"))
            .unwrap_or_default();

        let set = app.ui.icons();
        drop_the_middle(&mut crumbs, set, between, room(&right));
        let is_tight = width_of(&crumbs, set, between) > room(&right);
        if is_tight && crumbs.len() > 1 && set.has_pictures() {
            crumbs[0].icons.clear();
            crumbs[0].label = set.icon(Icon::Pack).trim_end().to_owned();
        }
        if width_of(&crumbs, set, between) + version.width() > room(&right) {
            right = right_side(app, false);
        }
        if width_of(&crumbs, set, between) + version.width() > room(&right) {
            version.clear();
        }

        Self {
            crumbs,
            version,
            right,
        }
    }
}

fn separator(app: &App) -> String {
    format!(" {} ", app.ui.icons().icon(Icon::Next))
}

fn draw_crumbs(frame: &mut Frame, area: Rect, app: &mut App, crumbs: Vec<ShownCrumb>) -> u16 {
    let separator = separator(app);
    let between = separator.width();
    let set = app.ui.icons();
    let count = crumbs.len();
    let mut x = area.x + 1;

    for (index, crumb) in crumbs.into_iter().enumerate() {
        if index > 0 {
            let place = Rect::new(x, area.y, between as u16, 1).intersection(area);
            frame.render_widget(Span::styled(separator.clone(), app.ui.colors.dim), place);
            x += between as u16;
        }
        let width = crumb.width(set) as u16;
        let place = Rect::new(x, area.y, width, 1).intersection(area);
        let hovered = !app.shows_the_tree()
            && app
                .ui
                .mouse
                .at
                .is_some_and(|pointer| place.contains(pointer));
        let style = match (index + 1 == count, hovered) {
            (_, true) => app.ui.colors.hover,
            (true, _) => bold(),
            _ => Style::new(),
        };
        if !app.shows_the_tree() {
            app.ui
                .drawn
                .hits
                .add(place, ClickTarget::Crumb(crumb.go.clone()));
        }
        frame.render_widget(crumb.line(app, style), place);
        x += width;
    }

    x
}

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App) {
    let TitleBar {
        crumbs,
        version,
        right,
    } = TitleBar::fitting(app, area.width);
    let mut x = draw_crumbs(frame, area, app, crumbs);

    let width = version.width() as u16;
    let place = Rect::new(x, area.y, width, 1).intersection(area);
    frame.render_widget(Span::raw(version), place);
    x += width;
    if app.shows_the_tree() {
        app.ui.drawn.hits.add(area, ClickTarget::Row(0));
    }

    let width = right.width() as u16;
    if x + width <= area.right() {
        let place = Rect::new(area.right() - width, area.y, width, 1);
        frame.render_widget(right, place);
    }

    let is_hovered = app
        .ui
        .mouse
        .at
        .is_some_and(|pointer| area.contains(pointer));
    if app.is_title_selected() {
        frame.buffer_mut().set_style(area, app.ui.colors.selected);
    } else if app.shows_the_tree() && is_hovered {
        frame.buffer_mut().set_style(area, app.ui.colors.hover);
    }
}
