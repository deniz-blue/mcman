use std::{
    panic,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use mcman_ops::{
    context::AppContext,
    editing::{open_pack, PackFile},
};
use miette::{IntoDiagnostic, Result};
use ratatui::crossterm::event::{self, Event, KeyEventKind};
use tokio::sync::mpsc::unbounded_channel;

use crate::{app::App, view::draw, worker};

const TICK: Duration = Duration::from_millis(50);

fn only_panics_here_leave_the_screen() {
    let screen = thread::current().id();
    let leave_and_report = panic::take_hook();

    panic::set_hook(Box::new(move |info| {
        if thread::current().id() == screen {
            leave_and_report(info);
        }
    }));
}

pub fn run(ctx: AppContext, file: PackFile) -> Result<()> {
    let mut app = App::new(open_pack(file)?);
    let (commands, incoming) = unbounded_channel();
    let (replies, answers) = mpsc::channel();
    thread::spawn(move || worker::serve(ctx, incoming, replies));

    let mut terminal = ratatui::try_init().into_diagnostic()?;
    only_panics_here_leave_the_screen();
    let outcome = (|| -> std::io::Result<()> {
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
            terminal.draw(|frame| draw(frame, &mut app))?;

            if event::poll(TICK)? {
                match event::read()? {
                    Event::Key(key) if key.kind != KeyEventKind::Release => app.on_key(key),
                    _ => {}
                }
            }
        }
    })();
    ratatui::restore();

    outcome.into_diagnostic()
}
