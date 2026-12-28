use ratatui::layout::Rect;

#[derive(Clone, Copy)]
pub struct Visible {
    pub place: Rect,
    pub skipped: u16,
}

impl From<Rect> for Visible {
    fn from(place: Rect) -> Self {
        Self { place, skipped: 0 }
    }
}

pub fn first_shown(heights: &[u16], selected: usize, height: u16) -> usize {
    let selected = selected.min(heights.len().saturating_sub(1));
    let fits = |first: &usize| heights[*first..=selected].iter().sum::<u16>() <= height;

    (0..selected).find(fits).unwrap_or(selected)
}

pub fn places(
    area: Rect,
    heights: &[u16],
    selected: usize,
) -> impl Iterator<Item = Option<Rect>> + '_ {
    let first = first_shown(heights, selected, area.height);
    let mut y = area.y;

    heights.iter().enumerate().map(move |(index, &height)| {
        if index < first {
            return None;
        }
        let row = Rect { y, height, ..area }.intersection(area);
        y = y.saturating_add(row.height);

        (row.height > 0).then_some(row)
    })
}

pub fn visible_part(area: Rect, block: Rect, scroll: u16) -> Option<Visible> {
    let skipped = scroll.saturating_sub(block.y);
    let down = block.y.saturating_sub(scroll);
    if skipped >= block.height || down >= area.height {
        return None;
    }
    let place = Rect {
        x: area.x + block.x,
        y: area.y + down,
        width: block.width,
        height: block.height - skipped,
    };

    Some(Visible {
        place: place.intersection(area),
        skipped,
    })
}
