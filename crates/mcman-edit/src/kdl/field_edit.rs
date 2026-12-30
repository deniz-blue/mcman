use kdl::{KdlEntry, KdlIdentifier, KdlNode, KdlValue};
use mcman_kdl::{DescribedEntry, KdlNamedNode, Position, ValueKind};
use mcman_model::manifest::TargetMeta;

use crate::{
    kdl::{describe, draft::ManifestDraft, fields, nodes, spacing},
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
        set_on_line(self.line_mut(id)?, &described, name, value);

        Ok(())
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
            .map(|(at, _)| at);

        if let Some(at) = meta {
            set_property(&mut self.document.nodes_mut()[at], name, value);
        } else if value.is_some() {
            let place = if root.is_empty() {
                InsertionPoint::End
            } else {
                InsertionPoint::Before(nodes::id_of(&[0]))
            };
            let mut line = spacing::on_its_own_line(KdlNode::new(TargetMeta::NODE_NAME));
            set_property(&mut line, name, value);
            self.put_line(&place, line)?;
        }

        Ok(())
    }
}

fn set_on_line(
    line: &mut KdlNode,
    described: &[DescribedEntry],
    name: &str,
    value: Option<KdlValue>,
) {
    let position = described
        .iter()
        .find(|entry| entry.entry.name == name)
        .map_or(Position::Property, |entry| entry.position);
    let is_written = value.is_some();
    let before = line.clone();
    match position {
        Position::Argument(index) => set_argument(line, index, value),
        Position::ArgumentOrProperty(index) if line.get(name).is_none() => {
            set_argument(line, index, value);
        }
        Position::ArgumentOrProperty(_) | Position::Property => set_property(line, name, value),
    }
    if *line == before {
        return;
    }
    let picks_a_kind = described
        .iter()
        .any(|entry| entry.entry.name == name && matches!(entry.entry.values, ValueKind::Variant));

    drop_properties(line, |line, property| {
        if picks_a_kind {
            !property.starts_with("meta:")
        } else {
            !still_applies(line, property, described)
                || is_written && cannot_be_written_together(described, name, property)
        }
    });
}

pub fn set_property(line: &mut KdlNode, name: &str, value: Option<KdlValue>) {
    let Some(value) = value else {
        while let Some(at) = line
            .entries()
            .iter()
            .position(|entry| is_named(entry, name))
        {
            remove_entry(line, at);
        }
        return;
    };
    match line
        .entries_mut()
        .iter_mut()
        .rev()
        .find(|entry| is_named(entry, name))
    {
        Some(entry) => change_value(entry, value),
        None => line.push(KdlEntry::new_prop(name, value)),
    }
}

fn set_argument(line: &mut KdlNode, index: usize, value: Option<KdlValue>) {
    let arguments: Vec<usize> = line
        .entries()
        .iter()
        .enumerate()
        .filter(|(_, entry)| entry.name().is_none())
        .map(|(at, _)| at)
        .collect();

    match (arguments.get(index), value) {
        (Some(&at), Some(value)) => change_value(&mut line.entries_mut()[at], value),
        (Some(&at), None) => remove_entry(line, at),
        (None, Some(value)) if index == arguments.len() => {
            let at = arguments.last().map_or(0, |last| last + 1);
            line.entries_mut().insert(at, KdlEntry::new(value));
        }
        (None, _) => {}
    }
}

pub fn remove_entry(line: &mut KdlNode, at: usize) {
    let removed = line.entries_mut().remove(at);
    let written_before = removed.format().map(|format| format.leading.as_str());
    let Some(comment) = written_before.filter(|text| !text.trim().is_empty()) else {
        return;
    };
    if let Some(next) = line
        .entries_mut()
        .get_mut(at)
        .and_then(KdlEntry::format_mut)
    {
        next.leading = format!("{comment}{}", next.leading.trim_start_matches(' '));
    } else if let Some(format) = line.format_mut() {
        format
            .before_terminator
            .insert_str(0, comment.trim_end_matches(' '));
    }
}

fn change_value(entry: &mut KdlEntry, value: KdlValue) {
    let was_quoted = entry
        .format()
        .is_some_and(|format| format.value_repr.ends_with('"'));
    let mut written = value.to_string();
    if let KdlValue::String(text) = &value {
        if was_quoted && !written.ends_with('"') {
            written = format!("\"{text}\"");
        }
    }
    entry.set_value(value);
    if let Some(format) = entry.format_mut() {
        format.value_repr = written;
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

fn drop_properties(line: &mut KdlNode, is_dropped: impl Fn(&KdlNode, &str) -> bool) {
    while let Some(name) = line
        .entries()
        .iter()
        .filter_map(KdlEntry::name)
        .map(KdlIdentifier::value)
        .find(|name| is_dropped(line, name))
        .map(str::to_owned)
    {
        set_property(line, &name, None);
    }
}
