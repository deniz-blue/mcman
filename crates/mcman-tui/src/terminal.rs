use std::{
    io::{self, stdout},
    panic,
    path::{Path, PathBuf},
    process,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use mcman_editing::{describe::may_be_looked_up_unasked, open::open_pack};
use mcman_mmc::LauncherPlaces;
use mcman_ops::convert::pack_file::PackFile;
use mcman_output::named_colors::{Rgb, BLACK, WHITE};
use mcman_resolve::context::AppContext;
use miette::{IntoDiagnostic, Result};
use ratatui::{
    crossterm::{
        event::{
            self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste,
            EnableMouseCapture, Event, KeyEventKind, MouseEventKind,
        },
        execute,
        style::{force_color_output, Colored},
        terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
    },
    DefaultTerminal,
};
use ratatui_image::picker::Picker;
use terminal_colorsaurus::{color_palette, QueryOptions};
use tokio::sync::mpsc::unbounded_channel;

use crate::{
    app::{App, Browsing},
    colors::Colors,
    pictures::Painter,
    settings::Settings,
    view::draw,
    worker,
};

const TICK: Duration = Duration::from_millis(50);

struct TerminalColors {
    colors: Colors,
    text: Rgb,
    background: Rgb,
}

fn colors_of_the_terminal() -> TerminalColors {
    match color_palette(QueryOptions::default()) {
        Ok(palette) => {
            let text = palette.foreground.scale_to_8bit();
            let background = palette.background.scale_to_8bit();

            let colors = if Colored::ansi_color_disabled() {
                Colors::without_colors()
            } else if draws_underline_colors() {
                Colors::on(text, background)
            } else {
                Colors::on(text, background).without_underline_colors()
            };

            TerminalColors {
                colors,
                text,
                background,
            }
        }
        Err(_) => TerminalColors {
            colors: Colors::without_colors(),
            text: WHITE,
            background: BLACK,
        },
    }
}

fn draws_underline_colors() -> bool {
    // VTE colours underlines from 0.51.2 on, and its terminfo entry does not say so
    let is_a_recent_vte = std::env::var("VTE_VERSION")
        .ok()
        .and_then(|version| version.parse::<u32>().ok())
        .is_some_and(|version| version >= 5102);

    is_a_recent_vte
        || terminfo::Database::from_env().is_ok_and(|terminal| {
            ["Su", "Setulc"]
                .iter()
                .any(|capability| terminal.raw(capability).is_some())
        })
}

fn painter_for_the_terminal(text: Rgb, background: Rgb) -> Painter {
    let painter = match Picker::from_query_stdio() {
        Ok(picker) => Painter::new(picker, background),
        Err(_) => Painter::half_blocks(background),
    };

    painter.with_text_color(text)
}

fn capture_mouse(wanted: bool) -> io::Result<()> {
    if wanted {
        execute!(stdout(), EnableMouseCapture)
    } else {
        execute!(stdout(), DisableMouseCapture)
    }
}

fn release_input() {
    let _ = execute!(stdout(), DisableMouseCapture, DisableBracketedPaste);
}

fn only_panics_here_leave_the_screen() {
    let screen = thread::current().id();
    let leave_and_report = panic::take_hook();

    panic::set_hook(Box::new(move |info| {
        if thread::current().id() == screen {
            release_input();
            leave_and_report(info);
        }
    }));
}

fn editor_words(visual: Option<String>, editor: Option<String>) -> io::Result<Vec<String>> {
    let written = [visual, editor]
        .into_iter()
        .flatten()
        .find(|command| !command.trim().is_empty())
        .ok_or_else(|| io::Error::other("set EDITOR to the editor you want"))?;

    shell_words::split(&written).map_err(io::Error::other)
}

fn run_editor(file: &Path) -> io::Result<()> {
    let words = editor_words(std::env::var("VISUAL").ok(), std::env::var("EDITOR").ok())?;
    let (program, arguments) = words
        .split_first()
        .ok_or_else(|| io::Error::other("set EDITOR to the editor you want"))?;
    let status = process::Command::new(program)
        .args(arguments)
        .arg(file)
        .status()?;

    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!("{program} ended with {status}")))
    }
}

fn step_aside_for_editor(
    terminal: &mut DefaultTerminal,
    app: &mut App,
    file: &Path,
) -> io::Result<()> {
    release_input();
    disable_raw_mode()?;
    execute!(stdout(), LeaveAlternateScreen)?;
    let edited = run_editor(file);
    enable_raw_mode()?;
    execute!(stdout(), EnterAlternateScreen, EnableBracketedPaste)?;
    capture_mouse(app.settings().mouse)?;
    terminal.clear()?;
    app.edited(file, edited.err().map(|error| error.to_string()));

    Ok(())
}

fn take_input(app: &mut App) -> io::Result<()> {
    let mut wait = TICK;

    while event::poll(wait)? {
        match event::read()? {
            Event::Key(key) if key.kind != KeyEventKind::Release => {
                app.on_key(key);
                break;
            }
            Event::Mouse(mouse) => {
                app.on_mouse(mouse, Instant::now());
                if mouse.kind != MouseEventKind::Moved {
                    break;
                }
            }
            Event::Paste(text) => {
                app.on_paste(&text);
                break;
            }
            Event::Resize(..) => break,
            _ => {}
        }
        wait = Duration::ZERO;
    }

    Ok(())
}

pub fn run(ctx: AppContext, file: PackFile, settings_file: Option<PathBuf>) -> Result<()> {
    let pack = open_pack(file)?;
    show(ctx, || App::new(pack), settings_file, |_| {}).map(drop)
}

pub fn browse(
    ctx: AppContext,
    browsing: Browsing,
    text: &str,
    settings_file: Option<PathBuf>,
) -> Result<Vec<PathBuf>> {
    let app = show(
        ctx,
        || App::browsing(browsing),
        settings_file,
        |app| app.search_or_open(text),
    )?;

    Ok(app.saved_files().to_vec())
}

fn show(
    ctx: AppContext,
    opened: impl FnOnce() -> App,
    settings_file: Option<PathBuf>,
    start: impl FnOnce(&mut App),
) -> Result<App> {
    let (settings, problem) = settings_file
        .as_deref()
        .map(Settings::load)
        .unwrap_or_default();
    let terminal = colors_of_the_terminal();
    if Colored::ansi_color_disabled() {
        // An image placeholder carries its id as the text colour, and under NO_COLOR
        // crossterm writes a reset where each colour would be
        force_color_output(true);
    }
    let painter = painter_for_the_terminal(terminal.text, terminal.background);
    let lookups = ctx.clone();
    let mut app = opened()
        .with_unasked_lookups(move |kind| may_be_looked_up_unasked(&lookups, kind))
        .with_launcher_places(LauncherPlaces::of_this_machine())
        .with_colors(terminal.colors)
        .with_painter(Some(painter))
        .with_settings(settings, settings_file);
    start(&mut app);
    if let Some(problem) = problem {
        app.ui.complain(problem);
    }
    let (commands, incoming) = unbounded_channel();
    let (replies, answers) = mpsc::channel();
    thread::spawn(move || worker::serve(&ctx, incoming, &replies));

    let mut terminal = ratatui::try_init().into_diagnostic()?;
    only_panics_here_leave_the_screen();
    let outcome = (|| -> io::Result<()> {
        execute!(stdout(), EnableBracketedPaste)?;
        let mut captured = false;

        loop {
            while let Ok(reply) = answers.try_recv() {
                app.on_reply(reply);
            }
            if app.has_quit() {
                return Ok(());
            }
            for command in app.take_commands(Instant::now()) {
                let _ = commands.send(command);
            }
            if captured != app.settings().mouse {
                captured = app.settings().mouse;
                capture_mouse(captured)?;
            }
            terminal.draw(|frame| draw(frame, &mut app))?;
            take_input(&mut app)?;

            if let Some(file) = app.take_editor_request() {
                step_aside_for_editor(&mut terminal, &mut app, &file)?;
            }
            if let Some(url) = app.take_url_request() {
                if let Err(error) = open::that_detached(&url) {
                    app.ui.complain(format!("could not open {url}: {error}"));
                }
            }
        }
    })();
    release_input();
    ratatui::restore();

    outcome.into_diagnostic().map(|()| app)
}

#[cfg(test)]
mod tests {
    use super::editor_words;

    #[test]
    fn an_empty_visual_leaves_the_choice_to_editor() {
        let words = editor_words(Some(String::new()), Some("vim -p".to_owned()));

        assert_eq!(words.unwrap(), ["vim", "-p"]);
    }

    #[test]
    fn a_quoted_editor_path_stays_one_word() {
        let words = editor_words(None, Some("'/opt/my editor/run' --wait".to_owned()));

        assert_eq!(words.unwrap(), ["/opt/my editor/run", "--wait"]);
    }
}
