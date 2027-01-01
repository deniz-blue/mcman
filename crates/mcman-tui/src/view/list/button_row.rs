use ratatui::{buffer::Buffer, text::Line, widgets::Widget};

use crate::{
    app::ui::Ui,
    view::{
        controls::{Button, ButtonFace},
        list::{rows_taken, width_inside_the_padding, ListRow, RowPlace},
        wrapped_keeping_indent,
    },
};

pub(crate) struct ButtonRow {
    pub index: usize,
    pub words: Line<'static>,
}

impl ListRow for ButtonRow {
    fn height(&self, width: u16, _field_width: u16) -> u16 {
        let words = wrapped_keeping_indent(self.words.clone());

        rows_taken(&words, width_inside_the_padding(width))
    }

    fn render(self: Box<Self>, place: RowPlace, buf: &mut Buffer, ui: &mut Ui) {
        let face = ButtonFace {
            is_selected: place.is_selected,
            ..self.words.into()
        };
        let button = Button {
            face,
            colors: ui.colors,
            pointer: ui.mouse.at,
        };
        button.render(place.area, buf);
    }

    fn index(&self) -> Option<usize> {
        Some(self.index)
    }

    fn takes_the_highlight(&self) -> bool {
        false
    }
}
