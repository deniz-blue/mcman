use mcman_edit::{Entry, Folder, OnDisk, Row, Setting};
use mcman_model::addons::AddonKind;
use mcman_types::Side;
use ratatui::{
    style::Style,
    text::{Line, Span},
};
use unicode_width::UnicodeWidthStr;

use crate::{
    app::{disk_path, readable_size, App},
    art::Drawing,
    icons::Icon,
    pictures::PictureKey,
    rows,
    settings::VersionStyle,
    view::{after_icon, tinted},
};

pub(super) struct Cells {
    pub name: Line<'static>,
    pub fold: Option<(u16, u16)>,
    pub is_copied: bool,
    pub version: Line<'static>,
    pub newer: &'static str,
    pub settings: Line<'static>,
    pub source: String,
    pub keeps_source_when_narrow: bool,
    pub art: Option<(u16, RowArt)>,
    pub typed_at: Option<u16>,
}

const ROOM_WITHOUT_A_FORMAT: &str = "   ";

const ROOM_AFTER_A_NAME: &str = "   ";

pub(super) enum RowArt {
    OfTheMod(PictureKey),
    OfTheFile(Drawing),
}

fn drawn_for_the_file(app: &App, entry: &Entry) -> Option<RowArt> {
    let is_file = matches!(entry.row, Row::OnDisk(OnDisk::File { .. }))
        || entry.addon_kind() == Some(AddonKind::File);
    let is_drawn = app.icon_painter().is_some() && is_file;

    is_drawn.then(|| RowArt::OfTheFile(Drawing::of_file(&entry.name)))
}

fn icon_of_the_mod(app: &App, entry: &Entry) -> Option<PictureKey> {
    let is_shown = app.icon_painter().is_some() && app.pictures.are_shown();
    let url = app
        .description(entry)
        .filter(|_| is_shown)?
        .icon
        .as_deref()?;

    Some(PictureKey::beside_a_name(url.to_owned()))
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

fn folder_icon(is_open: bool) -> Icon {
    if is_open {
        Icon::FolderOpen
    } else {
        Icon::FolderClosed
    }
}

fn as_folder(name: &str) -> String {
    format!("{}/", name.trim_end_matches('/'))
}

fn as_written_path(name: &str) -> String {
    let is_marked = ["./", "../", "/", "~/"]
        .iter()
        .any(|start| name.starts_with(start));

    if is_marked {
        name.to_owned()
    } else {
        format!("./{name}")
    }
}

pub(crate) fn contents_of(folder: &str) -> String {
    format!("{}/*", as_written_path(folder).trim_end_matches('/'))
}

pub(crate) fn icon_and_name(app: &App, entry: &Entry) -> (Icon, String) {
    let title = app.title(entry);

    match &entry.row {
        Row::Pack { .. } => (Icon::Pack, title),
        Row::Setting(Setting::Platform, _) => (Icon::Platform, title),
        Row::Setting(Setting::Target, _) => (Icon::Target, title),
        Row::Setting(Setting::Meta, _) => {
            let named = entry.field("name").and_then(|field| field.value.as_deref());

            (
                Icon::Meta,
                [Some("meta"), named]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(" "),
            )
        }
        Row::Setting(Setting::Build, _) => (Icon::Build, title),
        Row::Setting(Setting::Execute, _) => (Icon::Run, title),
        Row::Setting(Setting::Select, _) => (Icon::Selected, title),
        Row::Setting(Setting::Unknown(_), _) => (Icon::Unknown, title),
        Row::Setting(Setting::Exclude, _) => (Icon::Remove, title),
        Row::Folder(Folder::Directory, _) => {
            (folder_icon(app.is_open(entry)), as_folder(&entry.name))
        }
        Row::Folder(Folder::Group(_), _) if title.is_empty() => (Icon::Group, "group".to_owned()),
        Row::Folder(Folder::Group(_), _) => (Icon::Group, title),
        Row::Include(..) => (Icon::Include, title),
        Row::Addon(_) if entry.addon().is_none() => (Icon::Box, title),
        Row::Addon(_) if entry.is_copied_folder() => (Icon::Box, contents_of(&entry.name)),
        Row::OnDisk(OnDisk::Folder(_)) => (folder_icon(app.is_open(entry)), as_folder(&title)),
        Row::OnDisk(OnDisk::File { .. }) | Row::File(_) => (file_icon(&entry.name), title),
        Row::Addon(_) if entry.addon_kind() == Some(AddonKind::File) => {
            (Icon::Box, as_written_path(&title))
        }
        Row::Folder(Folder::Package, _) | Row::Addon(_) => (Icon::Box, title),
    }
}

fn target_type(entry: &Entry) -> String {
    entry
        .field("type")
        .and_then(|field| field.value.clone().or_else(|| field.default.clone()))
        .unwrap_or_default()
}

pub(super) fn format_icon(entry: &Entry) -> Option<Icon> {
    let format = if let Row::Include(format, _) = &entry.row {
        format.type_name().to_owned()
    } else if matches!(entry.row, Row::Setting(Setting::Target, _)) {
        target_type(entry)
    } else {
        return None;
    };

    Icon::of_format_named(&format)
}

pub(crate) fn addon_icon(kind: AddonKind, name: &str, is_open: bool) -> Icon {
    match kind {
        AddonKind::Modrinth => Icon::Modrinth,
        AddonKind::CurseForge => Icon::CurseForge,
        AddonKind::Hangar => Icon::Hangar,
        AddonKind::Spigot | AddonKind::BuildTools => Icon::Spigot,
        AddonKind::GitHub => Icon::GitHub,
        AddonKind::Maven => Icon::Maven,
        AddonKind::Jenkins => Icon::Jenkins,
        AddonKind::PaperMc => Icon::PaperMc,
        AddonKind::Fabric => Icon::Fabric,
        AddonKind::NeoForge => Icon::NeoForgePlatform,
        AddonKind::Forge => Icon::ForgePlatform,
        AddonKind::Download => Icon::Url,
        AddonKind::Git => Icon::Git,
        AddonKind::File => file_icon(name),
        AddonKind::Folder => folder_icon(is_open),
    }
}

pub(crate) fn icons_of(app: &App, entry: &Entry) -> impl Iterator<Item = Icon> {
    let (node, _) = icon_and_name(app, entry);

    [Some(node), source_icon(app, entry)].into_iter().flatten()
}

fn source_icon(app: &App, entry: &Entry) -> Option<Icon> {
    match &entry.row {
        Row::Addon(_) if entry.is_copied_folder() => Some(folder_icon(app.is_open(entry))),
        Row::Setting(Setting::Platform, _) => Icon::of_platform_named(&entry.name),
        Row::Addon(_) => Some(addon_icon(
            entry.addon_kind()?,
            &entry.name,
            app.is_open(entry),
        )),
        Row::Pack { .. }
        | Row::Folder(..)
        | Row::Setting(..)
        | Row::Include(..)
        | Row::File(_)
        | Row::OnDisk(_) => format_icon(entry),
    }
}

pub(super) fn source_value(app: &App, kind: AddonKind, name: &str, is_open: bool) -> Line<'static> {
    let written = kind.source_name();

    if app.icons().has_pictures() {
        Line::from(after_icon(app, addon_icon(kind, name, is_open), written))
    } else {
        Line::raw(written)
    }
}

fn source_word(entry: &Entry) -> Option<&'static str> {
    if entry.is_copied_folder() {
        return Some("folder");
    }

    entry.addon_row()?.listing.kind().map(AddonKind::type_name)
}

struct Name {
    line: Line<'static>,
    fold: Option<(u16, u16)>,
    icon_at: u16,
    source_at: u16,
}

pub(super) fn side_letter(app: &App, entry: &Entry) -> Option<Span<'static>> {
    let letter = match entry.side? {
        Side::Client => " C",
        Side::Server => " S",
        Side::Both => return None,
    };

    Some(Span::styled(letter, app.colors.dim))
}

fn name(app: &App, row: &rows::EntryRow, filtering: bool, has_formats: bool) -> Name {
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
    let is_being_named = app.naming().is_some_and(|naming| naming.id == entry.id);
    let holds = entry.holds_entries() && !is_being_named;
    let arrow = if !holds {
        " "
    } else if app.folded.contains(&entry.id) && !filtering {
        icons.icon(Icon::Closed)
    } else {
        icons.icon(Icon::Opened)
    };
    let before_arrow: usize = spans.iter().map(Span::width).sum();
    spans.push(Span::raw(format!("{arrow} ")));

    let (icon, label) = icon_and_name(app, entry);
    let (icon, label) = if !is_being_named {
        (icon, label)
    } else if matches!(entry.row, Row::Folder(Folder::Directory, _)) {
        (Icon::FolderClosed, String::new())
    } else {
        (icon, String::new())
    };
    let style = match row.copied_at_depth {
        Some(_) => app.colors.from_disk,
        None => Style::new(),
    };
    let fold = holds.then(|| {
        let width = 2 + icons.icon(icon).width();

        (before_arrow as u16, width as u16)
    });
    let icon_at = before_arrow as u16 + 2;
    let label = Span::styled(label.trim_end().to_owned(), style);
    let source_at = push_title(&mut spans, app, entry, (icon, label), has_formats);

    Name {
        line: Line::from(spans),
        fold,
        icon_at,
        source_at,
    }
}

fn push_title(
    spans: &mut Vec<Span<'static>>,
    app: &App,
    entry: &Entry,
    (icon, label): (Icon, Span<'static>),
    has_formats: bool,
) -> u16 {
    let icons = app.icons();
    let is_plain_disk_folder =
        !icons.has_pictures() && matches!(entry.row, Row::OnDisk(OnDisk::Folder(_)));
    let kind = if is_plain_disk_folder {
        ""
    } else {
        icons.icon(icon)
    };
    if !kind.is_empty() {
        spans.push(Span::styled(kind, tinted(app, icon)));
        spans.push(Span::raw(" "));
    }
    let source_at = spans.iter().map(Span::width).sum::<usize>() as u16;
    let source = if icons.has_pictures() {
        source_icon(app, entry).map(|source| (icons.icon(source), tinted(app, source)))
    } else {
        source_word(entry).map(|word| (word, Style::new()))
    };
    if let Some((mark, tint)) = source {
        spans.push(Span::styled(mark, tint));
        spans.push(Span::raw(" "));
    } else {
        let might_have_a_format = matches!(
            entry.row,
            Row::Include(..) | Row::Setting(Setting::Target, _)
        );
        if icons.has_pictures() && has_formats && might_have_a_format {
            spans.push(Span::raw(ROOM_WITHOUT_A_FORMAT));
        }
    }
    spans.push(label);

    source_at
}

fn art_beside(
    app: &App,
    entry: &Entry,
    name: &mut Line<'static>,
    (icon_at, source_at): (u16, u16),
) -> Option<(u16, RowArt)> {
    let has_a_source_column = source_icon(app, entry).is_some();
    let mut art = drawn_for_the_file(app, entry).map(|art| {
        if has_a_source_column {
            (source_at, art)
        } else {
            (icon_at, art)
        }
    });
    if let Some(icon) = icon_of_the_mod(app, entry) {
        art = Some((name.width() as u16 + 1, RowArt::OfTheMod(icon)));
        name.push_span(Span::raw(ROOM_AFTER_A_NAME));
    }
    name.spans.extend(side_letter(app, entry));

    art
}

pub(super) const BEFORE_A_VERSION: u16 = 2;
const LEAST_ROOM_FOR_A_NAME: usize = 12;

pub(super) struct ListedRow {
    pub lines: Vec<Line<'static>>,
    pub indent: u16,
    pub version: Line<'static>,
    pub art: Option<ListedArt>,
}

pub(super) struct ListedArt {
    pub column: u16,
    pub line: u16,
    pub art: RowArt,
}

pub(super) fn listed(app: &App, entries: &[&Entry], width: u16) -> Vec<ListedRow> {
    let has_formats = entries.iter().any(|entry| format_icon(entry).is_some());

    entries
        .iter()
        .map(|entry| {
            let (icon, label) = icon_and_name(app, entry);
            let mut spans = Vec::new();
            let title = (icon, Span::raw(label.trim_end().to_owned()));
            let source_at = push_title(&mut spans, app, entry, title, has_formats);
            let label = spans.pop().unwrap_or_default();
            let before = Line::from(spans);
            let mut after = Line::default();
            let art = art_beside(app, entry, &mut after, (0, source_at));
            let taken = before.width() + after.width();
            let mut version = version(app, entry);
            if app.newer(entry).is_some() {
                let newer = app.icons().icon(Icon::Newer);
                version.push_span(Span::styled(format!(" {newer}"), app.colors.accent));
            }
            let across = usize::from(width).saturating_sub(taken);
            let beside_the_version =
                across.saturating_sub(version.width() + usize::from(BEFORE_A_VERSION));
            let room = if version.width() > 0 && beside_the_version >= LEAST_ROOM_FOR_A_NAME {
                beside_the_version
            } else {
                across.max(1)
            };
            let mut lines: Vec<Line> = textwrap::wrap(&label.content, room)
                .into_iter()
                .enumerate()
                .map(|(index, part)| {
                    let mut line = match index {
                        0 => before.clone(),
                        _ => Line::raw(" ".repeat(before.width())),
                    };
                    line.push_span(Span::styled(part.into_owned(), label.style));
                    line
                })
                .collect();
            let last = lines.len().saturating_sub(1);
            let art = art.map(|(column, art)| {
                let (column, line) = match art {
                    RowArt::OfTheMod(_) => {
                        let end = lines.get(last).map_or(0, Line::width) as u16;
                        (end + column, last as u16)
                    }
                    RowArt::OfTheFile(_) => (column, 0),
                };
                ListedArt { column, line, art }
            });
            if let Some(line) = lines.get_mut(last) {
                line.spans.extend(after.spans);
            }

            ListedRow {
                lines,
                indent: before.width() as u16,
                version,
                art,
            }
        })
        .collect()
}

fn count_as_child(child: &Entry) -> usize {
    match &child.row {
        Row::Addon(_) | Row::Include(..) | Row::File(_) | Row::OnDisk(OnDisk::File { .. }) => 1,
        Row::Pack { .. } | Row::Folder(..) | Row::Setting(..) | Row::OnDisk(OnDisk::Folder(_)) => {
            count(child)
        }
    }
}

fn count(entry: &Entry) -> usize {
    entry.children.iter().map(count_as_child).sum()
}

fn missing(app: &App, path: Option<std::path::PathBuf>) -> Line<'static> {
    let word = if path.is_some_and(|path| path.exists()) {
        "unreadable"
    } else {
        "missing"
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

pub(super) fn version_style(app: &App, entry: &Entry) -> Style {
    if entry.is_pinned() || entry.version().number().is_some() {
        Style::new()
    } else {
        app.colors.dim
    }
}

pub(super) fn known_version(app: &App, entry: &Entry) -> Option<Span<'static>> {
    let info = app.info(entry);
    let looked_up = info.and_then(|info| info.version_number.clone());
    let written = entry.version().number().map(str::to_owned);
    let number = match app.settings.versions {
        VersionStyle::Numbers => looked_up.or(written),
        VersionStyle::AsWritten => written.or(looked_up),
    };
    let latest_matching = || info.and_then(|info| info.latest_matching.clone());

    number
        .map(|number| Span::styled(number, version_style(app, entry)))
        .or_else(|| latest_matching().map(|latest| Span::styled(latest, app.colors.dim)))
}

fn written_or_dim(app: &App, entry: &Entry, field: &str, unwritten: &str) -> Line<'static> {
    match entry.field(field).and_then(|field| field.value.clone()) {
        Some(value) => Line::raw(value),
        None => Line::styled(unwritten.to_owned(), app.colors.dim),
    }
}

fn version(app: &App, entry: &Entry) -> Line<'static> {
    let size = || {
        let size = match entry.on_disk() {
            Some(OnDisk::File {
                size: Some(Ok(size)),
                ..
            }) => readable_size(*size),
            _ => String::new(),
        };

        Line::styled(size, app.colors.dim)
    };

    let written = || Line::raw(entry.version().number().unwrap_or_default().to_owned());

    match &entry.row {
        _ if app.problem_of(entry).is_some() => {
            Line::styled(app.icons().icon(Icon::Error), app.colors.bad)
        }
        Row::Pack { .. } | Row::Setting(Setting::Meta, _) => written(),
        _ if entry.is_disabled() => Line::styled("disabled", app.colors.dim),
        Row::Setting(Setting::Platform, _) if entry.follows_latest() => {
            Line::styled("latest", app.colors.dim)
        }
        Row::Setting(Setting::Platform, _) => written(),
        Row::Setting(Setting::Target, _) => written_or_dim(app, entry, "path", "./"),
        Row::Setting(Setting::Select, _) => written_or_dim(app, entry, "destination", ""),
        Row::Addon(_) if entry.is_copied_folder() => copied_count(app, entry),
        Row::OnDisk(OnDisk::File { .. }) => size(),
        Row::OnDisk(OnDisk::Folder(path)) => match app.disk.problem_listing(path) {
            Some(_) => missing(app, Some(path.clone())),
            None => Line::default(),
        },
        _ if entry.holds_entries() => {
            if app.folded.contains(&entry.id) {
                Line::styled(count(entry).to_string(), app.colors.dim)
            } else {
                Line::default()
            }
        }
        Row::Addon(_) if entry.addon_kind() == Some(AddonKind::File) => {
            if matches!(
                entry.on_disk(),
                Some(OnDisk::File {
                    size: Some(Err(_)),
                    ..
                })
            ) {
                missing(app, disk_path(entry))
            } else {
                size()
            }
        }
        Row::Folder(..) | Row::Setting(..) | Row::Include(..) | Row::Addon(_) | Row::File(_) => {
            known_version(app, entry)
                .map(Line::from)
                .unwrap_or_default()
        }
    }
}

fn settings(app: &App, entry: &Entry) -> Line<'static> {
    let overwrite = entry.overwrite.map(|yes| {
        let icon = if yes { Icon::Overwrite } else { Icon::Keep };

        Span::raw(app.icons().icon(icon))
    });

    Line::from(overwrite.into_iter().collect::<Vec<_>>())
}

fn source(app: &App, entry: &Entry) -> String {
    let icons = app.icons();
    let written = || match &entry.row {
        Row::Include(format, _) => format.type_name(),
        Row::Pack { .. }
        | Row::Folder(..)
        | Row::Setting(..)
        | Row::Addon(_)
        | Row::File(_)
        | Row::OnDisk(_) => entry.addon_kind().map_or("", AddonKind::type_name),
    };
    let is_beside_the_name = if icons.has_pictures() {
        source_icon(app, entry).is_some()
    } else {
        source_word(entry).is_some()
    };

    match &entry.row {
        _ if is_beside_the_name => String::new(),
        Row::Setting(Setting::Target, _) => target_type(entry),
        Row::File(_) if icons.has_pictures() => String::new(),
        Row::File(_) => "file".to_owned(),
        Row::Pack { .. }
        | Row::Folder(..)
        | Row::Setting(..)
        | Row::Include(..)
        | Row::Addon(_)
        | Row::OnDisk(_) => written().to_owned(),
    }
}

pub(super) fn cells(app: &App, row: &rows::EntryRow, filtering: bool, has_formats: bool) -> Cells {
    let mut name = name(app, row, filtering, has_formats);
    let entry = row.entry;
    if app.naming().is_some_and(|naming| naming.id == entry.id) {
        return Cells {
            typed_at: Some(name.line.width() as u16),
            name: name.line,
            fold: None,
            is_copied: false,
            version: Line::default(),
            newer: "",
            settings: Line::default(),
            source: String::new(),
            keeps_source_when_narrow: false,
            art: None,
        };
    }
    let art = art_beside(app, entry, &mut name.line, (name.icon_at, name.source_at));

    Cells {
        art,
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
        keeps_source_when_narrow: matches!(
            entry.row,
            Row::Setting(Setting::Target, _) | Row::Include(..)
        ),
        typed_at: None,
    }
}
