//! An ordered, single-root mind map. Subtrees are contiguous in preorder.
//! IDs outlive reordering. Layout, selection and editing drafts are view state.
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const MAX_NODES: usize = 1024;
pub const MAX_DEPTH: usize = 32;
pub const MAX_CHARS: usize = 512;
const MAX_TEXT_BYTES: usize = 256 * 1024;
pub const ROOT: u32 = 1;
pub const DEFAULT_TOPIC: &str = "Central topic";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Node {
    pub id: u32,
    pub parent: Option<u32>,
    pub text: String,
    #[serde(default)]
    pub collapsed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Tree(Vec<Node>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    Child,
    Before,
    After,
}
impl Placement {
    pub fn id(self) -> &'static str {
        match self {
            Self::Child => "child",
            Self::Before => "before",
            Self::After => "after",
        }
    }
}

pub(crate) fn check_text(text: &str) -> Result<(), &'static str> {
    if text.trim().is_empty()
        || text.chars().any(char::is_control)
        || text.chars().count() > MAX_CHARS
    {
        return Err("Topic text needs 1–512 characters on a single line.");
    }
    Ok(())
}

impl Tree {
    pub(crate) fn new(text: &str) -> Self {
        Self(vec![Node {
            id: ROOT,
            parent: None,
            text: text.into(),
            collapsed: false,
        }])
    }

    pub fn nodes(&self) -> &[Node] {
        &self.0
    }

    pub fn node(&self, id: u32) -> Option<&Node> {
        self.0.iter().find(|node| node.id == id)
    }

    pub(crate) fn validate(&self, next_id: u32) -> Result<(), &'static str> {
        if self.0.is_empty() || self.0.len() > MAX_NODES || self.0[0].id != ROOT {
            return Err("A map needs a root with ID 1 and at most 1024 topics.");
        }
        let mut ids = HashSet::new();
        let mut ancestors = Vec::new();
        let mut bytes = 0;
        for (i, node) in self.0.iter().enumerate() {
            if node.id == 0 || node.id >= next_id || !ids.insert(node.id) {
                return Err("Invalid or duplicate topic ID.");
            }
            if (i == 0) != node.parent.is_none() {
                return Err("A map must have exactly one root.");
            }
            while ancestors.last().copied() != node.parent {
                ancestors
                    .pop()
                    .ok_or("Topics must follow their parents in tree order.")?;
            }
            if ancestors.len() > MAX_DEPTH {
                return Err("Branches can be at most 32 levels deep.");
            }
            ancestors.push(node.id);
            check_text(&node.text)?;
            bytes += node.text.len();
            if bytes > MAX_TEXT_BYTES {
                return Err("Topic text exceeds 256 KiB.");
            }
            if node.collapsed && !self.has_children(i) {
                return Err("Only a branch with children can be collapsed.");
            }
        }
        Ok(())
    }

    fn index(&self, id: u32) -> Result<usize, &'static str> {
        self.0
            .iter()
            .position(|node| node.id == id)
            .ok_or("Topic not found.")
    }

    pub fn has_children(&self, index: usize) -> bool {
        self.0
            .get(index.saturating_add(1))
            .is_some_and(|next| next.parent == Some(self.0[index].id))
    }

    // On a validated tree a branch ends at the first node with a parent
    // outside that branch, even when some descendants are folded away.
    pub fn branch(&self, id: u32) -> Result<std::ops::Range<usize>, &'static str> {
        let start = self.index(id)?;
        let mut members = HashSet::from([id]);
        let mut end = start + 1;
        while let Some(node) = self.0.get(end) {
            if !node.parent.is_some_and(|p| members.contains(&p)) {
                break;
            }
            members.insert(node.id);
            end += 1;
        }
        Ok(start..end)
    }

    fn insertion(
        &mut self,
        target: u32,
        placement: Placement,
    ) -> Result<(usize, u32), &'static str> {
        let i = self.index(target)?;
        let parent = match placement {
            Placement::Child => {
                self.0[i].collapsed = false;
                target
            }
            _ => self.0[i]
                .parent
                .ok_or("The central topic cannot have siblings.")?,
        };
        let offset = if placement == Placement::Before {
            i
        } else {
            self.branch(target)?.end
        };
        Ok((offset, parent))
    }

    pub(crate) fn add(
        &mut self,
        id: u32,
        target: u32,
        placement: Placement,
        text: String,
    ) -> Result<(), &'static str> {
        let (offset, parent) = self.insertion(target, placement)?;
        self.0.insert(
            offset,
            Node {
                id,
                parent: Some(parent),
                text,
                collapsed: false,
            },
        );
        Ok(())
    }

    pub(crate) fn rename(&mut self, id: u32, text: String) -> Result<(), &'static str> {
        let i = self.index(id)?;
        self.0[i].text = text;
        Ok(())
    }

    pub(crate) fn collapse(&mut self, id: u32, collapsed: bool) -> Result<(), &'static str> {
        let i = self.index(id)?;
        self.0[i].collapsed = collapsed;
        Ok(())
    }

    pub(crate) fn delete(&mut self, id: u32) -> Result<u32, &'static str> {
        let range = self.branch(id)?;
        let parent = self.0[range.start]
            .parent
            .ok_or("The central topic cannot be deleted.")?;
        self.0.drain(range);
        let i = self.index(parent)?;
        if !self.has_children(i) {
            self.0[i].collapsed = false;
        }
        Ok(parent)
    }

    pub(crate) fn relocate(
        &mut self,
        id: u32,
        target: u32,
        placement: Placement,
    ) -> Result<(), &'static str> {
        if id == ROOT {
            return Err("The central topic cannot move.");
        }
        let range = self.branch(id)?;
        if range.contains(&self.index(target)?) {
            return Err("Cannot move a topic into its own branch.");
        }
        let mut branch: Vec<_> = self.0.drain(range).collect();
        let old_parent = self.index(branch[0].parent.unwrap())?;
        if !self.has_children(old_parent) {
            self.0[old_parent].collapsed = false;
        }
        // Resolve the destination after removal so forward moves and moves
        // relative to an ancestor use the final sibling indices.
        let (offset, parent) = self.insertion(target, placement)?;
        branch[0].parent = Some(parent);
        self.0.splice(offset..offset, branch);
        Ok(())
    }
}
