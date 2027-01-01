use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};

use html2text::render::{TaggedLine, TextDecorator};
use mcman_editing::project_page::ProjectPage;
use url::Url;

pub const HEADING: char = '\u{E000}';
// html2text takes the byte length of a quote prefix for its width, so it has to be ASCII.
pub const QUOTE: char = '\u{1}';

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Mark {
    #[default]
    Plain,
    Link(String),
    Emphasis,
    Strong,
    Strike,
    Code,
    Picture {
        url: String,
        nth_in_body: usize,
    },
}

#[derive(Clone, Default)]
pub struct Bases {
    pub links: Option<Url>,
    pub pictures: Option<Url>,
}

impl Bases {
    pub fn of(page: &ProjectPage) -> Self {
        let address = |written: &Option<String>| Url::parse(written.as_deref()?).ok();

        Self {
            links: address(&page.project.relative_links_from),
            pictures: address(&page.project.relative_pictures_from),
        }
    }
}

pub fn from_base(base: Option<&Url>, address: &str) -> String {
    let joined = base.and_then(|base| base.join(address).ok());

    joined.map_or_else(|| address.to_owned(), String::from)
}

#[derive(Clone)]
pub struct Marking {
    pub bases: Arc<Bases>,
    pub pictures_seen: Arc<AtomicUsize>,
}

impl TextDecorator for Marking {
    type Annotation = Mark;

    fn decorate_link_start(&mut self, url: &str) -> (String, Mark) {
        let url = from_base(self.bases.links.as_ref(), url);

        (String::new(), Mark::Link(url))
    }

    fn decorate_link_end(&mut self) -> String {
        String::new()
    }

    fn decorate_em_start(&self) -> (String, Mark) {
        (String::new(), Mark::Emphasis)
    }

    fn decorate_em_end(&self) -> String {
        String::new()
    }

    fn decorate_strong_start(&self) -> (String, Mark) {
        (String::new(), Mark::Strong)
    }

    fn decorate_strong_end(&self) -> String {
        String::new()
    }

    fn decorate_strikeout_start(&self) -> (String, Mark) {
        (String::new(), Mark::Strike)
    }

    fn decorate_strikeout_end(&self) -> String {
        String::new()
    }

    fn decorate_code_start(&self) -> (String, Mark) {
        (String::new(), Mark::Code)
    }

    fn decorate_code_end(&self) -> String {
        String::new()
    }

    fn decorate_preformat_first(&self) -> Mark {
        Mark::Code
    }

    fn decorate_preformat_cont(&self) -> Mark {
        Mark::Code
    }

    fn decorate_image(&mut self, src: &str, title: &str) -> (String, Mark) {
        let src = from_base(self.bases.pictures.as_ref(), src);

        let nth_in_body = self.pictures_seen.fetch_add(1, Ordering::Relaxed);

        (
            title.trim().to_owned(),
            Mark::Picture {
                url: src,
                nth_in_body,
            },
        )
    }

    fn header_prefix(&self, _level: usize) -> String {
        HEADING.to_string()
    }

    fn quote_prefix(&self) -> String {
        format!("{QUOTE} ")
    }

    fn unordered_item_prefix(&self) -> String {
        "- ".to_owned()
    }

    fn ordered_item_prefix(&self, number: i64) -> String {
        format!("{number}. ")
    }

    fn make_subblock_decorator(&self) -> Self {
        self.clone()
    }

    fn finalise(&mut self, _urls: Vec<String>) -> Vec<TaggedLine<Mark>> {
        Vec::new()
    }
}
