use kdl::{KdlDocument, KdlError, KdlNode};

use crate::{
    kdl::{nodes, spacing},
    line_endings::with_line_endings_of,
    EditError, EntryId, InsertionPoint,
};

pub struct ManifestDraft {
    pub document: KdlDocument,
    indent_unit: String,
}

impl ManifestDraft {
    pub fn parse(text: &str) -> Result<Self, EditError> {
        let document = text
            .parse()
            .map_err(|error: KdlError| EditError::Invalid(error.to_string()))?;

        Ok(Self {
            document,
            indent_unit: spacing::indent_unit(text).to_owned(),
        })
    }

    pub fn written_like(&self, old: &str) -> String {
        with_line_endings_of(old, self.document.to_string())
    }

    pub fn line_mut(&mut self, id: &EntryId) -> Result<&mut KdlNode, EditError> {
        let (path, at) = nodes::block_and_position(id)?;
        let mut block = &mut self.document;
        for index in path {
            block = block
                .nodes_mut()
                .get_mut(index)
                .and_then(|line| line.children_mut().as_mut())
                .ok_or(EditError::NoSuchEntry)?;
        }

        block.nodes_mut().get_mut(at).ok_or(EditError::NoSuchEntry)
    }

    pub fn take_line(&mut self, id: &EntryId) -> Result<KdlNode, EditError> {
        let (path, at) = nodes::block_and_position(id)?;
        let (block, _) = self.block_at(&path)?;
        if at >= block.nodes().len() {
            return Err(EditError::NoSuchEntry);
        }
        let mut line = block.nodes_mut().remove(at);
        let takes_heading = spacing::ends_paragraph(block.nodes().get(at));
        let Some(format) = line.format_mut() else {
            return Ok(line);
        };
        let follows_brace = at == 0 && !path.is_empty();
        let own = spacing::start_of_line(&format.leading, takes_heading, follows_brace);
        let stays: String = format.leading.drain(..own).collect();
        if let Some(next) = block.nodes_mut().get_mut(at).and_then(KdlNode::format_mut) {
            next.leading.insert_str(0, &stays);
        } else if let Some(end) = block.format_mut() {
            end.trailing.insert_str(0, &stays);
        }

        Ok(line)
    }

    pub fn put_line(
        &mut self,
        place: &InsertionPoint,
        mut line: KdlNode,
    ) -> Result<EntryId, EditError> {
        if let InsertionPoint::Into(id) = place {
            spacing::ensure_block(self.line_mut(id)?);
        }
        let (mut path, position) = slot_of(place)?;
        let unit = self.indent_unit.clone();
        let (block, closing) = self.block_at(&path)?;
        let count = block.nodes().len();
        let at = position.unwrap_or(count);
        if at > count {
            return Err(EditError::NoSuchEntry);
        }
        let beside = match place {
            InsertionPoint::Before(_) => at,
            InsertionPoint::After(_) | InsertionPoint::Into(_) | InsertionPoint::End => {
                at.saturating_sub(1)
            }
        };
        let indent = match block.nodes().get(beside) {
            Some(beside) => spacing::indent_of(beside).to_owned(),
            None if path.is_empty() => String::new(),
            None => format!("{closing}{unit}"),
        };
        spacing::reindent(&mut line, &indent);
        match place {
            InsertionPoint::Before(_) => {
                let follows_brace = at == 0 && !path.is_empty();
                spacing::take_leading_from_below(block, at, follows_brace, &mut line);
            }
            InsertionPoint::After(_) => {}
            InsertionPoint::Into(_) | InsertionPoint::End => {
                let closing = (!path.is_empty()).then_some(closing.as_str());
                spacing::take_trailing_of_block(block, &mut line, closing);
            }
        }
        block.nodes_mut().insert(at, line);
        path.push(at);

        Ok(nodes::id_of(&path))
    }

    fn block_at(&mut self, path: &[usize]) -> Result<(&mut KdlDocument, String), EditError> {
        let mut block = &mut self.document;
        let mut closing = String::new();
        spacing::separate_lines(block, None, &self.indent_unit);
        for &index in path {
            let line = block
                .nodes_mut()
                .get_mut(index)
                .ok_or(EditError::NoSuchEntry)?;
            spacing::indent_of(line).clone_into(&mut closing);
            block = line.children_mut().as_mut().ok_or(EditError::NoSuchEntry)?;
            spacing::separate_lines(block, Some(&closing), &self.indent_unit);
        }

        Ok((block, closing))
    }
}

fn slot_of(place: &InsertionPoint) -> Result<(Vec<usize>, Option<usize>), EditError> {
    Ok(match place {
        InsertionPoint::End => (Vec::new(), None),
        InsertionPoint::Into(id) => (nodes::indices(id)?, None),
        InsertionPoint::Before(id) => {
            let (block, position) = nodes::block_and_position(id)?;
            (block, Some(position))
        }
        InsertionPoint::After(id) => {
            let (block, position) = nodes::block_and_position(id)?;
            (block, Some(position + 1))
        }
    })
}
