//! Geometry in topic units. Each visible leaf occupies one row. A branch
//! spans its outer children. Column and row distances are theme metrics.
use super::*;

pub(super) struct Topic {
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

pub(super) fn arrange(tree: &Tree, balanced: bool) -> Vec<Topic> {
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
    items
}
