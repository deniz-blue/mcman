use mcman_editing::project_page::PageLink;
use ratatui::{
    layout::Rect,
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
    Frame,
};
use unicode_width::UnicodeWidthStr;
use url::Url;

use crate::{
    app::{App, ProjectFocus},
    hits::ClickTarget,
    icons::Icon,
    view::column,
};

const GAP: u16 = 2;

fn icon_of(url: &str) -> Icon {
    let host = Url::parse(url).ok().and_then(|url| {
        let host = url.host_str()?;

        Some(host.trim_start_matches("www.").to_owned())
    });

    match host.as_deref() {
        Some("github.com") => Icon::GitHub,
        Some("modrinth.com") => Icon::Modrinth,
        Some("curseforge.com") => Icon::CurseForge,
        Some("hangar.papermc.io") => Icon::Hangar,
        Some("spigotmc.org") => Icon::Spigot,
        _ => Icon::Url,
    }
}

fn named(app: &App, link: &PageLink) -> String {
    let icons = app.ui.icons();

    if icons.has_pictures() {
        icons.before(icon_of(&link.url), &link.label)
    } else {
        link.label.clone()
    }
}

fn address(link: &PageLink) -> &str {
    let url = link.url.as_str();
    let unprefixed = url.strip_prefix("https://").unwrap_or(url);

    unprefixed.trim_end_matches('/')
}

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App) {
    let Some(view) = app.project() else {
        return;
    };
    let Some(page) = view.loaded() else {
        return;
    };
    let selected = view.link;
    let is_focused = app.project_focus(view) == ProjectFocus::Body;
    let rows: Vec<(String, String, String)> = page
        .links
        .iter()
        .map(|link| (named(app, link), address(link).to_owned(), link.url.clone()))
        .collect();
    let names = rows.iter().map(|(name, ..)| name.width()).max();
    let names = names.unwrap_or(0) as u16 + GAP;
    let address_width = area.width.saturating_sub(names + 1).max(1);
    let heights: Vec<u16> = rows
        .iter()
        .map(|(_, address, _)| {
            let text = Paragraph::new(address.as_str()).wrap(Wrap { trim: true });

            text.line_count(address_width) as u16
        })
        .collect();
    let places = column::places(area, &heights, selected);

    for (index, ((name, address, url), row)) in rows.into_iter().zip(places).enumerate() {
        let Some(row) = row else {
            continue;
        };
        let hovered = app.ui.mouse.at.is_some_and(|pointer| row.contains(pointer));
        match (index == selected, hovered) {
            (true, _) if is_focused => frame.buffer_mut().set_style(row, app.ui.colors.selected),
            (_, true) => frame.buffer_mut().set_style(row, app.ui.colors.hover),
            _ => {}
        }
        app.ui.drawn.hits.add(row, ClickTarget::Link(url));
        let name_place = Rect {
            x: row.x + 1,
            width: names,
            height: 1,
            ..row
        }
        .intersection(row);
        frame.render_widget(Line::from(Span::raw(name)), name_place);
        let address_place = Rect {
            x: row.x + 1 + names,
            width: address_width,
            ..row
        }
        .intersection(row);
        let written = Paragraph::new(Span::styled(address, app.ui.colors.accent));
        frame.render_widget(written.wrap(Wrap { trim: true }), address_place);
    }
}
