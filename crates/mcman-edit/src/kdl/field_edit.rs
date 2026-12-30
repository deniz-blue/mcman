use kdl::{KdlEntry, KdlIdentifier, KdlNode, KdlValue};
use mcman_kdl::{DescribedEntry, KdlNamedNode, Position, ValueKind};
use mcman_model::manifest::TargetMeta;
use miette::SourceSpan;

use crate::{
    kdl::{
        describe,
        draft::{end_of, ManifestDraft},
        fields, nodes,
    },
    EditError, EntryId, InsertionPoint,
};

impl ManifestDraft {
    pub fn set_field(
        &mut self,
        id: &EntryId,
        name: &str,
        value: Option<KdlValue>,
    ) -> Result<(), EditError> {
        if *id == EntryId::of_the_pack() {
            return self.set_pack_field(name, value);
        }
        let chain = nodes::chain(&self.document, id)?;
        let line = chain.last().copied().ok_or(EditError::NoSuchEntry)?;
        let described = describe::of_chain(&chain)
            .map(|description| describe::entries_of(line, &description))
            .unwrap_or_default();
        let position = described
            .iter()
            .find(|entry| entry.entry.name == name)
            .map_or(Position::Property, |entry| entry.position);
        let has_the_property = line.get(name).is_some();
        let is_written = value.is_some();
        let before = self.text.clone();
        match position {
            Position::Argument(index) => self.set_argument(id, index, value)?,
            Position::ArgumentOrProperty(index) if !has_the_property => {
                self.set_argument(id, index, value)?;
            }
            Position::ArgumentOrProperty(_) | Position::Property => {
                self.set_property(id, name, value)?;
            }
        }
        if self.text == before {
            return Ok(());
        }
        let picks_a_kind = described.iter().any(|entry| {
            entry.entry.name == name && matches!(entry.entry.values, ValueKind::Variant)
        });

        self.drop_properties(id, |line, property| {
            if picks_a_kind {
                !property.starts_with("meta:")
            } else {
                !still_applies(line, property, &described)
                    || is_written && cannot_be_written_together(&described, name, property)
            }
        })
    }

    pub fn set_property(
        &mut self,
        id: &EntryId,
        name: &str,
        value: Option<KdlValue>,
    ) -> Result<(), EditError> {
        let line = nodes::node(&self.document, id)?;
        let named: Vec<KdlEntry> = line
            .entries()
            .iter()
            .filter(|entry| is_named(entry, name))
            .cloned()
            .collect();
        let after = line
            .entries()
            .last()
            .map_or_else(|| line.name().span(), KdlEntry::span);

        let Some(value) = value else {
            for entry in named.iter().rev() {
                self.remove_entry(entry)?;
            }

            return Ok(());
        };
        match named.last() {
            Some(entry) => self.change_value(entry, value),
            None => self.add_entry(after, &KdlEntry::new_prop(name, value)),
        }
    }

    fn set_argument(
        &mut self,
        id: &EntryId,
        index: usize,
        value: Option<KdlValue>,
    ) -> Result<(), EditError> {
        let line = nodes::node(&self.document, id)?;
        let found = nodes::argument_entry(line, index).cloned();
        let arguments = line.entries().iter().filter(|entry| entry.name().is_none());
        let count = arguments.clone().count();
        let after = arguments
            .last()
            .map_or_else(|| line.name().span(), KdlEntry::span);

        match (found, value) {
            (Some(entry), Some(value)) => self.change_value(&entry, value),
            (Some(entry), None) => self.remove_entry(&entry),
            (None, Some(value)) if index == count => self.add_entry(after, &KdlEntry::new(value)),
            (None, _) => Ok(()),
        }
    }

    fn change_value(&mut self, entry: &KdlEntry, value: KdlValue) -> Result<(), EditError> {
        let old = entry
            .format()
            .map_or("", |format| format.value_repr.as_str());
        let end = end_of(entry.span());
        let mut written = value.to_string();
        if let KdlValue::String(text) = &value {
            if old.ends_with('"') && !written.ends_with('"') {
                written = format!("\"{text}\"");
            }
        }

        self.replace(end - old.len()..end, &written)
    }

    fn add_entry(&mut self, after: SourceSpan, entry: &KdlEntry) -> Result<(), EditError> {
        let at = end_of(after);

        self.replace(at..at, &format!(" {entry}"))
    }

    pub fn remove_entry(&mut self, entry: &KdlEntry) -> Result<(), EditError> {
        let span = entry.span();
        let from = self.text[..span.offset()]
            .trim_end_matches([' ', '\t'])
            .len();

        self.replace(from..end_of(span), "")
    }

    fn set_pack_field(&mut self, name: &str, value: Option<KdlValue>) -> Result<(), EditError> {
        let root = self.document.nodes();
        let metas = || {
            let lines = root.iter().enumerate();
            lines.filter(|(_, line)| line.name().value() == TargetMeta::NODE_NAME)
        };
        let meta = metas()
            .rfind(|(_, line)| line.get(name).is_some())
            .or_else(|| metas().next())
            .map(|(at, _)| nodes::id_of(&[at]));
        let place = if root.is_empty() {
            InsertionPoint::End
        } else {
            InsertionPoint::Before(nodes::id_of(&[0]))
        };

        if let Some(meta) = meta {
            self.set_property(&meta, name, value)?;
        } else if let Some(value) = value {
            let mut line = KdlNode::new(TargetMeta::NODE_NAME);
            line.push(KdlEntry::new_prop(name, value));
            self.put_line(&place, &line.to_string())?;
        }

        Ok(())
    }

    fn drop_properties(
        &mut self,
        id: &EntryId,
        is_dropped: impl Fn(&KdlNode, &str) -> bool,
    ) -> Result<(), EditError> {
        loop {
            let line = nodes::node(&self.document, id)?;
            let dropped = line
                .entries()
                .iter()
                .filter_map(KdlEntry::name)
                .map(KdlIdentifier::value)
                .find(|name| is_dropped(line, name))
                .map(str::to_owned);
            let Some(name) = dropped else {
                return Ok(());
            };
            self.set_property(id, &name, None)?;
        }
    }
}

fn is_named(entry: &KdlEntry, name: &str) -> bool {
    entry.name().is_some_and(|found| found.value() == name)
}

fn cannot_be_written_together(entries: &[DescribedEntry], one: &str, other: &str) -> bool {
    entries.iter().any(|described| {
        let names = (described.entry.name, described.entry.instead_of);

        names == (one, Some(other)) || names == (other, Some(one))
    })
}

fn still_applies(line: &KdlNode, property: &str, entries: &[DescribedEntry]) -> bool {
    entries
        .iter()
        .find(|entry| entry.entry.name == property)
        .is_none_or(|entry| fields::applies(line, entry, entries))
}
