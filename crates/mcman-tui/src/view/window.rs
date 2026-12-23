use ratatui::{
    buffer::Buffer,
    layout::Rect,
    symbols::border,
    widgets::{Block, Clear},
    Frame,
};
use unicode_width::UnicodeWidthStr;

use crate::{app::App, hits::Target, icons::IconSet};

const ASCII_BORDER: border::Set = border::Set {
    top_left: "+",
    top_right: "+",
    bottom_left: "+",
    bottom_right: "+",
    vertical_left: "|",
    vertical_right: "|",
    horizontal_top: "-",
    horizontal_bottom: "-",
};

pub fn window(
    frame: &mut Frame,
    app: &mut App,
    around: Rect,
    (width, height): (u16, u16),
    title: &str,
) -> Rect {
    let width = width.min(around.width);
    let height = height.min(around.height);
    let area = Rect {
        x: around.x + (around.width - width) / 2,
        y: around.y + (around.height - height) / 2,
        width,
        height,
    };
    let block = Block::bordered().title(format!(" {title} "));
    let block = match app.icons() {
        IconSet::Plain => block.border_set(ASCII_BORDER),
        _ => block,
    };
    let inside = block.inner(area);

    app.hits.add(frame.area(), Target::Outside);
    app.hits.add(area, Target::Window);
    cut_wide_symbols(frame.buffer_mut(), area);
    frame.render_widget(Clear, area);
    frame.render_widget(block, area);

    inside
}

fn cut_wide_symbols(buffer: &mut Buffer, area: Rect) {
    let Some(left) = area.x.checked_sub(1) else {
        return;
    };

    for y in area.top()..area.bottom() {
        let cell = &mut buffer[(left, y)];

        if cell.symbol().width() > 1 {
            cell.set_symbol(" ");
        }
    }
}
