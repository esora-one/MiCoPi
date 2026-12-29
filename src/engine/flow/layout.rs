//! Geometry in topic units. Each visible leaf occupies one row. A branch
//! spans its outer children. Canvas and export share the same map units.
use super::*;

pub const STEP_X: i32 = 264;
pub const STEP_Y: i32 = 80;
pub const WIDTH: f32 = 192.;
pub const HEIGHT: f32 = 52.;
pub const FONT: f32 = 15.;

pub struct Topic {
    pub center: Position,
    pub id: u32,
    pub source: usize,
    pub parent: Option<usize>,
    pub column: i32,
    pub row: f32,
    pub branch: u32,
    pub children: usize,
    leaves: usize,
    first: Option<usize>,
    last: Option<usize>,
}

pub fn arrange(tree: &Tree, balanced: bool) -> Vec<Topic> {
    let mut items: Vec<Topic> = Vec::with_capacity(tree.nodes().len());
    let mut ancestors: Vec<(u32, Option<usize>)> = Vec::new();
    let mut branches = Vec::new();
    let mut branch = ROOT;
    for (source, node) in tree.nodes().iter().enumerate() {
        while ancestors
            .last()
            .is_some_and(|(id, _)| Some(*id) != node.parent)
        {
            ancestors.pop();
        }
        let depth = ancestors.len();
        let parent = ancestors.last().and_then(|(_, index)| *index);
        let i = items.len();
        // Keep folded ancestors on the stack, but never allocate layout
        // slots or pointer targets for descendants hidden by a fold.
        if depth > 0 && parent.is_none() {
            ancestors.push((node.id, None));
            continue;
        }
        ancestors.push((node.id, (!node.collapsed).then_some(i)));
        if depth == 1 {
            branch = node.id;
            branches.push(i);
        }
        if let Some(p) = parent {
            let owner = &mut items[p];
            owner.first.get_or_insert(i);
            owner.last = Some(i);
            owner.children += 1;
        }
        items.push(Topic {
            center: Position { x: 0, y: 0 },
            id: node.id,
            source,
            parent,
            column: depth as i32,
            row: 0.,
            // Color follows the first-level topic across sibling reorders.
            branch,
            children: 0,
            leaves: 0,
            first: None,
            last: None,
        });
    }
    for i in (0..items.len()).rev() {
        let weight = items[i].leaves.max(1);
        items[i].leaves = weight;
        if let Some(p) = items[i].parent {
            items[p].leaves += weight;
        }
    }
    // A contiguous split preserves sibling order on each side, including
    // after a before/after drop. Prefer the larger half on the right on ties.
    let total = items[0].leaves;
    let mut right = total;
    let mut split = branches.len();
    if balanced && branches.len() > 1 {
        let mut prefix = 0;
        for (i, &branch) in branches.iter().enumerate().take(branches.len() - 1) {
            prefix += items[branch].leaves;
            if (prefix * 2).abs_diff(total) <= (right * 2).abs_diff(total) {
                right = prefix;
                split = i + 1;
            }
        }
    }
    let mut y = [
        (1. - right as f32) * 0.5,
        (1. - (total - right) as f32) * 0.5,
    ];
    let first_left = branches.get(split).copied().unwrap_or(items.len());
    for (i, item) in items.iter_mut().enumerate().skip(1) {
        let side = usize::from(i >= first_left);
        if side == 1 {
            item.column *= -1;
        }
        if item.children == 0 {
            item.row = y[side];
            y[side] += 1.;
        }
    }
    for i in (1..items.len()).rev() {
        if let (Some(first), Some(last)) = (items[i].first, items[i].last) {
            items[i].row = (items[first].row + items[last].row) * 0.5;
        }
    }
    if split == branches.len() && !branches.is_empty() {
        items[0].row = (items[branches[0]].row + items[*branches.last().unwrap()].row) * 0.5;
    }
    for item in &mut items {
        item.center = Position {
            x: item.column * STEP_X,
            y: (item.row * STEP_Y as f32).round() as i32,
        };
    }
    items
}

impl Topic {
    pub fn size(&self) -> [f32; 2] {
        topic_size(self.id)
    }
}

/// Arrangement and snapping use the same outer edges as the renderer.
pub(super) fn topic_size(id: u32) -> [f32; 2] {
    let factor = if id == ROOT { 1.13 } else { 1. };
    [WIDTH * factor, HEIGHT * factor]
}

/// Visible topics only. Cross-links never participate in tree traversal.
pub fn visible(tree: &Tree) -> Vec<Topic> {
    let mut items = arrange(tree, tree.layout != Layout::Right);
    if tree.layout == Layout::Free {
        for t in &mut items {
            t.center = tree.nodes[t.source]
                .position
                .expect("validated free layout");
        }
    }
    items
}

impl Tree {
    /// Retain the last free arrangement while trying an automatic layout.
    /// Capture the current auto positions on first use or on explicit reset.
    pub(crate) fn set_layout(&mut self, layout: Layout, reset: bool) {
        if reset {
            for node in &mut self.nodes {
                node.position = None;
            }
        }
        if layout == Layout::Free {
            let first = self.nodes[0].position.is_none();
            if first {
                for t in arrange(self, self.layout != Layout::Right) {
                    self.nodes[t.source].position = Some(t.center);
                }
            }
            // Folded descendants, or topics added while in auto layout,
            // need positions too. Parents always precede their children.
            for i in 1..self.nodes.len() {
                if self.nodes[i].position.is_none() {
                    self.place_new(i);
                }
            }
        }
        self.layout = layout;
    }

    pub(super) fn place_new(&mut self, i: usize) {
        let parent = self
            .node(self.nodes[i].parent.unwrap())
            .unwrap()
            .position
            .unwrap();
        let root = self.nodes[0].position.unwrap();
        let dx = if parent.x < root.x { -STEP_X } else { STEP_X };
        let x = if (parent.x + dx).abs() <= COORD_LIMIT {
            parent.x + dx
        } else {
            parent.x - dx
        };
        // Check a column once, even for a map with a thousand siblings.
        // Leave an empty gutter around both the new topic and its neighbors.
        let mut occupied = HashSet::new();
        for p in self.nodes.iter().filter_map(|n| n.position) {
            if (p.x - x).abs() < 228 {
                let row = (p.y - parent.y).div_euclid(STEP_Y);
                for k in [row, row + 1] {
                    if (parent.y + k * STEP_Y - p.y).abs() < 68 {
                        occupied.insert(k);
                    }
                }
            }
        }
        // At least one half-column always fits MAX_NODES rows.
        for r in 0..=MAX_NODES as i32 * 2 {
            for k in [r, -r] {
                let y = parent.y + k * STEP_Y;
                if y.abs() <= COORD_LIMIT && !occupied.contains(&k) {
                    self.nodes[i].position = Some(Position { x, y });
                    return;
                }
            }
        }
    }
}
