use std::io::{IsTerminal, Stderr, Write};

use ratatui::{
    backend::{Backend, ClearType, CrosstermBackend},
    buffer::Buffer,
    layout::{Position, Rect},
    Terminal, TerminalOptions, Viewport,
};

pub(crate) const DEFAULT_WIDTH: u16 = 72;
const MAX_WIDTH: u16 = 100;

pub struct ProgressRenderer {
    terminal: Option<Terminal<CrosstermBackend<Stderr>>>,
    viewport_height: u16,
    live: bool,
}

impl ProgressRenderer {
    pub fn open() -> Self {
        Self {
            terminal: None,
            viewport_height: 0,
            live: std::io::stderr().is_terminal(),
        }
    }

    pub fn draw(&mut self, rows: u16, paint: impl FnOnce(Rect, &mut Buffer)) {
        self.resize_viewport(rows);

        let width = self.width();
        let Some(terminal) = &mut self.terminal else {
            return;
        };

        let _ = terminal.draw(|frame| {
            let area = narrow(frame.area(), width);
            paint(area, frame.buffer_mut());
        });
    }

    pub fn print(&mut self, rows: u16, paint: impl FnOnce(Rect, &mut Buffer)) {
        if rows == 0 {
            return;
        }

        let width = self.width();

        let Some(terminal) = &mut self.terminal else {
            let area = Rect::new(0, 0, width, rows);
            let mut buffer = Buffer::empty(area);
            paint(area, &mut buffer);
            write_text(&buffer);
            return;
        };

        let _ = terminal.insert_before(rows, |buffer| {
            paint(narrow(buffer.area, width), buffer);
        });
    }

    fn resize_viewport(&mut self, height: u16) {
        if self.viewport_height == height && self.terminal.is_some() {
            return;
        }

        self.teardown();

        if height == 0 || !self.live {
            return;
        }

        let backend = CrosstermBackend::new(std::io::stderr());
        let options = TerminalOptions {
            viewport: Viewport::Inline(height),
        };

        let Ok(mut terminal) = Terminal::with_options(backend, options) else {
            self.live = false;
            return;
        };

        let _ = terminal.hide_cursor();
        self.viewport_height = height;
        self.terminal = Some(terminal);
    }

    fn teardown(&mut self) {
        self.viewport_height = 0;

        let Some(mut terminal) = self.terminal.take() else {
            return;
        };

        let origin = terminal.get_frame().area().y;
        let _ = terminal.set_cursor_position(Position::new(0, origin));
        let _ = terminal.backend_mut().clear_region(ClearType::AfterCursor);
        let _ = terminal.show_cursor();
        let _ = Backend::flush(terminal.backend_mut());
    }

    fn width(&self) -> u16 {
        self.terminal
            .as_ref()
            .and_then(|terminal| terminal.size().ok())
            .map_or(DEFAULT_WIDTH, |size| size.width)
            .min(MAX_WIDTH)
    }
}

impl Drop for ProgressRenderer {
    fn drop(&mut self) {
        self.teardown();
    }
}

fn write_text(buffer: &Buffer) {
    let mut stderr = std::io::stderr().lock();

    for line in buffer.area.rows() {
        let text: String = (0..line.width)
            .map(|column| buffer[(column, line.y)].symbol())
            .collect();

        let _ = writeln!(stderr, "{}", text.trim_end());
    }
}

fn narrow(area: Rect, width: u16) -> Rect {
    Rect {
        width: area.width.min(width),
        ..area
    }
}
