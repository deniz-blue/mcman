use std::collections::HashMap;

use pulldown_cmark::{html, Options, Parser};

pub struct Html {
    pub text: String,
    pub image_widths: HashMap<String, u32>,
}

pub fn from_markdown(markdown: &str) -> Html {
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let mut written = String::new();
    html::push_html(&mut written, Parser::new_ext(markdown, options));
    let text = with_alt_texts(&with_videos_shown(&written));

    Html {
        image_widths: image_widths(&text),
        text,
    }
}

fn tags<'a>(html: &'a str, name: &str) -> impl Iterator<Item = (usize, &'a str)> {
    let opening = format!("<{name}");

    html.match_indices(&opening)
        .map(|(at, _)| at)
        .collect::<Vec<_>>()
        .into_iter()
        .filter_map(move |at| {
            let end = at + html[at..].find('>')?;

            Some((at, &html[at..=end]))
        })
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let start = tag.find(&format!(" {name}=\""))? + name.len() + 3;
    let value = &tag[start..start + tag[start..].find('"')?];

    Some(value.replace("&amp;", "&"))
}

fn image_widths(html: &str) -> HashMap<String, u32> {
    tags(html, "img")
        .filter_map(|(_, tag)| {
            let width = attribute(tag, "width")?;

            Some((attribute(tag, "src")?, width.parse().ok()?))
        })
        .collect()
}

// html2text drops a link whose only content is an image without alt text.
fn with_alt_texts(html: &str) -> String {
    let mut rewritten = String::with_capacity(html.len());
    let mut copied = 0;

    for (at, tag) in tags(html, "img") {
        if attribute(tag, "alt").is_some_and(|alt| !alt.trim().is_empty()) {
            continue;
        }
        rewritten.push_str(&html[copied..at]);
        rewritten.push_str(
            &tag.replacen("<img", "<img alt=\"🖼\"", 1)
                .replace(" alt=\"\"", ""),
        );
        copied = at + tag.len();
    }
    rewritten.push_str(&html[copied..]);

    rewritten
}

fn youtube_video(address: &str) -> Option<&str> {
    let (site, path) = address
        .split_once("/embed/")
        .or_else(|| address.split_once("/watch?v="))?;
    let id = path.split(['?', '/', '&']).next()?;

    (site.contains("youtube") && !id.is_empty()).then_some(id)
}

fn video(address: &str) -> String {
    match youtube_video(address) {
        Some(id) => {
            let watch = format!("https://www.youtube.com/watch?v={id}");
            let still = format!("https://img.youtube.com/vi/{id}/mqdefault.jpg");

            format!(
                "<p><a href=\"{watch}\"><img src=\"{still}\" alt=\"▶\" width=\"320\"></a></p>\
                 <p><a href=\"{watch}\">▶ video on YouTube</a></p>"
            )
        }
        None => format!("<p><a href=\"{address}\">▶ {address}</a></p>"),
    }
}

fn with_each_replaced(html: &str, name: &str, instead: fn(&str) -> Option<String>) -> String {
    let mut rewritten = String::with_capacity(html.len());
    let mut copied = 0;

    for (at, tag) in tags(html, name) {
        let Some(replacement) = attribute(tag, "src").and_then(|address| instead(&address)) else {
            continue;
        };
        rewritten.push_str(&html[copied..at]);
        rewritten.push_str(&replacement);
        copied = at + tag.len();
    }
    rewritten.push_str(&html[copied..]);

    rewritten
}

// Hangar embeds a video by writing its watch page as a picture.
fn with_videos_shown(html: &str) -> String {
    let framed = with_each_replaced(html, "iframe", |address| Some(video(address)));

    with_each_replaced(&framed, "img", |address| {
        youtube_video(address).map(|_| video(address))
    })
}
