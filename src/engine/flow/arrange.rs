//! Explicit topic sets on the free canvas. Geometry is computed once from the
//! original rectangles. No move implicitly expands a branch or follows a link.
use super::{layout, Layout, Position, Tree, COORD_LIMIT};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Arrangement {
    Left,
    HorizontalCenter,
    Right,
    Top,
    VerticalCenter,
    Bottom,
    DistributeHorizontalGaps,
    DistributeVerticalGaps,
    DistributeHorizontalCenters,
    DistributeVerticalCenters,
    TidyRow,
    TidyColumn,
}

impl Arrangement {
    pub const ALL: [Self; 12] = [
        Self::Left,
        Self::HorizontalCenter,
        Self::Right,
        Self::Top,
        Self::VerticalCenter,
        Self::Bottom,
        Self::DistributeHorizontalGaps,
        Self::DistributeVerticalGaps,
        Self::DistributeHorizontalCenters,
        Self::DistributeVerticalCenters,
        Self::TidyRow,
        Self::TidyColumn,
    ];

    pub fn minimum(self) -> usize {
        use Arrangement::*;
        match self {
            DistributeHorizontalGaps
            | DistributeVerticalGaps
            | DistributeHorizontalCenters
            | DistributeVerticalCenters => 3,
            _ => 2,
        }
    }

    fn axis(self) -> usize {
        use Arrangement::*;
        usize::from(matches!(
            self,
            Top | VerticalCenter
                | Bottom
                | DistributeVerticalGaps
                | DistributeVerticalCenters
                | TidyColumn
        ))
    }
}

struct Card {
    source: usize,
    id: u32,
    center: [f64; 2],
    half: [f64; 2],
}

fn extent(cards: &[Card], axis: usize) -> (f64, f64) {
    cards
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), c| {
            (
                (c.center[axis] - c.half[axis]).min(lo),
                (c.center[axis] + c.half[axis]).max(hi),
            )
        })
}

// Sort by position, then perpendicular position and stable ID. A reverse
// marquee and a forward marquee give the same order, even for stacked cards.
fn distribute(cards: &mut [Card], mode: Arrangement) -> Result<(), &'static str> {
    use Arrangement::*;
    let a = mode.axis();
    let b = 1 - a;
    cards.sort_by_key(|c| (c.center[a] as i32, c.center[b] as i32, c.id));
    let intervals = (cards.len() - 1) as f64;
    let first = &cards[0];
    let last = cards.last().unwrap();
    let span = last.center[a] - first.center[a];
    if matches!(
        mode,
        DistributeHorizontalCenters | DistributeVerticalCenters
    ) {
        let start = first.center[a];
        for (i, c) in cards.iter_mut().enumerate() {
            c.center[a] = start + i as f64 * span / intervals;
        }
        return Ok(());
    }

    let total = cards.iter().map(|c| c.half[a] * 2.).sum::<f64>();
    let (mut cursor, gap) = if matches!(mode, TidyRow | TidyColumn) {
        // A tidy row or column can also unfold a stack of overlapping cards.
        let gap = [
            layout::STEP_X as f64 - layout::WIDTH as f64,
            layout::STEP_Y as f64 - layout::HEIGHT as f64,
        ][a];
        let (left, right) = extent(cards, a);
        let (top, bottom) = extent(cards, b);
        let width = total + gap * intervals;
        let low = -(COORD_LIMIT as f64) - first.half[a];
        let high = COORD_LIMIT as f64 + last.half[a] - width;
        if high < low {
            return Err("The row or column is too long for the free canvas.");
        }
        for c in cards.iter_mut() {
            c.center[b] = (top + bottom) * 0.5;
        }
        (((left + right - width) * 0.5).clamp(low, high), gap)
    } else {
        // A center must land on a whole unit. Even a small negative average
        // gap can cost an entire unit between two of the interior cards.
        let step = |l: &Card, r: &Card| (l.half[a] + r.half[a]).ceil();
        let mut remaining: f64 = cards.windows(2).map(|p| step(&p[0], &p[1])).sum();
        if span < remaining {
            return Err("Not enough space. Use Tidy row or Tidy column.");
        }
        let gap = (span + first.half[a] + last.half[a] - total) / intervals;
        let end = last.center[a];
        let mut ideal = first.center[a];
        for i in 1..cards.len() - 1 {
            let prev = &cards[i - 1];
            let min = step(prev, &cards[i]);
            remaining -= min;
            ideal += prev.half[a] + cards[i].half[a] + gap;
            // Reserve enough room for every subsequent card without
            // accumulating rounding error or moving the outer two.
            cards[i].center[a] = ideal.round().clamp(prev.center[a] + min, end - remaining);
        }
        return Ok(());
    };
    // Round only the final centers. Rounding each interval would shift the
    // last card and accumulate a visible error on long rows.
    for c in cards {
        c.center[a] = cursor + c.half[a];
        cursor += c.half[a] * 2. + gap;
    }
    Ok(())
}

impl Tree {
    /// Resolve a checked set against the current folded tree in one pass.
    pub(crate) fn visible_targets(&self, ids: &HashSet<u32>) -> Result<Vec<usize>, &'static str> {
        let indices: Vec<_> = layout::visible(self)
            .into_iter()
            .filter(|t| ids.contains(&t.id))
            .map(|t| t.source)
            .collect();
        if indices.len() != ids.len() {
            return Err("Choose existing, visible topics.");
        }
        Ok(indices)
    }

    pub(crate) fn arrange_topics(
        &mut self,
        indices: &[usize],
        mode: Arrangement,
    ) -> Result<(), &'static str> {
        use Arrangement::*;
        if self.layout != Layout::Free {
            return Err("Switch to Free layout to arrange topics.");
        }
        if indices.len() < mode.minimum() {
            return Err("Select more topics for this arrangement.");
        }
        let mut cards: Vec<_> = indices
            .iter()
            .map(|&source| {
                let node = &self.nodes[source];
                let p = node.position.expect("validated free layout");
                Card {
                    source,
                    id: node.id,
                    center: [p.x as f64, p.y as f64],
                    half: layout::topic_size(node.id).map(|d| d as f64 * 0.5),
                }
            })
            .collect();

        let axis = mode.axis();
        let (min, max) = extent(&cards, axis);
        match mode {
            Left | Top | HorizontalCenter | VerticalCenter | Right | Bottom => {
                for c in &mut cards {
                    c.center[axis] = match mode {
                        Left | Top => min + c.half[axis],
                        Right | Bottom => max - c.half[axis],
                        _ => (min + max) * 0.5,
                    };
                }
            }
            _ => distribute(&mut cards, mode)?,
        }
        for c in cards {
            let p = Position {
                x: c.center[0].round() as i32,
                y: c.center[1].round() as i32,
            };
            p.validate()?;
            self.nodes[c.source].position = Some(p);
        }
        Ok(())
    }

    pub(crate) fn translate_topics(
        &mut self,
        indices: &[usize],
        dx: i32,
        dy: i32,
    ) -> Result<(), &'static str> {
        if self.layout != Layout::Free {
            return Err("Switch to Free layout to arrange topics.");
        }
        for &i in indices {
            let p = self.nodes[i]
                .position
                .as_mut()
                .expect("validated free layout");
            p.x += dx;
            p.y += dy;
            p.validate()?;
        }
        Ok(())
    }
}
