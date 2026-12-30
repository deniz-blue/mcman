use std::mem;

use kdl::{KdlDocument, KdlError, KdlNode};
use mcman_kdl::loose::{tokens, TokenKind};
use mcman_model::manifest::ReadManifest;

use crate::{kdl::nodes, line_endings::with_line_endings_of, EditError, EntryId, InsertionPoint};

#[derive(Clone, Copy)]
pub enum CommentsAbove {
    Stay,
    Move,
}

pub struct ManifestDraft {
    pub document: KdlDocument,
    indent: String,
}

impl ManifestDraft {
    pub fn of(read: &ReadManifest) -> Result<Self, EditError> {
        if let Some(error) = &read.syntax_error {
            return Err(EditError::Invalid(error.message.clone()));
        }

        Ok(Self {
            document: read.document.clone(),
            indent: indent_unit(&read.document).to_owned(),
        })
    }

    pub fn written_like(&self, old: &str) -> String {
        with_line_endings_of(old, self.document.to_string())
    }

    pub fn line_mut(&mut self, id: &EntryId) -> Result<&mut KdlNode, EditError> {
        let (path, at) = nodes::block_and_position(id)?;

        self.block_mut(&path)?
            .nodes_mut()
            .get_mut(at)
            .ok_or(EditError::NoSuchEntry)
    }

    pub fn cut(&mut self, id: &EntryId, comments: CommentsAbove) -> Result<KdlNode, EditError> {
        let (path, at) = nodes::block_and_position(id)?;
        let block = self.block_mut(&path)?;
        if at >= block.nodes().len() {
            return Err(EditError::NoSuchEntry);
        }
        let mut line = block.nodes_mut().remove(at);
        let ended_its_line = ends_line(&line);
        let Some(format) = line.format_mut() else {
            return Ok(line);
        };
        let written_up_to = format.leading.trim_end_matches([' ', '\t']).len();
        let indent = format.leading[written_up_to..].to_owned();
        let follows_brace = at == 0 && !path.is_empty();
        let staying = staying_length(&format.leading, follows_brace, comments);
        let above: String = format.leading.drain(..staying).collect();

        if let Some(spacing) = spacing_before(block, at) {
            if ended_its_line {
                spacing.insert_str(0, &above);
            } else {
                *spacing = format!("{above}{indent}{}", spacing.trim_start());
            }
        }
        if ended_its_line && !above.contains('\n') {
            if let Some(before) = at.checked_sub(1) {
                end_line(&mut block.nodes_mut()[before]);
            }
        }

        Ok(line)
    }

    pub fn put_line(
        &mut self,
        place: &InsertionPoint,
        line: KdlNode,
    ) -> Result<EntryId, EditError> {
        let (mut path, at, pushes_down) = self.spot(place)?;
        let depth = path.len();
        let one_line_owner = self.outermost_one_line_owner(&path);
        let mut line = formatted(&line, &self.indent, depth)?;
        let indent = self.indent.clone();
        let block = self.block_mut(&path)?;
        let at = at.unwrap_or(block.nodes().len());
        if at > block.nodes().len() {
            return Err(EditError::NoSuchEntry);
        }

        if block.nodes().is_empty() {
            move_comments_of_empty_block(block, &mut line);
        }
        if at > 0 && !ends_line(&block.nodes()[at - 1]) {
            end_line(&mut block.nodes_mut()[at - 1]);
            let depth_after = if at < block.nodes().len() {
                depth
            } else {
                depth.saturating_sub(1)
            };
            if let Some(spacing) = spacing_before(block, at) {
                start_new_line(spacing, &indent.repeat(depth_after));
            }
        }
        if pushes_down {
            if let Some(spacing) = spacing_before(block, at) {
                let follows_brace = at == 0 && depth > 0;
                let staying = staying_length(spacing, follows_brace, CommentsAbove::Move);
                let above: String = spacing.drain(..staying).collect();
                prepend(&mut line, &above);
            }
        }
        block.nodes_mut().insert(at, line);
        path.push(at);
        if let Some(length) = one_line_owner {
            self.format_line(&path[..length])?;
        }

        Ok(nodes::id_of(&path))
    }

    fn spot(
        &mut self,
        place: &InsertionPoint,
    ) -> Result<(Vec<usize>, Option<usize>, bool), EditError> {
        Ok(match place {
            InsertionPoint::End => (Vec::new(), None, false),
            InsertionPoint::Into(id) => {
                self.line_mut(id)?.ensure_children();
                (nodes::indices(id)?, None, false)
            }
            InsertionPoint::Before(id) => {
                let (path, at) = nodes::block_and_position(id)?;
                (path, Some(at), true)
            }
            InsertionPoint::After(id) => {
                let (path, at) = nodes::block_and_position(id)?;
                (path, Some(at + 1), false)
            }
        })
    }

    fn outermost_one_line_owner(&self, path: &[usize]) -> Option<usize> {
        (1..=path.len())
            .rev()
            .take_while(|&length| {
                let owner = nodes::node(&self.document, &nodes::id_of(&path[..length]));

                owner
                    .ok()
                    .and_then(KdlNode::children)
                    .is_some_and(is_empty_or_on_one_line)
            })
            .last()
    }

    fn format_line(&mut self, path: &[usize]) -> Result<(), EditError> {
        let depth = path.len() - 1;
        let follows_brace = depth > 0 && path[depth] == 0;
        let indent = self.indent.clone();
        let line = self.line_mut(&nodes::id_of(path))?;
        let mut above = String::new();
        if let Some(format) = line.format_mut() {
            let staying = staying_length(&format.leading, follows_brace, CommentsAbove::Move);
            above = format.leading.drain(..staying).collect();
        }
        *line = formatted(line, &indent, depth)?;
        prepend(line, &above);

        Ok(())
    }

    fn block_mut(&mut self, path: &[usize]) -> Result<&mut KdlDocument, EditError> {
        let mut block = &mut self.document;
        for &index in path {
            block = block
                .nodes_mut()
                .get_mut(index)
                .and_then(|line| line.children_mut().as_mut())
                .ok_or(EditError::NoSuchEntry)?;
        }

        Ok(block)
    }
}

fn indent_unit(document: &KdlDocument) -> &str {
    let nested = document.nodes().iter().flat_map(nodes::children);
    let mut indents = nested.filter_map(|line| {
        let (_, indented) = line.format()?.leading.rsplit_once('\n')?;
        let width = indented.len() - indented.trim_start_matches([' ', '\t']).len();

        (width > 0).then(|| &indented[..width])
    });

    indents.next().unwrap_or("\t")
}

fn formatted(line: &KdlNode, indent: &str, depth: usize) -> Result<KdlNode, EditError> {
    let text = mcman_kdl::format_at_depth(&line.to_string(), indent, depth)
        .map_err(|error| EditError::Invalid(error.to_string()))?;
    let document: KdlDocument = text
        .parse()
        .map_err(|error: KdlError| EditError::Invalid(error.to_string()))?;

    document.into_iter().next().ok_or(EditError::NoSuchEntry)
}

fn staying_length(spacing: &str, follows_brace: bool, comments: CommentsAbove) -> usize {
    let (mut staying, mut depth) = (0, 0_usize);
    let (mut line_is_blank, mut on_brace_line) = (true, follows_brace);

    for token in tokens(spacing) {
        match token.kind {
            TokenKind::Space => {}
            TokenKind::Newline => {
                let splits_here = match comments {
                    CommentsAbove::Stay => true,
                    CommentsAbove::Move => line_is_blank || on_brace_line,
                };
                if splits_here && depth == 0 {
                    staying = token.range.end;
                }
                (line_is_blank, on_brace_line) = (true, false);
            }
            kind => {
                line_is_blank = false;
                depth += usize::from(kind == TokenKind::Open);
                depth = depth.saturating_sub(usize::from(kind == TokenKind::Close));
            }
        }
    }

    staying
}

fn spacing_before(block: &mut KdlDocument, at: usize) -> Option<&mut String> {
    if at < block.nodes().len() {
        block.nodes_mut()[at]
            .format_mut()
            .map(|format| &mut format.leading)
    } else {
        block.format_mut().map(|format| &mut format.trailing)
    }
}

fn move_comments_of_empty_block(block: &mut KdlDocument, line: &mut KdlNode) {
    let Some(format) = block.format_mut() else {
        return;
    };
    let mut above = mem::take(&mut format.leading) + &mem::take(&mut format.trailing);
    above.truncate(above.trim_end_matches([' ', '\t']).len());
    if !above.is_empty() && !above.ends_with('\n') {
        above.push('\n');
    }
    prepend(line, &above);
}

fn is_empty_or_on_one_line(block: &KdlDocument) -> bool {
    block.nodes().is_empty() || !block.to_string().contains('\n')
}

fn ends_line(line: &KdlNode) -> bool {
    line.format()
        .is_some_and(|format| format.terminator.ends_with('\n'))
}

fn end_line(line: &mut KdlNode) {
    if !ends_line(line) {
        if let Some(format) = line.format_mut() {
            format.terminator.push('\n');
        }
    }
}

fn start_new_line(spacing: &mut String, indent: &str) {
    let rest = spacing.trim_start_matches([' ', '\t', '\r']);

    *spacing = match rest.strip_prefix('\n') {
        Some(below) => below.to_owned(),
        None => format!("{indent}{rest}"),
    };
}

fn prepend(line: &mut KdlNode, above: &str) {
    if let Some(format) = line.format_mut() {
        format.leading.insert_str(0, above);
    }
}
