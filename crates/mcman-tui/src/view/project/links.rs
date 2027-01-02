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
    view::{
        scrolled_rows::{ScrolledRows, Visible},
        wrapped_rows,
    },
};

const GAP: u16 = 2;

struct LinkRow {
    name: String,
    address: String,
    url: String,
}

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
    let rows: Vec<LinkRow> = page
        .project
        .links
        .iter()
        .map(|link| LinkRow {
            name: named(app, link),
            address: address(link).to_owned(),
            url: link.url.clone(),
        })
        .collect();
    let names = rows.iter().map(|row| row.name.width()).max();
    let names = names.unwrap_or(0) as u16 + GAP;
    let address_width = area.width.saturating_sub(names + 1).max(1);
    let heights = rows.iter().map(|row| {
        let text = Paragraph::new(row.address.as_str()).wrap(Wrap { trim: true });

        wrapped_rows(&text, address_width)
    });
    let scrolled = ScrolledRows::stacked(area, heights).showing_row(selected);

    for (index, row) in rows.into_iter().enumerate() {
        let Some(Visible { place, .. }) = scrolled.visible_row(index) else {
            continue;
        };
        if let Some(highlight) = app.ui.highlight_of(place, index == selected && is_focused) {
            frame.buffer_mut().set_style(place, highlight);
        }
        app.ui.drawn.hits.add(place, ClickTarget::Link(row.url));
        let name_place = Rect {
            x: place.x + 1,
            width: names,
            height: 1,
            ..place
        }
        .intersection(place);
        frame.render_widget(Line::from(Span::raw(row.name)), name_place);
        let address_place = Rect {
            x: place.x + 1 + names,
            width: address_width,
            ..place
        }
        .intersection(place);
        let written = Paragraph::new(Span::styled(row.address, app.ui.colors.accent));
        frame.render_widget(written.wrap(Wrap { trim: true }), address_place);
    }
}
