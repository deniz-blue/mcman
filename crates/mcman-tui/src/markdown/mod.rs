mod decorator;
mod html;

use std::sync::Arc;

use html2text::{config, render::TaggedLine};
use ratatui::{
    style::{Modifier, Style},
    text::{Line, Span},
};

use crate::{
    colors::Colors,
    markdown::decorator::{from_base, Mark, Marking, HEADING, QUOTE},
};

pub use crate::markdown::decorator::Bases;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BodyPicture {
    pub url: String,
    pub alt: String,
    pub width: Option<u32>,
    pub link: Option<String>,
    pub nth_in_body: usize,
}

#[derive(Clone, Debug)]
pub enum MarkdownBlock {
    Text(Line<'static>),
    Pictures(Vec<BodyPicture>),
}

struct Marked<'a> {
    s: &'a str,
    tag: &'a [Mark],
}

fn is_drawn_as_text(url: &str) -> bool {
    let path = url.split(['?', '#']).next().unwrap_or(url);

    path.ends_with(".svg") || url.contains("img.shields.io") || !url.starts_with("http")
}

fn picture_in<'a>(part: &Marked<'a>) -> Option<(&'a str, usize)> {
    part.tag.iter().find_map(|mark| match mark {
        Mark::Picture { url, nth_in_body } if !is_drawn_as_text(url) => {
            Some((url.as_str(), *nth_in_body))
        }
        _ => None,
    })
}

fn link_in<'a>(part: &Marked<'a>) -> Option<&'a str> {
    part.tag.iter().find_map(|mark| match mark {
        Mark::Link(url) => Some(url.as_str()),
        _ => None,
    })
}

fn is_space(text: &str) -> bool {
    text.chars().all(char::is_whitespace)
}

fn style_of(part: &Marked, colors: &Colors) -> Style {
    let is_link = link_in(part).is_some();

    part.tag
        .iter()
        .fold(Style::new(), |style, mark| match mark {
            Mark::Plain => style,
            Mark::Link(_) => style
                .patch(colors.accent)
                .add_modifier(Modifier::UNDERLINED),
            Mark::Picture { .. } if is_link => style,
            Mark::Picture { .. } | Mark::Code => style.patch(colors.dim),
            Mark::Emphasis => style.add_modifier(Modifier::ITALIC),
            Mark::Strong => style.add_modifier(Modifier::BOLD),
            Mark::Strike => style.add_modifier(Modifier::CROSSED_OUT),
        })
}

fn text_line(parts: &[Marked], colors: &Colors) -> Line<'static> {
    let is_heading = parts.iter().any(|part| part.s.starts_with(HEADING));
    let spans = parts.iter().map(|part| {
        let text = part.s.replace(HEADING, "").replace(QUOTE, "│");

        Span::styled(text, style_of(part, colors))
    });
    let line = Line::from(spans.collect::<Vec<_>>());

    if is_heading {
        line.style(Style::new().add_modifier(Modifier::BOLD))
    } else {
        line
    }
}

struct Source {
    html: html::Html,
    bases: Arc<Bases>,
}

impl Source {
    fn width_of(&self, url: &str) -> Option<u32> {
        let base = self.bases.pictures.as_ref();
        let written = self
            .html
            .image_widths
            .iter()
            .find(|(address, _)| from_base(base, address) == url);

        written.map(|(_, width)| *width)
    }
}

fn pictures_alone(parts: &[Marked], source: &Source) -> Option<Vec<BodyPicture>> {
    let mut pictures: Vec<BodyPicture> = Vec::new();

    for part in parts.iter().filter(|part| !is_space(part.s)) {
        let (url, nth_in_body) = picture_in(part)?;
        if pictures.iter().all(|picture| picture.url != url) {
            pictures.push(BodyPicture {
                url: url.to_owned(),
                alt: part.s.to_owned(),
                width: source.width_of(url),
                link: link_in(part).map(str::to_owned),
                nth_in_body,
            });
        }
    }

    (!pictures.is_empty()).then_some(pictures)
}

fn block_of(line: &TaggedLine<Vec<Mark>>, source: &Source, colors: &Colors) -> MarkdownBlock {
    let parts: Vec<Marked> = line
        .tagged_strings()
        .map(|part| Marked {
            s: &part.s,
            tag: &part.tag,
        })
        .collect();

    match pictures_alone(&parts, source) {
        Some(pictures) => MarkdownBlock::Pictures(pictures),
        None => MarkdownBlock::Text(text_line(&parts, colors)),
    }
}

fn is_blank(block: &MarkdownBlock) -> bool {
    matches!(block, MarkdownBlock::Text(line) if line.spans.iter().all(|span| is_space(&span.content)))
}

fn without_doubled_gaps(blocks: Vec<MarkdownBlock>) -> Vec<MarkdownBlock> {
    let mut kept: Vec<MarkdownBlock> = Vec::with_capacity(blocks.len());

    for block in blocks {
        if !is_blank(&block) || kept.last().is_some_and(|last| !is_blank(last)) {
            kept.push(block);
        }
    }
    while kept.last().is_some_and(is_blank) {
        kept.pop();
    }

    kept
}

pub fn blocks(markdown: &str, bases: &Bases, width: u16, colors: &Colors) -> Vec<MarkdownBlock> {
    let source = Source {
        html: html::from_markdown(markdown),
        bases: Arc::new(bases.clone()),
    };
    let marking = Marking {
        bases: Arc::clone(&source.bases),
        pictures_seen: Arc::default(),
    };
    let rendered = config::with_decorator(marking)
        .allow_width_overflow()
        .lines_from_read(source.html.text.as_bytes(), usize::from(width.max(10)));

    match rendered {
        Ok(lines) => {
            let blocks = lines.iter().map(|line| block_of(line, &source, colors));
            without_doubled_gaps(blocks.collect())
        }
        Err(_) => markdown
            .lines()
            .map(|line| MarkdownBlock::Text(Line::from(line.to_owned())))
            .collect(),
    }
}

pub fn pictures_in(markdown: &str, bases: &Bases) -> Vec<BodyPicture> {
    blocks(markdown, bases, 100, &Colors::default())
        .into_iter()
        .flat_map(|block| match block {
            MarkdownBlock::Pictures(pictures) => pictures,
            MarkdownBlock::Text(_) => Vec::new(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(markdown: &str) -> Vec<String> {
        blocks(markdown, &Bases::default(), 60, &Colors::default())
            .into_iter()
            .map(|block| match block {
                MarkdownBlock::Text(line) => line.to_string(),
                MarkdownBlock::Pictures(pictures) => pictures
                    .iter()
                    .map(|picture| format!("<{}>", picture.url))
                    .collect(),
            })
            .collect()
    }

    #[test]
    fn markdown_and_html_come_out_without_tags() {
        let body = "## About\n\n<p>&nbsp;</p>\n\n<p>A <strong>mod</strong>.<br>More</p>\n\n- one\n- [two](https://example.org)";

        assert_eq!(
            read(body),
            ["About", "", "A mod.", "More", "- one", "- two"]
        );
    }

    #[test]
    fn pictures_on_a_line_of_their_own_become_a_block() {
        let body = "<p><a href=\"https://a.example\"><img src=\"https://i.example/a.png\" width=\"160\" /></a> <img src=\"https://i.example/b.png\"></p>\n\nsee ![here](https://i.example/c.png) too";
        let found = pictures_in(body, &Bases::default());

        assert_eq!(found.len(), 2);
        assert_eq!(found[0].width, Some(160));
        assert_eq!(found[0].link.as_deref(), Some("https://a.example"));
        assert_eq!(read(body)[2], "see here too");
    }

    #[test]
    fn a_video_written_as_a_picture_shows_its_still() {
        let found = pictures_in(
            "![YouTube](https://www.youtube.com/watch?v=x)",
            &Bases::default(),
        );

        assert_eq!(found[0].url, "https://img.youtube.com/vi/x/mqdefault.jpg");
    }

    #[test]
    fn links_and_pictures_beside_a_readme_are_completed() {
        let at = |address| Some(url::Url::parse(address).unwrap());
        let bases = Bases {
            links: at("https://github.com/o/r/blob/HEAD/"),
            pictures: at("https://raw.githubusercontent.com/o/r/HEAD/"),
        };
        let body = "<img src=\"art/a.png\" width=\"90\">\n\n[guide](docs/guide.md) and [site](https://example.org)";
        let found = pictures_in(body, &bases);

        assert_eq!(
            found[0].url,
            "https://raw.githubusercontent.com/o/r/HEAD/art/a.png"
        );
        assert_eq!(found[0].width, Some(90));
    }

    #[test]
    fn badges_stay_words_and_videos_show_their_still() {
        let body = "[![Discord](https://img.shields.io/badge/discord)](https://d.example)\n\n<iframe src=\"https://www.youtube.com/embed/x\"></iframe>";

        assert_eq!(
            read(body),
            [
                "Discord",
                "",
                "<https://img.youtube.com/vi/x/mqdefault.jpg>",
                "",
                "▶ video on YouTube"
            ]
        );
    }

    #[test]
    fn html_written_with_single_quotes_keeps_its_videos_and_descriptions() {
        let body = "<p><img src='https://i.example/a.png' alt='Requires Fabric'> to run</p>\n\n<iframe src='https://www.youtube.com/embed/x'></iframe>";
        let shown = read(body);

        assert_eq!(shown[0], "Requires Fabric to run");
        assert!(
            shown.contains(&"<https://img.youtube.com/vi/x/mqdefault.jpg>".to_owned()),
            "{shown:?}"
        );
    }
}
