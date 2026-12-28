use std::{collections::HashMap, ops::Range};

use lsp_server::{ErrorCode, Request, RequestId};
use lsp_types::{
    request::{
        CodeActionRequest, Completion, DocumentLinkRequest, DocumentSymbolRequest,
        FoldingRangeRequest, Formatting, GotoDefinition, HoverRequest, InlayHintRequest,
        Request as _,
    },
    CodeAction, CodeActionKind, CodeActionParams, CompletionList, CompletionParams,
    DocumentFormattingParams, DocumentLink, GotoDefinitionParams, Hover, HoverContents,
    HoverParams, InlayHint, InlayHintLabel, InlayHintParams, InlayHintTooltip, Location,
    MarkupContent, MarkupKind, TextDocumentIdentifier, TextEdit, Uri, WorkspaceEdit,
};
use serde::de::DeserializeOwned;

use crate::{
    completion, documents::OpenDocument, edits::Replacing, hover, outline, paths, server::Server,
    Dialect, Link, Suggestion,
};

impl<D: Dialect> Server<D> {
    pub(super) fn request(&mut self, request: Request) {
        let Request { id, method, params } = request;

        match method.as_str() {
            Completion::METHOD => self.handle(id, params, Self::completion),
            HoverRequest::METHOD => self.handle(id, params, Self::hover),
            InlayHintRequest::METHOD => self.handle(id, params, Self::inlay_hints),
            CodeActionRequest::METHOD => self.handle(id, params, Self::code_actions),
            GotoDefinition::METHOD => self.handle(id, params, Self::definition),
            DocumentLinkRequest::METHOD => self.handle(id, params, Self::document_links),
            DocumentSymbolRequest::METHOD => self.handle(id, params, Self::symbols),
            FoldingRangeRequest::METHOD => self.handle(id, params, Self::folding),
            Formatting::METHOD => self.handle(id, params, Self::formatting),
            _ => self
                .requests
                .refuse(id, ErrorCode::MethodNotFound, "not supported"),
        }
    }

    fn handle<P: DeserializeOwned>(
        &self,
        id: RequestId,
        params: serde_json::Value,
        handler: fn(&Self, RequestId, P),
    ) {
        match serde_json::from_value(params) {
            Ok(params) => handler(self, id, params),
            Err(error) => self
                .requests
                .refuse(id, ErrorCode::InvalidParams, &error.to_string()),
        }
    }

    fn open(&self, id: &RequestId, file: &TextDocumentIdentifier) -> Option<OpenDocument> {
        let open = self.documents.get(&file.uri).cloned();

        if open.is_none() {
            self.requests.answer(id.clone(), ());
        }

        open
    }

    fn completion(&self, id: RequestId, params: CompletionParams) {
        let at = params.text_document_position;
        let Some(open) = self.open(&id, &at.text_document) else {
            return;
        };
        let offset = open.offset(at.position);
        let Some(found) = completion::complete(self.dialect.root(), &open.document, offset) else {
            return self.requests.answer(id, ());
        };
        let dialect = self.dialect.clone();

        self.requests.answer_later(id, async move {
            let mut suggestions = Vec::new();
            let is_incomplete = found.ask.is_some();

            if let Some(place) = &found.ask {
                suggestions = dialect.suggestions(&open.document, place).await;
            }
            suggestions.extend(found.known);
            offer_all_on_a_whole_value(&mut suggestions, &open, &found.typed);

            let replacing = Replacing {
                open: &open,
                typed: found.typed,
            };
            let items = suggestions
                .into_iter()
                .enumerate()
                .map(|(index, suggestion)| replacing.item(index, suggestion))
                .collect();

            CompletionList {
                is_incomplete,
                items,
            }
        });
    }

    fn hover(&self, id: RequestId, params: HoverParams) {
        let at = params.text_document_position_params;
        let Some(open) = self.open(&id, &at.text_document) else {
            return;
        };
        let offset = open.offset(at.position);
        let Some(found) = hover::hover(self.dialect.root(), &open.document, offset) else {
            return self.requests.answer(id, ());
        };
        let dialect = self.dialect.clone();

        self.requests.answer_later(id, async move {
            let mut text = found.text;

            if let Some(place) = &found.ask {
                if let Some(detail) = dialect.hover(&open.document, place).await {
                    text = detail;
                }
            }

            Hover {
                contents: HoverContents::Markup(MarkupContent {
                    kind: MarkupKind::Markdown,
                    value: text,
                }),
                range: Some(open.range(&found.range)),
            }
        });
    }

    fn inlay_hints(&self, id: RequestId, params: InlayHintParams) {
        let InlayHintParams {
            text_document,
            range,
            ..
        } = params;
        let Some(open) = self.open(&id, &text_document) else {
            return;
        };
        let shown = open.offset(range.start)..open.offset(range.end);
        let dialect = self.dialect.clone();

        self.requests.answer_later(id, async move {
            dialect
                .hints(&open.document)
                .await
                .into_iter()
                .filter(|hint| shown.contains(&hint.offset))
                .map(|hint| InlayHint {
                    position: open.position(hint.offset),
                    label: InlayHintLabel::String(hint.label),
                    kind: None,
                    text_edits: None,
                    tooltip: hint.tooltip.map(InlayHintTooltip::String),
                    padding_left: Some(true),
                    padding_right: None,
                    data: None,
                })
                .collect::<Vec<_>>()
        });
    }

    fn formatting(&self, id: RequestId, params: DocumentFormattingParams) {
        let document = params.text_document;
        let Some(open) = self.open(&id, &document) else {
            return;
        };
        let text = &*open.document.text;
        let edits = mcman_kdl::format(text).ok().map(|formatted| {
            let changed = (formatted != text).then(|| edit_into(&open, &formatted));

            Vec::from_iter(changed)
        });

        self.requests.answer(id, edits);
    }

    fn code_actions(&self, id: RequestId, params: CodeActionParams) {
        let Some(open) = self.open(&id, &params.text_document) else {
            return;
        };
        let selected = open.offset(params.range.start)..open.offset(params.range.end);
        let dialect = self.dialect.clone();
        let uri = params.text_document.uri;

        self.requests.answer_later(id, async move {
            dialect
                .actions(&open.document, selected)
                .await
                .into_iter()
                .map(|action| CodeAction {
                    title: action.title,
                    kind: Some(CodeActionKind::QUICKFIX),
                    edit: Some(replaced(&open, uri.clone(), &action.new_text)),
                    ..CodeAction::default()
                })
                .collect::<Vec<_>>()
        });
    }

    fn all_links(&self, open: &OpenDocument) -> Vec<Link> {
        let mut links = paths::links(&self.dialect.root(), &open.document);
        links.extend(self.dialect.links(&open.document));

        links
    }

    fn definition(&self, id: RequestId, params: GotoDefinitionParams) {
        let at = params.text_document_position_params;
        let Some(open) = self.open(&id, &at.text_document) else {
            return;
        };
        let offset = open.offset(at.position);
        let target = self
            .all_links(&open)
            .into_iter()
            .filter(|link| link.target.scheme() == "file")
            .find(|link| link.range.contains(&offset))
            .and_then(|link| link.target.as_str().parse::<Uri>().ok())
            .map(|uri| Location::new(uri, lsp_types::Range::default()));

        self.requests.answer(id, target);
    }

    fn document_links(&self, id: RequestId, params: lsp_types::DocumentLinkParams) {
        let document = params.text_document;
        let Some(open) = self.open(&id, &document) else {
            return;
        };
        let links: Vec<DocumentLink> = self
            .all_links(&open)
            .into_iter()
            .filter_map(|link| {
                Some(DocumentLink {
                    range: open.range(&link.range),
                    target: Some(link.target.as_str().parse().ok()?),
                    tooltip: None,
                    data: None,
                })
            })
            .collect();

        self.requests.answer(id, links);
    }

    fn symbols(&self, id: RequestId, params: lsp_types::DocumentSymbolParams) {
        let document = params.text_document;
        let Some(open) = self.open(&id, &document) else {
            return;
        };

        self.requests.answer(id, outline::symbols(&open));
    }

    fn folding(&self, id: RequestId, params: lsp_types::FoldingRangeParams) {
        let document = params.text_document;
        let Some(open) = self.open(&id, &document) else {
            return;
        };

        self.requests.answer(id, outline::folding(&open));
    }
}

fn offer_all_on_a_whole_value(
    suggestions: &mut [Suggestion],
    open: &OpenDocument,
    typed: &Range<usize>,
) {
    let written = open.document.text.get(typed.clone()).unwrap_or_default();
    let held = written.trim_matches('"');

    if suggestions
        .iter()
        .any(|suggestion| suggestion.value == held)
    {
        for suggestion in suggestions {
            suggestion.matches = Some(held.to_owned());
        }
    }
}

fn replaced(open: &OpenDocument, uri: Uri, new_text: &str) -> WorkspaceEdit {
    #[allow(clippy::mutable_key_type)]
    let changes = HashMap::from([(uri, vec![edit_into(open, new_text)])]);

    WorkspaceEdit::new(changes)
}

fn edit_into(open: &OpenDocument, new_text: &str) -> TextEdit {
    let old = &*open.document.text;
    let start = old
        .char_indices()
        .zip(new_text.chars())
        .find(|((_, before), after)| before != after)
        .map_or(old.len().min(new_text.len()), |((at, _), _)| at);
    let common_end = old[start..]
        .chars()
        .rev()
        .zip(new_text[start..].chars().rev())
        .take_while(|(before, after)| before == after)
        .map(|(before, _)| before.len_utf8())
        .sum::<usize>();

    TextEdit::new(
        open.range(&(start..old.len() - common_end)),
        new_text[start..new_text.len() - common_end].to_owned(),
    )
}
