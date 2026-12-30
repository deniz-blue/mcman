#![allow(dead_code)]

use std::{
    collections::BTreeMap,
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

use mcman_edit::{
    kdl::KdlPack,
    packwiz::{PackwizFolderPack, PackwizIgnore},
    Entry, FileContents, FileRewrite, NewAddon, PackDocument, PinnedDownload, ProviderListing,
    ReleaseFile,
};
use mcman_editing::{
    additions::{Addition, AdditionRequest},
    candidate::Candidate,
    describe::{AddonInfo, DescriptionKey, Descriptions, Support},
    find::{NextStep, SearchResult},
    lock::LockedVersions,
    lookup::{EntryKey, ProjectInfo, Projects},
    open::OpenPack,
    project_page::{
        Licence, Need, PageLink, PageRelease, PageRequest, ProjectDependency, ProjectPage,
    },
    releases::{DatedRelease, ListedChannel},
    save::SavePlan,
};
use mcman_io::checksum::{ChecksumAlgorithm, Checksums};
use mcman_model::addons::{modrinth::ModrinthAddon, AddonSource};
use mcman_ops::convert::pack_file::PackFile;
use mcman_tui::{draw, App, IconSet, Reply, Settings, WorkerRequest};
use mcman_types::Side;
use ratatui::{
    backend::TestBackend,
    buffer::Buffer,
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind},
    style::Modifier,
    Terminal,
};
use unicode_width::UnicodeWidthStr;

pub const SIZES: [(u16, u16); 3] = [(80, 24), (120, 40), (50, 20)];

pub const MANIFEST: &str = r#"platform minecraft version="1.21.1"
platform neoforge
meta name="neko-pack"

dir mods {
	use modrinth create version="6.0.10"
	use modrinth create-aeronautics
	dir "." meta:side=client {
		use modrinth sodium
		use modrinth iris
	}
}

dir config {
	use file "./luckperms.conf"
}

group server {
	target server path="./server" type=server
	dir mods {
		use modrinth spark
	}
}
"#;

pub fn parsed(manifest: &str) -> Box<dyn PackDocument> {
    Box::new(KdlPack::parse("mcman.kdl".into(), "test".into(), manifest.into()).unwrap())
}

pub fn app_of(manifest: &str, path: &Path) -> App {
    app(PackFile::Manifest(path.to_owned()), parsed(manifest))
}

pub fn manifest_app() -> App {
    app_of(MANIFEST, Path::new("mcman.kdl"))
}

pub fn packwiz_app() -> App {
    let create = "name = \"Create\"\nfilename = \"create.jar\"\npin = true\n[download]\nurl = \"u\"\nhash-format = \"sha512\"\nhash = \"h\"\n";

    packwiz_app_of(&[("mods/create.pw.toml", create)])
}

pub fn packwiz_app_of(metafiles: &[(&str, &str)]) -> App {
    let pack = "name = \"denizsmp\"\npack-format = \"packwiz:1.1.0\"\n[index]\nfile = \"index.toml\"\nhash-format = \"sha256\"\nhash = \"0\"\n[versions]\nminecraft = \"1.21.1\"\nneoforge = \"21.1.249\"\n";
    let files = [
        ("pack.toml", FileContents::Text(pack.into())),
        (
            "index.toml",
            FileContents::Text("hash-format = \"sha256\"\n".into()),
        ),
        ("config/a.toml", FileContents::Digest("aa".into())),
    ];
    let metafiles = metafiles
        .iter()
        .map(|(path, text)| (*path, FileContents::Text((*text).to_owned())));
    let files: BTreeMap<_, _> = files
        .into_iter()
        .chain(metafiles)
        .map(|(path, contents)| (path.to_owned(), contents))
        .collect();
    let document = PackwizFolderPack::new("/p".into(), PackwizIgnore::new(""), files).unwrap();

    app(PackFile::Packwiz("/p/pack.toml".into()), Box::new(document))
}

pub fn app(file: PackFile, document: Box<dyn PackDocument>) -> App {
    App::new(OpenPack {
        file,
        document,
        locked: LockedVersions::default(),
    })
}

pub fn with_icons(app: App, icons: IconSet) -> App {
    let settings = Settings {
        icons: Some(icons),
        ..Settings::default()
    };

    app.with_settings(settings, None)
}

pub fn press(app: &mut App, codes: &[KeyCode]) {
    for code in codes {
        app.on_key(KeyEvent::from(*code));
    }
}

pub fn keys(app: &mut App, text: &str) {
    let codes: Vec<KeyCode> = text.chars().map(KeyCode::Char).collect();
    press(app, &codes);
}

pub fn search(app: &mut App, text: &str) {
    keys(app, "A");
    press(app, &[KeyCode::Enter]);
    keys(app, text);
}

pub fn undo(app: &mut App) {
    app.on_key(KeyEvent::new(KeyCode::Char('z'), KeyModifiers::CONTROL));
}

pub fn drawn(app: &mut App, (width, height): (u16, u16)) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| draw(frame, app)).unwrap();

    terminal.backend().buffer().clone()
}

fn line_of(buffer: &Buffer, y: u16) -> Vec<(u16, &str)> {
    let mut cells = Vec::new();
    let mut x = 0;

    while x < buffer.area.width {
        let symbol = buffer[(x, y)].symbol();
        cells.push((x, symbol));
        x += u16::try_from(symbol.width().max(1)).unwrap();
    }

    cells
}

pub fn render(app: &mut App, size: (u16, u16)) -> String {
    let buffer = drawn(app, size);
    let text: String = (0..buffer.area.height)
        .map(|y| {
            let line: String = line_of(&buffer, y)
                .iter()
                .map(|(_, symbol)| *symbol)
                .collect();
            format!("{}\n", line.trim_end())
        })
        .collect();

    if std::env::var_os("SHOW_SCREENS").is_some() {
        println!("--- {}x{}\n{text}", size.0, size.1);
    }

    text
}

pub fn place_of(app: &mut App, size: (u16, u16), wanted: &str) -> (u16, u16) {
    let buffer = drawn(app, size);
    let found = (0..buffer.area.height).find_map(|y| {
        let cells = line_of(&buffer, y);
        let line: String = cells.iter().map(|(_, symbol)| *symbol).collect();
        let start = line.find(wanted)?;
        let mut before = 0;

        cells.iter().find_map(|(x, symbol)| {
            let here = before == start;
            before += symbol.len();

            here.then_some((*x, y))
        })
    });

    found.unwrap_or_else(|| panic!("no `{wanted}` on screen:\n{}", render(app, size)))
}

pub fn mouse(app: &mut App, kind: MouseEventKind, (column, row): (u16, u16), at: Instant) {
    let event = MouseEvent {
        kind,
        column,
        row,
        modifiers: KeyModifiers::NONE,
    };
    app.on_mouse(event, at);
}

pub fn click_at(app: &mut App, position: (u16, u16), at: Instant) {
    mouse(app, MouseEventKind::Down(MouseButton::Left), position, at);
}

pub fn click(app: &mut App, size: (u16, u16), wanted: &str) {
    let position = place_of(app, size, wanted);
    click_at(app, position, Instant::now());
}

pub fn is_dim(app: &mut App, size: (u16, u16), wanted: &str) -> bool {
    let place = place_of(app, size, wanted);

    drawn(app, size)[place].modifier.contains(Modifier::DIM)
}

pub fn later() -> Instant {
    Instant::now() + Duration::from_secs(2)
}

pub fn open_mod_page(app: &mut App) {
    press(app, &[KeyCode::Enter]);
    click(app, (100, 40), "Modrinth");
}

pub fn newer(number: &str) -> ReleaseFile {
    ReleaseFile {
        version_id: "new".into(),
        version_number: number.into(),
        file_name: "f.jar".into(),
        url: "u".into(),
        sha512: "s".into(),
        sha1: String::new(),
        size: None,
    }
}

pub fn titled(title: &str) -> Arc<AddonInfo> {
    Arc::new(AddonInfo {
        title: title.to_owned(),
        ..AddonInfo::default()
    })
}

pub fn looked_up(app: &mut App) {
    fn collect(entries: &[Entry], projects: &mut Projects, descriptions: &mut Descriptions) {
        for entry in entries {
            if let Some(key) = EntryKey::of(entry) {
                let (title, version, update) = match entry.name.as_str() {
                    "create" => ("Create", Some("6.0.10"), None),
                    "create-aeronautics" => ("Create: Aeronautics", Some("1.2.0"), Some("1.3.0")),
                    "spark" => ("spark", None, None),
                    name => (name, Some("1.0.0"), None),
                };
                if let Some(addon) = &entry.addon {
                    descriptions.insert(DescriptionKey::of(addon), Some(titled(title)));
                }
                let info = ProjectInfo {
                    slug: entry.name.clone(),
                    project_id: entry.name.clone(),
                    version_number: version.map(Into::into),
                    latest_matching: version.is_none().then(|| "9.9.9".into()),
                    why_no_version_matches: None,
                    newer: update.map(newer),
                    requires: match title {
                        "Create: Aeronautics" => vec!["create".into()],
                        _ => Vec::new(),
                    },
                };
                projects.insert(key, info);
            }
            collect(&entry.children, projects, descriptions);
        }
    }
    let mut projects = Projects::new();
    let mut descriptions = Descriptions::new();
    collect(&app.document().entries(), &mut projects, &mut descriptions);
    app.on_reply(Reply::LookedUp(Ok(projects)));
    app.on_reply(Reply::Described(descriptions));
}

pub fn modrinth_addon(name: &str, folder: &'static str) -> NewAddon {
    NewAddon {
        name: name.into(),
        title: name.into(),
        source: AddonSource::Modrinth(ModrinthAddon {
            id: name.into(),
            version: Some("AbCdEfGh".into()),
            channel: None,
            loader: None,
            files: Vec::new(),
        }),
        side: Some(Side::Both),
        folder,
        version: Some("3.0".into()),
        download: Some(PinnedDownload {
            file_name: format!("{name}.jar"),
            url: format!("https://example.com/{name}.jar"),
            checksums: Checksums::of_bytes(ChecksumAlgorithm::Sha512, name.as_bytes()),
            size: None,
            listing: ProviderListing::Modrinth {
                project: name.into(),
                version: "AbCdEfGh".into(),
            },
        }),
    }
}

pub fn addition() -> Addition {
    Addition {
        addons: vec![modrinth_addon("appleskin", "mods")],
        unavailable: Vec::new(),
    }
}

pub fn hit(name: &str) -> SearchResult {
    let mut found = SearchResult::new(
        name,
        NextStep::Add(Candidate {
            slug: Some(name.into()),
            ..Candidate::from(AddonSource::Modrinth(ModrinthAddon {
                id: name.into(),
                version: None,
                channel: None,
                loader: None,
                files: Vec::new(),
            }))
        }),
    );
    found.downloads = Some(1_200_000);
    found.description = "a mod".into();

    found
}

pub fn answer_search(app: &mut App, found: Vec<SearchResult>) -> WorkerRequest {
    let mut sent = app.take_commands(later());
    let command = sent.pop().expect("a search");
    let generation = match &command {
        WorkerRequest::Find { generation, .. } | WorkerRequest::Open { generation, .. } => {
            *generation
        }
        _ => panic!("not a search"),
    };
    app.on_reply(Reply::Found(generation, Ok(found)));

    command
}

pub fn answer_plan(app: &mut App, planned: Result<Addition, String>) -> AdditionRequest {
    let (generation, request) = app
        .take_commands(later())
        .into_iter()
        .find_map(|command| match command {
            WorkerRequest::Plan {
                generation,
                request,
            } => Some((generation, *request)),
            _ => None,
        })
        .expect("a plan");
    app.on_reply(Reply::Planned(generation, planned));

    request
}

pub fn choose_first_hit(app: &mut App, planned: Addition) {
    answer_search(app, vec![hit("appleskin")]);
    press(app, &[KeyCode::Enter, KeyCode::Char('a')]);
    answer_plan(app, Ok(planned));
    press(
        app,
        &[KeyCode::Enter, KeyCode::Esc, KeyCode::Esc, KeyCode::Esc],
    );
}

pub fn add_from_search(app: &mut App) {
    app.take_commands(Instant::now());
    search(app, "x");
    choose_first_hit(app, addition());
}

pub fn plan(before: &str, after: &str) -> Reply {
    Reply::SavePlanned(Ok(SavePlan {
        changes: vec![FileRewrite {
            path: "mcman.kdl".into(),
            before: Some(before.into()),
            after: Some(after.into()),
        }],
        lock_problem: None,
    }))
}

pub fn changed_text(app: &App) -> String {
    let after = app.document().changes()[0].after.clone().unwrap();

    after.text().unwrap().to_owned()
}

pub fn project_page() -> ProjectPage {
    let release = |number: &str, changelog: &str| PageRelease {
        dated: DatedRelease {
            release: newer(number),
            date: "2026-04-21".into(),
            channel: ListedChannel::Release,
        },
        changelog: changelog.into(),
        dependencies: vec![ProjectDependency {
            project: "flywheel".into(),
            title: "Flywheel".into(),
            need: Need::Required,
        }],
        minecraft: vec!["1.21.1".into()],
        loaders: vec!["neoforge".into()],
        other_files: Vec::new(),
    };

    ProjectPage {
        id: "create".into(),
        slug: "create".into(),
        title: "Create".into(),
        summary: "Aesthetic technology".into(),
        authors: vec!["simibubi".into()],
        downloads: Some(29_268_790),
        follows: Some(7667),
        categories: vec!["technology".into()],
        client: Some(Support::Optional),
        server: Some(Support::Required),
        licence: Some(Licence {
            name: "Create Mod License".into(),
            url: None,
        }),
        links: vec![PageLink {
            label: "page".into(),
            url: "https://modrinth.com/mod/create".into(),
        }],
        body: "## About\n\n<p>Welcome to <strong>Create</strong>.</p>\n\n![a picture](https://i.example/a.png)".into(),
        releases: vec![release("6.0.11", "- fixed a thing"), release("6.0.10", "older")],
        ..ProjectPage::default()
    }
}

pub fn answer_project(app: &mut App, page: ProjectPage) -> PageRequest {
    let request = app
        .take_commands(later())
        .into_iter()
        .find_map(|command| match command {
            WorkerRequest::ProjectPage(request) => Some(request),
            _ => None,
        })
        .expect("a project page");
    app.on_reply(Reply::ProjectPage(request.clone(), Ok(Box::new(page))));
    app.take_commands(later());

    request
}
