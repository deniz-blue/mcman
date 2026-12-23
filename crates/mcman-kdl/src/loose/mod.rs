use std::ops::Range;

mod lexer;
mod parser;

pub use lexer::{tokens, Token, TokenKind};

#[derive(Clone, Debug, Default)]
pub struct LooseDocument {
    pub nodes: Vec<LooseNode>,
    pub stray_closes: Vec<Range<usize>>,
    pub unterminated: Vec<Token>,
}

#[derive(Clone, Debug)]
pub struct LooseNode {
    pub name: LooseWord,
    pub entries: Vec<LooseEntry>,
    pub block: Option<LooseBlock>,
    pub header_end: usize,
    pub range: Range<usize>,
    pub disabled: bool,
}

#[derive(Clone, Debug)]
pub struct LooseBlock {
    pub open: usize,
    pub close: Option<usize>,
    pub nodes: Vec<LooseNode>,
}

#[derive(Clone, Debug)]
pub struct LooseEntry {
    pub key: Option<LooseWord>,
    pub value: Option<LooseWord>,
    pub range: Range<usize>,
    pub disabled: bool,
}

#[derive(Clone, Debug)]
pub struct LooseWord {
    pub text: String,
    pub range: Range<usize>,
    pub quoted: bool,
}

impl LooseDocument {
    pub fn parse(text: &str) -> Self {
        parser::parse(text)
    }

    pub fn walk(&self) -> Vec<(Vec<&LooseNode>, &LooseNode)> {
        fn visit<'a>(
            nodes: &'a [LooseNode],
            ancestors: &[&'a LooseNode],
            found: &mut Vec<(Vec<&'a LooseNode>, &'a LooseNode)>,
        ) {
            for node in nodes {
                found.push((ancestors.to_vec(), node));
                let inner: Vec<_> = ancestors.iter().copied().chain([node]).collect();
                visit(node.children(), &inner, found);
            }
        }

        let mut found = Vec::new();
        visit(&self.nodes, &[], &mut found);

        found
    }

    pub fn unclosed_blocks(&self) -> Vec<usize> {
        self.walk()
            .into_iter()
            .filter_map(|(_, node)| node.block.as_ref())
            .filter(|block| block.close.is_none())
            .map(|block| block.open)
            .collect()
    }
}

impl LooseNode {
    pub fn children(&self) -> &[LooseNode] {
        self.block.as_ref().map_or(&[], |block| &block.nodes)
    }

    pub fn arguments(&self) -> impl Iterator<Item = &LooseWord> {
        self.entries
            .iter()
            .filter(|entry| entry.key.is_none() && !entry.disabled)
            .filter_map(|entry| entry.value.as_ref())
    }

    pub fn argument(&self, index: usize) -> Option<&LooseWord> {
        self.arguments().nth(index)
    }

    pub fn property(&self, name: &str) -> Option<&LooseEntry> {
        self.entries
            .iter()
            .find(|entry| !entry.disabled && entry.key.as_ref().is_some_and(|key| key.text == name))
    }

    pub fn property_text(&self, name: &str) -> Option<&str> {
        let value = self.property(name)?.value.as_ref()?;

        Some(&value.text)
    }

    pub fn argument_or_property_text(&self, index: usize, name: &str) -> Option<&str> {
        self.property_text(name)
            .or_else(|| self.argument(index).map(|word| word.text.as_str()))
    }
}
