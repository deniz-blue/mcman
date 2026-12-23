use mcman_edit::{Entry, EntryKind, EntrySource};
use mcman_model::addons::AddonKind;
use mcman_types::Side;
use ratatui::{
    style::Style,
    text::{Line, Span},
};
use unicode_width::UnicodeWidthStr;

use crate::{
    app::{disk_path, App},
    art::Drawing,
    icons::{Icon, IconSet},
    pictures::{Fill, PictureKey},
    rows,
    settings::VersionStyle,
};

pub(super) struct Cells {
    pub name: Line<'static>,
    pub fold: Option<(u16, u16)>,
    pub is_copied: bool,
    pub version: Line<'static>,
    pub newer: &'static str,
    pub settings: Line<'static>,
    pub source: String,
    pub art: Option<(u16, RowArt)>,
}

pub(super) enum RowArt {
    OfTheMod(PictureKey),
    OfTheFile(Drawing),
}

fn art(app: &App, entry: &Entry) -> Option<RowArt> {
    app.icon_painter()?;
    let is_file = match entry.kind {
        EntryKind::File | EntryKind::OnDiskFile => true,
        EntryKind::Addon => entry.addon_kind() == Some(AddonKind::File),
        _ => false,
    };

    if is_file {
        return Some(RowArt::OfTheFile(Drawing::of_file(&entry.name)));
    }
    let url = app.info(entry)?.icon.clone()?;

    Some(RowArt::OfTheMod(PictureKey {
        url,
        columns: 2,
        rows: 1,
        fill: Fill::Grow,
    }))
}

pub(super) fn file_icon(name: &str) -> Icon {
    let extension = name.rsplit_once('.').map(|(_, extension)| extension);

    match extension.unwrap_or_default().to_ascii_lowercase().as_str() {
        "jar" => Icon::Jar,
        "toml" | "json" | "json5" | "cfg" | "conf" | "ini" | "properties" | "yaml" | "yml"
        | "snbt" | "txt" | "mcmeta" => Icon::Config,
        "png" | "jpg" | "jpeg" | "gif" | "webp" => Icon::Image,
        "js" | "zs" | "lua" | "sh" | "py" | "groovy" | "mcfunction" => Icon::Script,
        "zip" | "mrpack" | "gz" | "tar" | "7z" => Icon::Archive,
        _ => Icon::PlainFile,
    }
}

fn kind_icon(app: &App, entry: &Entry) -> Icon {
    use mcman_ops::editing::ProjectKind;

    match app.kind_of(entry) {
        ProjectKind::Mod | ProjectKind::Plugin => Icon::Jar,
        ProjectKind::ResourcePack => Icon::ResourcePack,
        ProjectKind::Shader => Icon::Shader,
        ProjectKind::DataPack => Icon::DataPack,
    }
}

fn folder_icon(app: &App, entry: &Entry) -> Icon {
    match app.is_open(entry) {
        true => Icon::FolderOpen,
        false => Icon::FolderClosed,
    }
}

fn as_folder(name: &str) -> String {
    format!("{}/", name.trim_end_matches('/'))
}

fn as_written_path(name: &str) -> String {
    let is_marked = ["./", "../", "/", "~/"]
        .iter()
        .any(|start| name.starts_with(start));

    match is_marked {
        true => name.to_owned(),
        false => format!("./{name}"),
    }
}

pub(crate) fn contents_of(folder: &str) -> String {
    format!("{}/*", as_written_path(folder).trim_end_matches('/'))
}

fn icon_and_name(app: &App, entry: &Entry) -> (Icon, String) {
    let title = app.title(entry).to_owned();
    if app.is_the_pack(&entry.id) {
        return (Icon::Pack, as_folder(&title));
    }

    match entry.kind {
        EntryKind::Directory => (folder_icon(app, entry), as_folder(&entry.name)),
        EntryKind::Group => (Icon::Group, title),
        EntryKind::Package => (Icon::Package, title),
        EntryKind::Include => (Icon::Include, title),
        EntryKind::CopiedFolder => (Icon::CopiedFolder, contents_of(&entry.name)),
        EntryKind::OnDiskFolder => (folder_icon(app, entry), as_folder(&title)),
        EntryKind::OnDiskFile => (file_icon(&entry.name), title),
        EntryKind::File => (file_icon(&entry.name), title),
        EntryKind::Addon => match entry.addon_kind() {
            Some(AddonKind::File) => (file_icon(&entry.name), as_written_path(&title)),
            Some(AddonKind::PaperMc | AddonKind::FabricLoader | AddonKind::Spigot) => {
                (Icon::ServerJar, title)
            }
            _ => (kind_icon(app, entry), title),
        },
    }
}

struct Name {
    line: Line<'static>,
    fold: Option<(u16, u16)>,
    icon_at: u16,
}

fn name(app: &App, row: &rows::Row, filtering: bool) -> Name {
    let entry = row.entry;
    let icons = app.icons();
    let mark_width = icons.icon(Icon::Marked).width();
    let marked = match (
        app.marks.contains(&entry.id),
        app.held.as_ref() == Some(&entry.id),
    ) {
        (_, true) => icons.icon(Icon::Held).to_owned(),
        (true, _) => icons.icon(Icon::Marked).to_owned(),
        _ => " ".repeat(mark_width),
    };
    let mut spans = vec![Span::styled(marked, app.colors.accent)];

    match row.copied_at_depth {
        Some(at) => {
            let guide = icons.icon(Icon::Guide);
            spans.push(Span::raw("  ".repeat(at)));
            spans.push(Span::styled(format!("{guide} "), app.colors.from_disk));
            spans.push(Span::raw("  ".repeat(row.depth - at - 1)));
        }
        None => spans.push(Span::raw("  ".repeat(row.depth))),
    }
    let holds = entry.kind.holds_entries();
    let arrow = match holds {
        true if app.folded.contains(&entry.id) && !filtering => icons.icon(Icon::Closed),
        true => icons.icon(Icon::Opened),
        false => " ",
    };
    let before_arrow: usize = spans.iter().map(Span::width).sum();
    spans.push(Span::raw(format!("{arrow} ")));

    let (icon, label) = icon_and_name(app, entry);
    let label = icons.before(icon, &label).trim_end().to_owned();
    let fold = holds.then(|| {
        let width = 2 + icons.icon(icon).width();

        (before_arrow as u16, width as u16)
    });
    let style = match row.copied_at_depth {
        Some(_) => app.colors.from_disk,
        None => Style::new(),
    };
    spans.push(Span::styled(label, style));

    Name {
        line: Line::from(spans),
        fold,
        icon_at: before_arrow as u16 + 2,
    }
}

fn count_as_child(child: &Entry) -> usize {
    match child.kind {
        EntryKind::CopiedFolder => 1,
        kind if kind.holds_entries() => count(child),
        _ => 1,
    }
}

fn count(entry: &Entry) -> usize {
    entry.children.iter().map(count_as_child).sum()
}

fn detail<'a>(entry: &'a Entry, wanted: &str) -> Option<&'a str> {
    entry
        .details
        .iter()
        .find(|(label, _)| *label == wanted)
        .map(|(_, value)| value.as_str())
}

fn missing(app: &App, path: Option<std::path::PathBuf>) -> Line<'static> {
    let word = match path.is_some_and(|path| path.exists()) {
        true => "unreadable",
        false => "missing",
    };

    Line::styled(app.icons().before(Icon::Error, word), app.colors.bad)
}

fn copied_count(app: &App, entry: &Entry) -> Line<'static> {
    let path = disk_path(entry);
    let count = path.as_ref().and_then(|path| app.disk.count_of(path));

    match count {
        Some(Ok(files)) => Line::styled(files.to_string(), app.colors.dim),
        Some(Err(_)) => missing(app, path),
        None => Line::default(),
    }
}

pub fn pin_worth_marking(new_entries_are_pinned: bool) -> Icon {
    match new_entries_are_pinned {
        true => Icon::Unpinned,
        false => Icon::Pinned,
    }
}

fn pin_mark(app: &App, entry: &Entry) -> Option<Icon> {
    let mark = pin_worth_marking(app.header.new_entries_are_pinned);
    let applies = match mark {
        Icon::Unpinned => entry.follows_newest,
        _ => entry.pinned,
    };

    applies.then_some(mark)
}

fn version_number(app: &App, entry: &Entry) -> Line<'static> {
    let info = app.info(entry);
    let looked_up = info.and_then(|info| info.version_number.clone());
    let written = entry.version.clone();
    let number = match app.settings.versions {
        VersionStyle::Numbers => looked_up.or(written),
        VersionStyle::AsWritten => written.or(looked_up),
    };
    let mut spans = match number {
        Some(number) => vec![Span::raw(number)],
        None => info
            .and_then(|info| info.newest_matching.clone())
            .map(|newest| Span::styled(newest, app.colors.dim))
            .into_iter()
            .collect(),
    };

    if let Some(mark) = pin_mark(app, entry) {
        let gap = if spans.is_empty() { "" } else { " " };
        spans.push(Span::raw(format!("{gap}{}", app.icons().icon(mark))));
    }

    Line::from(spans)
}

fn version(app: &App, entry: &Entry) -> Line<'static> {
    let size = || {
        Line::styled(
            detail(entry, "size").unwrap_or_default().to_owned(),
            app.colors.dim,
        )
    };

    match entry.kind {
        _ if entry.problem.is_some() => Line::styled(app.icons().icon(Icon::Error), app.colors.bad),
        EntryKind::CopiedFolder => copied_count(app, entry),
        EntryKind::OnDiskFile => size(),
        EntryKind::OnDiskFolder => {
            match disk_path(entry).and_then(|path| app.disk.problem_listing(&path).map(|_| path)) {
                Some(path) => missing(app, Some(path)),
                None => Line::default(),
            }
        }
        kind if kind.holds_entries() => match app.folded.contains(&entry.id) {
            true => {
                let entries = match app.is_the_pack(&entry.id) {
                    true => app.entries.iter().map(count_as_child).sum(),
                    false => count(entry),
                };

                Line::styled(entries.to_string(), app.colors.dim)
            }
            false => Line::default(),
        },
        EntryKind::Addon if entry.addon_kind() == Some(AddonKind::File) => {
            match detail(entry, "problem") {
                Some(_) => missing(app, disk_path(entry)),
                None => size(),
            }
        }
        _ => version_number(app, entry),
    }
}

pub fn side_label(icons: IconSet, side: Side) -> String {
    let (client, server) = (icons.icon(Icon::Client), icons.icon(Icon::Server));

    match (side, icons) {
        (Side::Client, _) => client.to_owned(),
        (Side::Server, _) => server.to_owned(),
        (Side::Both, IconSet::Plain) => "both".to_owned(),
        (Side::Both, _) => format!("{client}{server}"),
    }
}

fn settings(app: &App, entry: &Entry) -> Line<'static> {
    let icons = app.icons();
    let side = |own: Option<Side>| own.map(|side| side_label(icons, side));
    let overwrite = |own: Option<bool>| {
        own.map(|yes| {
            let icon = if yes { Icon::Overwrite } else { Icon::Keep };

            icons.icon(icon).to_owned()
        })
    };
    let pairs = [
        (side(entry.side.own), side(entry.side.inherited)),
        (
            overwrite(entry.overwrite.own),
            overwrite(entry.overwrite.inherited),
        ),
    ];
    let mut spans = Vec::new();

    for (own, inherited) in pairs {
        let span = match (own, inherited) {
            (Some(own), _) => Span::raw(own),
            (None, Some(inherited)) if icons == IconSet::Plain => {
                Span::styled(format!("({inherited})"), app.colors.dim)
            }
            (None, Some(_)) => continue,
            (None, None) => continue,
        };
        if !spans.is_empty() {
            spans.push(Span::raw(" "));
        }
        spans.push(span);
    }

    Line::from(spans)
}

fn source(app: &App, entry: &Entry) -> String {
    let icons = app.icons();
    let drawn = |icon| icons.icon(icon).to_owned();
    let written = || entry.source.map(EntrySource::type_name).unwrap_or_default();
    let logo = || match entry.addon_kind() {
        Some(AddonKind::Modrinth) => Some(Icon::Modrinth),
        Some(AddonKind::CurseForge) => Some(Icon::CurseForge),
        Some(AddonKind::Maven) => Some(Icon::Maven),
        Some(AddonKind::Hangar) => Some(Icon::Hangar),
        _ => None,
    };

    if let (IconSet::Images, Some(logo)) = (icons, logo()) {
        return drawn(logo);
    }

    match entry.kind {
        EntryKind::CopiedFolder => "use folder".to_owned(),
        EntryKind::Addon => match entry.addon_kind() {
            Some(AddonKind::GitHub) => drawn(Icon::GitHub),
            Some(AddonKind::Download) => drawn(Icon::Url),
            Some(AddonKind::File) => "use file".to_owned(),
            _ => written().to_owned(),
        },
        EntryKind::File if icons.has_pictures() => String::new(),
        EntryKind::File => "file".to_owned(),
        _ => written().to_owned(),
    }
}

pub(super) fn cells(app: &App, row: &rows::Row, filtering: bool) -> Cells {
    let name = name(app, row, filtering);
    let entry = row.entry;

    Cells {
        art: art(app, entry).map(|art| (name.icon_at, art)),
        name: name.line,
        fold: name.fold,
        is_copied: row.copied_at_depth.is_some(),
        version: version(app, entry),
        newer: match app.newer(entry) {
            Some(_) => app.icons().icon(Icon::Newer),
            None => "",
        },
        settings: settings(app, entry),
        source: source(app, entry),
    }
}
