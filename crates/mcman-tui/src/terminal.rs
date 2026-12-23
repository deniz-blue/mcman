use std::{
    io::{self, stdout},
    panic,
    path::{Path, PathBuf},
    process,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use mcman_ops::{
    context::AppContext,
    editing::{open_pack, PackFile},
};
use miette::{IntoDiagnostic, Result};
use ratatui::{
    crossterm::{
        event::{
            self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste,
            EnableMouseCapture, Event, KeyEventKind, MouseEventKind,
        },
        execute,
        terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
    },
    DefaultTerminal,
};
use terminal_colorsaurus::{color_palette, QueryOptions};
use tokio::sync::mpsc::unbounded_channel;

use crate::{app::App, colors::Colors, settings::Settings, view::draw, worker};

const TICK: Duration = Duration::from_millis(50);

fn colors_of_the_terminal() -> Colors {
    match color_palette(QueryOptions::default()) {
        Ok(palette) => Colors::on(
            palette.foreground.scale_to_8bit(),
            palette.background.scale_to_8bit(),
        ),
        Err(_) => Colors::of_an_unknown_terminal(),
    }
}

fn capture_mouse(wanted: bool) -> io::Result<()> {
    match wanted {
        true => execute!(stdout(), EnableMouseCapture),
        false => execute!(stdout(), DisableMouseCapture),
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

fn run_editor(file: &Path) -> io::Result<()> {
    let editor = std::env::var("VISUAL")
        .or_else(|_| std::env::var("EDITOR"))
        .map_err(|_| io::Error::other("set EDITOR to the editor you want"))?;
    let mut words = editor.split_whitespace();
    let program = words
        .next()
        .ok_or_else(|| io::Error::other("EDITOR is empty"))?;
    let status = process::Command::new(program)
        .args(words)
        .arg(file)
        .status()?;

    match status.success() {
        true => Ok(()),
        false => Err(io::Error::other(format!("{program} ended with {status}"))),
    }
}

fn step_aside_for_editor(
    terminal: &mut DefaultTerminal,
    app: &mut App,
    file: PathBuf,
) -> io::Result<()> {
    release_input();
    disable_raw_mode()?;
    execute!(stdout(), LeaveAlternateScreen)?;
    let edited = run_editor(&file);
    enable_raw_mode()?;
    execute!(stdout(), EnterAlternateScreen, EnableBracketedPaste)?;
    capture_mouse(app.settings().mouse)?;
    terminal.clear()?;
    app.edited(&file, edited.err().map(|error| error.to_string()));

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
    let (settings, problem) = settings_file
        .as_deref()
        .map(Settings::load)
        .unwrap_or_default();
    let pack = open_pack(file)?;
    let mut app = App::new(pack)
        .with_colors(colors_of_the_terminal())
        .with_settings(settings, settings_file);
    if let Some(problem) = problem {
        app.complain(problem);
    }
    let (commands, incoming) = unbounded_channel();
    let (replies, answers) = mpsc::channel();
    thread::spawn(move || worker::serve(ctx, incoming, replies));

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
                step_aside_for_editor(&mut terminal, &mut app, file)?;
            }
        }
    })();
    release_input();
    ratatui::restore();

    outcome.into_diagnostic()
}
