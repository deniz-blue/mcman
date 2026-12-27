use mcman_edit::{Entry, EntryKind, EntrySource};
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
    let is_file = matches!(entry.kind, EntryKind::File | EntryKind::OnDiskFile)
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
    match is_open {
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

pub(crate) fn icon_and_name(app: &App, entry: &Entry) -> (Icon, String) {
    let title = app.title(entry);

    match entry.kind {
        EntryKind::Pack => (Icon::Pack, title),
        EntryKind::Platform => (Icon::Platform, title),
        EntryKind::Target => (Icon::Target, title),
        EntryKind::Meta => {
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
        EntryKind::Build => (Icon::Build, title),
        EntryKind::Execute => (Icon::Run, title),
        EntryKind::Select => (Icon::Selected, title),
        EntryKind::Unknown => (Icon::Unknown, title),
        EntryKind::Exclude => (Icon::Remove, title),
        EntryKind::Directory => (folder_icon(app.is_open(entry)), as_folder(&entry.name)),
        EntryKind::Group if title.is_empty() => (Icon::Group, "group".to_owned()),
        EntryKind::Group => (Icon::Group, title),
        EntryKind::Package => (Icon::Box, title),
        EntryKind::Include => (Icon::Include, title),
        EntryKind::CopiedFolder | EntryKind::Addon if entry.is_missing_its_name => {
            (Icon::Box, title)
        }
        EntryKind::CopiedFolder => (Icon::Box, contents_of(&entry.name)),
        EntryKind::OnDiskFolder => (folder_icon(app.is_open(entry)), as_folder(&title)),
        EntryKind::OnDiskFile => (file_icon(&entry.name), title),
        EntryKind::File => (file_icon(&entry.name), title),
        EntryKind::Addon if entry.addon_kind() == Some(AddonKind::File) => {
            (Icon::Box, as_written_path(&title))
        }
        EntryKind::Addon => (Icon::Box, title),
    }
}

fn target_type(entry: &Entry) -> String {
    entry
        .field("type")
        .and_then(|field| field.value.clone().or_else(|| field.default.clone()))
        .unwrap_or_default()
}

pub(super) fn format_icon(entry: &Entry) -> Option<Icon> {
    let format = match (entry.kind, entry.source) {
        (EntryKind::Include, Some(EntrySource::Include(kind))) => kind.type_name().to_owned(),
        (EntryKind::Target, _) => target_type(entry),
        _ => return None,
    };

    Icon::of_format_named(&format)
}

pub(crate) fn addon_icon(kind: AddonKind, name: &str, is_open: bool) -> Icon {
    match kind {
        AddonKind::Modrinth => Icon::Modrinth,
        AddonKind::CurseForge => Icon::CurseForge,
        AddonKind::Hangar => Icon::Hangar,
        AddonKind::Spigot => Icon::Spigot,
        AddonKind::GitHub => Icon::GitHub,
        AddonKind::Maven => Icon::Maven,
        AddonKind::Jenkins => Icon::Jenkins,
        AddonKind::PaperMc => Icon::PaperMc,
        AddonKind::Fabric => Icon::Fabric,
        AddonKind::NeoForge => Icon::NeoForgePlatform,
        AddonKind::Forge => Icon::ForgePlatform,
        AddonKind::BuildTools => Icon::Spigot,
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
    match entry.kind {
        EntryKind::CopiedFolder => Some(folder_icon(app.is_open(entry))),
        EntryKind::Platform => Icon::of_platform_named(&entry.name),
        EntryKind::Addon => Some(addon_icon(
            entry.addon_kind()?,
            &entry.name,
            app.is_open(entry),
        )),
        _ => format_icon(entry),
    }
}

pub(super) fn source_value(app: &App, kind: AddonKind, name: &str, is_open: bool) -> Line<'static> {
    let written = kind.source_name();

    match app.icons().has_pictures() {
        true => Line::from(after_icon(app, addon_icon(kind, name, is_open), written)),
        false => Line::raw(written),
    }
}

fn source_word(entry: &Entry) -> Option<&'static str> {
    match entry.kind {
        EntryKind::CopiedFolder => Some("folder"),
        EntryKind::Addon => entry.source.map(EntrySource::type_name),
        _ => None,
    }
}

struct Name {
    line: Line<'static>,
    fold: Option<(u16, u16)>,
    icon_at: u16,
    source_at: u16,
}

pub(super) fn side_letter(app: &App, entry: &Entry) -> Option<Span<'static>> {
    let letter = match entry.side.own? {
        Side::Client => " C",
        Side::Server => " S",
        Side::Both => return None,
    };

    Some(Span::styled(letter, app.colors.dim))
}

fn name(app: &App, row: &rows::Row, filtering: bool, has_formats: bool) -> Name {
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
    let arrow = match holds {
        true if app.folded.contains(&entry.id) && !filtering => icons.icon(Icon::Closed),
        true => icons.icon(Icon::Opened),
        false => " ",
    };
    let before_arrow: usize = spans.iter().map(Span::width).sum();
    spans.push(Span::raw(format!("{arrow} ")));

    let (icon, label) = icon_and_name(app, entry);
    let (icon, label) = match is_being_named {
        true if entry.kind == EntryKind::Directory => (Icon::FolderClosed, String::new()),
        true => (icon, String::new()),
        false => (icon, label),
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
    let source_at = push_title(&mut spans, app, entry, (icon, &label), style, has_formats);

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
    (icon, label): (Icon, &str),
    style: Style,
    has_formats: bool,
) -> u16 {
    let icons = app.icons();
    let is_plain_disk_folder = !icons.has_pictures() && entry.kind == EntryKind::OnDiskFolder;
    let kind = match is_plain_disk_folder {
        true => "",
        false => icons.icon(icon),
    };
    if !kind.is_empty() {
        spans.push(Span::styled(kind, tinted(app, icon)));
        spans.push(Span::raw(" "));
    }
    let source_at = spans.iter().map(Span::width).sum::<usize>() as u16;
    let source = match icons.has_pictures() {
        true => source_icon(app, entry).map(|source| (icons.icon(source), tinted(app, source))),
        false => source_word(entry).map(|word| (word, Style::new())),
    };
    match source {
        Some((mark, tint)) => {
            spans.push(Span::styled(mark, tint));
            spans.push(Span::raw(" "));
        }
        None => {
            let might_have_a_format = matches!(entry.kind, EntryKind::Include | EntryKind::Target);
            if icons.has_pictures() && has_formats && might_have_a_format {
                spans.push(Span::raw(ROOM_WITHOUT_A_FORMAT));
            }
        }
    }
    spans.push(Span::styled(label.trim_end().to_owned(), style));

    source_at
}

fn art_beside(
    app: &App,
    entry: &Entry,
    name: &mut Line<'static>,
    (icon_at, source_at): (u16, u16),
) -> Option<(u16, RowArt)> {
    let has_a_source_column = source_icon(app, entry).is_some();
    let mut art = drawn_for_the_file(app, entry).map(|art| match has_a_source_column {
        true => (source_at, art),
        false => (icon_at, art),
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

pub(super) struct Listed {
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

pub(super) fn listed(app: &App, entries: &[&Entry], width: u16) -> Vec<Listed> {
    let has_formats = entries.iter().any(|entry| format_icon(entry).is_some());

    entries
        .iter()
        .map(|entry| {
            let (icon, label) = icon_and_name(app, entry);
            let mut spans = Vec::new();
            let title = (icon, label.as_str());
            let source_at = push_title(&mut spans, app, entry, title, Style::new(), has_formats);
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
            let room = match version.width() > 0 && beside_the_version >= LEAST_ROOM_FOR_A_NAME {
                true => beside_the_version,
                false => across.max(1),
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

            Listed {
                lines,
                indent: before.width() as u16,
                version,
                art,
            }
        })
        .collect()
}

fn count_as_child(child: &Entry) -> usize {
    match child.kind {
        EntryKind::CopiedFolder
        | EntryKind::Addon
        | EntryKind::Include
        | EntryKind::File
        | EntryKind::OnDiskFile => 1,
        _ => count(child),
    }
}

fn count(entry: &Entry) -> usize {
    entry.children.iter().map(count_as_child).sum()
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

pub(super) fn version_style(app: &App, entry: &Entry) -> Style {
    match entry.pinned || entry.version.is_some() {
        true => Style::new(),
        false => app.colors.dim,
    }
}

pub(super) fn known_version(app: &App, entry: &Entry) -> Option<Span<'static>> {
    let info = app.info(entry);
    let looked_up = info.and_then(|info| info.version_number.clone());
    let written = entry.version.clone();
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
    let on_disk = entry.on_disk.as_ref();
    let size = || {
        let size = on_disk.and_then(|on_disk| on_disk.size);
        Line::styled(size.map(readable_size).unwrap_or_default(), app.colors.dim)
    };

    let written = || Line::raw(entry.version.clone().unwrap_or_default());

    match entry.kind {
        _ if app.problem_of(entry).is_some() => {
            Line::styled(app.icons().icon(Icon::Error), app.colors.bad)
        }
        EntryKind::Pack | EntryKind::Meta => written(),
        _ if entry.is_disabled => Line::styled("disabled", app.colors.dim),
        EntryKind::Platform if entry.follows_latest => Line::styled("latest", app.colors.dim),
        EntryKind::Platform => written(),
        EntryKind::Target => written_or_dim(app, entry, "path", "./"),
        EntryKind::Select => written_or_dim(app, entry, "destination", ""),
        EntryKind::CopiedFolder => copied_count(app, entry),
        EntryKind::OnDiskFile => size(),
        EntryKind::OnDiskFolder => {
            match disk_path(entry).and_then(|path| app.disk.problem_listing(&path).map(|_| path)) {
                Some(path) => missing(app, Some(path)),
                None => Line::default(),
            }
        }
        _ if entry.holds_entries() => match app.folded.contains(&entry.id) {
            true => Line::styled(count(entry).to_string(), app.colors.dim),
            false => Line::default(),
        },
        EntryKind::Addon if entry.addon_kind() == Some(AddonKind::File) => {
            match on_disk.is_some_and(|on_disk| on_disk.problem.is_some()) {
                true => missing(app, disk_path(entry)),
                false => size(),
            }
        }
        _ => known_version(app, entry)
            .map(Line::from)
            .unwrap_or_default(),
    }
}

fn settings(app: &App, entry: &Entry) -> Line<'static> {
    let overwrite = entry.overwrite.own.map(|yes| {
        let icon = if yes { Icon::Overwrite } else { Icon::Keep };

        Span::raw(app.icons().icon(icon))
    });

    Line::from(overwrite.into_iter().collect::<Vec<_>>())
}

fn source(app: &App, entry: &Entry) -> String {
    let icons = app.icons();
    let written = || entry.source.map(EntrySource::type_name).unwrap_or_default();
    let is_beside_the_name = match icons.has_pictures() {
        true => source_icon(app, entry).is_some(),
        false => source_word(entry).is_some(),
    };

    match entry.kind {
        _ if is_beside_the_name => String::new(),
        EntryKind::Target => target_type(entry),
        EntryKind::File if icons.has_pictures() => String::new(),
        EntryKind::File => "file".to_owned(),
        _ => written().to_owned(),
    }
}

pub(super) fn cells(app: &App, row: &rows::Row, filtering: bool, has_formats: bool) -> Cells {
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
        keeps_source_when_narrow: matches!(entry.kind, EntryKind::Target | EntryKind::Include),
        typed_at: None,
    }
}
