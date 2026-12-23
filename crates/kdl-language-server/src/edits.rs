use std::ops::Range;

use kdl::KdlValue;
use lsp_types::{
    Command, CompletionItem, CompletionItemKind, CompletionItemLabelDetails, CompletionTextEdit,
    Documentation, InsertTextFormat, MarkupContent, MarkupKind, TextEdit,
};
use mcman_kdl::ValueKind;

use crate::{documents::OpenDocument, Suggestion, SuggestionKind};

pub struct Replacing<'a> {
    pub open: &'a OpenDocument,
    pub typed: Range<usize>,
}

impl Replacing<'_> {
    pub fn item(&self, index: usize, suggestion: Suggestion) -> CompletionItem {
        let written = self
            .open
            .document
            .text
            .get(self.typed.clone())
            .unwrap_or_default();
        let is_quoted = written.starts_with('"');
        let (new_text, is_snippet) = inserted(&suggestion, is_quoted);
        let matches = suggestion.matches.as_deref().unwrap_or(&suggestion.label);
        let quote = if is_quoted { "\"" } else { "" };
        let retriggers = is_snippet && suggestion.kind != SuggestionKind::File;

        CompletionItem {
            filter_text: Some(format!("{quote}{matches}")),
            sort_text: Some(format!("{index:05}")),
            kind: Some(item_kind(suggestion.kind)),
            label_details: suggestion.detail.map(|detail| CompletionItemLabelDetails {
                detail: None,
                description: Some(detail),
            }),
            detail: suggestion.description,
            documentation: suggestion.documentation.map(markdown),
            insert_text_format: is_snippet.then_some(InsertTextFormat::SNIPPET),
            text_edit: Some(CompletionTextEdit::Edit(TextEdit::new(
                self.open.range(&self.typed),
                new_text,
            ))),
            command: retriggers.then(|| Command {
                title: "Suggest".to_owned(),
                command: "editor.action.triggerSuggest".to_owned(),
                arguments: None,
            }),
            label: suggestion.label,
            ..CompletionItem::default()
        }
    }
}

fn inserted(suggestion: &Suggestion, is_quoted: bool) -> (String, bool) {
    if let Some(snippet) = &suggestion.snippet {
        return (snippet.clone(), true);
    }

    let value = &suggestion.value;
    match suggestion.kind {
        SuggestionKind::Folder => (format!("\"{}$0\"", escaped_in_snippet(value)), true),
        _ if value.starts_with('#') => (value.clone(), false),
        _ if is_quoted => (
            format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\"")),
            false,
        ),
        _ => (KdlValue::String(value.clone()).to_string(), false),
    }
}

pub fn property_snippet(name: &str, values: ValueKind) -> String {
    match values {
        ValueKind::Boolean | ValueKind::Number | ValueKind::OneOf(_) => format!("{name}=$0"),
        _ => format!("{name}=\"$0\""),
    }
}

fn escaped_in_snippet(text: &str) -> String {
    text.replace('\\', "\\\\").replace('$', "\\$")
}

fn item_kind(kind: SuggestionKind) -> CompletionItemKind {
    match kind {
        SuggestionKind::Node => CompletionItemKind::KEYWORD,
        SuggestionKind::Property => CompletionItemKind::PROPERTY,
        SuggestionKind::Value => CompletionItemKind::VALUE,
        SuggestionKind::Project => CompletionItemKind::MODULE,
        SuggestionKind::Version => CompletionItemKind::CONSTANT,
        SuggestionKind::File => CompletionItemKind::FILE,
        SuggestionKind::Folder => CompletionItemKind::FOLDER,
    }
}

pub fn markdown(text: String) -> Documentation {
    Documentation::MarkupContent(MarkupContent {
        kind: MarkupKind::Markdown,
        value: text,
    })
}
