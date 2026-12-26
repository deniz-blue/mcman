use std::collections::HashMap;

use lol_html::{
    element,
    html_content::{ContentType, Element},
    rewrite_str, RewriteStrSettings,
};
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

    with_images_described(&with_videos_shown(&written))
}

fn attribute(element: &Element, name: &str) -> Option<String> {
    let value = element.get_attribute(name)?;

    Some(value.replace("&amp;", "&"))
}

// html2text drops a link whose only content is an image without alt text.
fn with_images_described(html: &str) -> Html {
    let mut image_widths = HashMap::new();
    let settings =
        RewriteStrSettings::new().append_element_content_handler(element!("img", |image| {
            if attribute(image, "alt").is_none_or(|alt| alt.trim().is_empty()) {
                image.set_attribute("alt", "🖼")?;
            }
            let width = attribute(image, "width").and_then(|width| width.parse().ok());
            if let (Some(source), Some(width)) = (attribute(image, "src"), width) {
                image_widths.insert(source, width);
            }

            Ok(())
        }));
    let text = rewrite_str(html, settings).unwrap_or_else(|_| html.to_owned());

    Html { text, image_widths }
}

fn youtube_video(address: &str) -> Option<&str> {
    let (site, path) = address
        .split_once("/embed/")
        .or_else(|| address.split_once("/watch?v="))?;
    let id = path.split(['?', '/', '&']).next()?;

    (site.contains("youtube") && !id.is_empty()).then_some(id)
}

fn video(address: &str) -> String {
    let address = address.replace('"', "&quot;");

    match youtube_video(&address) {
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

// Hangar embeds a video by writing its watch page as a picture.
fn with_videos_shown(html: &str) -> String {
    let settings = RewriteStrSettings::new()
        .append_element_content_handler(element!("iframe[src]", |frame| {
            let address = frame.get_attribute("src").unwrap_or_default();
            frame.replace(&video(&address), ContentType::Html);

            Ok(())
        }))
        .append_element_content_handler(element!("img[src]", |image| {
            let address = image.get_attribute("src").unwrap_or_default();
            if youtube_video(&address).is_some() {
                image.replace(&video(&address), ContentType::Html);
            }

            Ok(())
        }));

    rewrite_str(html, settings).unwrap_or_else(|_| html.to_owned())
}
