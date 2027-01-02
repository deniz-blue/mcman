use kdl::{KdlEntry, KdlIdentifier, KdlNode, KdlValue};
use mcman_kdl::{DescribedEntry, KdlNamedNode, Position, ValueKind};
use mcman_model::manifest::TargetMeta;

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
        value: Option<&str>,
    ) -> Result<(), EditError> {
        if *id == EntryId::of_the_pack() {
            return self.set_pack_field(name, value.map(KdlValue::from));
        }
        let chain = nodes::chain(&self.document, id)?;
        let line = chain.last().copied().ok_or(EditError::NoSuchEntry)?;
        let described = describe::of_chain(&chain)
            .map(|description| describe::entries_of(line, &description))
            .unwrap_or_default();
        let on_this_line = described.iter().find(|entry| entry.entry.name == name);
        let position = on_this_line.map_or(Position::Property, |entry| entry.position);
        let values = on_this_line.map_or(ValueKind::Text, |entry| entry.entry.values);
        let value = value
            .map(|text| fields::value_of(name, text, values))
            .transpose()?;
        if fields::entry_of(line, name, position).map(KdlEntry::value) == value.as_ref() {
            return Ok(());
        }
        let is_written = value.is_some();
        self.set_entry(id, name, position, value)?;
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

    pub fn set_entry(
        &mut self,
        id: &EntryId,
        name: &str,
        position: Position,
        value: Option<KdlValue>,
    ) -> Result<(), EditError> {
        let line = nodes::node(&self.document, id)?;
        match (fields::entry_of(line, name, position).cloned(), value) {
            (Some(entry), Some(value)) => {
                let end = end_of(entry.span());
                let old = entry.format().map_or(0, |format| format.value_repr.len());

                self.replace(end - old..end, &value.to_string())
            }
            (Some(entry), None) if entry.name().is_some() => self.remove_properties(id, name),
            (Some(entry), None) => self.remove_entry(&entry),
            (None, Some(value)) => self.add_entry(id, name, position, value),
            (None, None) => Ok(()),
        }
    }

    fn add_entry(
        &mut self,
        id: &EntryId,
        name: &str,
        position: Position,
        value: KdlValue,
    ) -> Result<(), EditError> {
        let line = nodes::node(&self.document, id)?;
        let (after, entry) = match position {
            Position::Argument(index) | Position::ArgumentOrProperty(index)
                if index == 0 || line.entry(index - 1).is_some() =>
            {
                let previous = index.checked_sub(1).and_then(|at| line.entry(at));
                (previous, KdlEntry::new(value))
            }
            Position::Argument(_) => return Err(EditError::Unsupported),
            Position::Property | Position::ArgumentOrProperty(_) => {
                (line.entries().last(), KdlEntry::new_prop(name, value))
            }
        };
        let at = end_of(after.map_or_else(|| line.name().span(), KdlEntry::span));

        self.replace(at..at, &format!(" {entry}"))
    }

    fn remove_properties(&mut self, id: &EntryId, name: &str) -> Result<(), EditError> {
        while let Some(entry) = nodes::node(&self.document, id)?.entry(name).cloned() {
            self.remove_entry(&entry)?;
        }

        Ok(())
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
            InsertionPoint::InFolder("")
        } else {
            InsertionPoint::Before(nodes::id_of(&[0]))
        };

        if let Some(meta) = meta {
            self.set_entry(&meta, name, Position::Property, value)?;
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
            self.remove_properties(id, &name)?;
        }
    }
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
