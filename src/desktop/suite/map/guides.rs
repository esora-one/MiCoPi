//! Drag-only alignment in map space. Compare a moving set's outer rectangle
//! with stationary, visible cards. The final offset always fits whole units.
use super::*;
use egui::emath::TSTransform;

#[derive(Clone, Copy, Debug)]
pub(super) struct Guide {
    // Axis along which a displacement was corrected. An X match draws a
    // vertical rule. Two short, capped rules mark equal gaps.
    axis: usize,
    at: f32,
    start: f32,
    end: f32,
    gap: bool,
}

#[derive(Clone, Copy)]
struct Hit {
    shift: f32,
    distance: f32,
    rank: u8,
    across: f32,
    guide: Guide,
    second: Option<Guide>,
}

fn choose(best: &mut Option<Hit>, hit: Hit, limit: f32) {
    // A taller root can put its lower edge only three units away from a
    // normal row's center match. Prefer the center within the capture band.
    // Once outside that band the nearest edge or equal gap takes over.
    let key = |h: Hit| (h.rank != 0, h.distance, h.rank, h.across);
    if hit.distance <= limit && best.is_none_or(|old| key(hit) < key(old)) {
        *best = Some(hit);
    }
}

// At half a unit, rounding the signed correction away from zero flips the
// snapped center when the pointer crosses the same guide from the other side.
fn whole(shift: f32) -> f32 {
    (shift + 0.5).floor()
}

fn along(
    group: Rect,
    axis: usize,
    stationary: impl Iterator<Item = Rect>,
    limit: f32,
) -> Option<Hit> {
    let a = axis;
    let b = 1 - axis;
    let mut best = None;
    let mut before = f32::NEG_INFINITY;
    let mut after = f32::INFINITY;
    for r in stationary {
        let across = (r.center()[b] - group.center()[b]).abs();
        for (src, dst, rank) in [
            (group.center()[a], r.center()[a], 0),
            (group.min[a], r.min[a], 1),
            (group.max[a], r.max[a], 1),
            (group.min[a], r.max[a], 2),
            (group.max[a], r.min[a], 2),
        ] {
            let shift = dst - src;
            choose(
                &mut best,
                Hit {
                    shift,
                    distance: shift.abs(),
                    rank,
                    across,
                    guide: Guide {
                        axis,
                        at: dst,
                        start: group.min[b].min(r.min[b]),
                        end: group.max[b].max(r.max[b]),
                        gap: false,
                    },
                    second: None,
                },
                limit,
            );
        }
        // Only aligned neighbors can offer a meaningful pair of equal gaps.
        if r.min[b] <= group.center()[b] && group.center()[b] <= r.max[b] {
            if r.max[a] < group.min[a] {
                before = before.max(r.max[a]);
            }
            if r.min[a] > group.max[a] {
                after = after.min(r.min[a]);
            }
        }
    }
    if before.is_finite() && after.is_finite() {
        let shift = (before + after) * 0.5 - group.center()[a];
        let gap = |start, end| Guide {
            axis: b,
            at: group.center()[b],
            start,
            end,
            gap: true,
        };
        choose(
            &mut best,
            Hit {
                shift,
                distance: shift.abs(),
                rank: 3,
                across: 0.,
                guide: gap(before, group.min[a] + whole(shift)),
                second: Some(gap(group.max[a] + whole(shift), after)),
            },
            limit,
        );
    }
    best
}

pub(super) fn snap(
    rects: &[Rect],
    moving: &[bool],
    mut delta: Vec2,
    visible: Rect,
    scale: f32,
    guides: &mut Vec<Guide>,
) -> Vec2 {
    let group = rects
        .iter()
        .zip(moving)
        .filter(|(_, m)| **m)
        .fold(Rect::NOTHING, |b, (&r, _)| b.union(r))
        .translate(delta);
    if !group.is_positive() {
        return delta;
    }
    // Work in logical screen points, with a cap at extreme zoom-out so
    // fitting a large map cannot pull a topic across half a column.
    let limit = (6. / scale).min(24.);
    let start = guides.len();
    let mut correction = Vec2::ZERO;
    for axis in 0..2 {
        let stationary = rects
            .iter()
            .zip(moving)
            .filter_map(|(&r, &m)| (!m && visible.intersects(r)).then_some(r));
        if let Some(hit) = along(group, axis, stationary, limit) {
            correction[axis] = whole(hit.shift);
            guides.push(hit.guide);
            guides.extend(hit.second);
        }
    }
    for g in &mut guides[start..] {
        if g.gap {
            g.at += correction[g.axis];
        }
    }
    delta += correction;
    delta
}

pub(super) fn paint(p: &Painter, t: TSTransform, guides: &[Guide], c: &theme::Colors) {
    let ink = if c.dark {
        diagram::rgb(0x74E4D6)
    } else {
        diagram::rgb(0x007C79)
    };
    for g in guides {
        let point = |v| {
            t.mul_pos(if g.axis == 0 {
                pos2(g.at, v)
            } else {
                pos2(v, g.at)
            })
        };
        let axis = if g.axis == 0 { Vec2::Y } else { Vec2::X };
        let pad = if g.gap { 0. } else { 24. };
        let a = point(g.start) - axis * pad;
        let b = point(g.end) + axis * pad;
        let stroke = Stroke::new(1.3_f32, ink);
        p.line_segment([a, b], stroke);
        for at in [a, b] {
            if g.gap {
                let d = axis.rot90() * 4.;
                p.line_segment([at - d, at + d], stroke);
            } else {
                p.circle(at, 2.4, c.stage, stroke);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_center_size(pos2(x, y), vec2(w, h))
    }

    #[test]
    fn centers_win_near_mixed_edges_and_distant_targets_still_snap_by_edges() {
        let r = [
            rect(0., 0., 192., 52.),
            rect(400., 0., 217., 58.76),
            rect(630., 0., 192., 52.),
        ];
        let mut lines = vec![];
        let calc = |delta, z, lines: &mut Vec<Guide>| {
            lines.clear();
            snap(&r, &[true, false, false], delta, Rect::EVERYTHING, z, lines)
        };
        assert_eq!(calc(vec2(90., 4.), 1., &mut lines), vec2(90., 0.));
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].at, 0.);
        // At double zoom a four-unit offset is eight screen points from
        // center. The taller card now offers a valid lower-edge alignment.
        assert_eq!(calc(vec2(90., 4.), 2., &mut lines), vec2(90., 3.));
        assert_eq!(calc(vec2(388., 88.), 1., &mut lines), vec2(388., 88.));
        assert_eq!(lines.len(), 1);
        assert_eq!(calc(vec2(383., 88.), 1., &mut lines), vec2(388., 88.));
        assert_eq!(calc(vec2(391., 88.), 1., &mut lines), vec2(388., 88.));
        assert_eq!(calc(vec2(391., 88.), 3., &mut lines), vec2(391., 88.));
        assert!(lines.is_empty());
    }

    #[test]
    fn equal_gap_marks_are_paired_and_group_members_never_attract_each_other() {
        let r = [
            rect(-300., 0., 100., 40.),
            rect(-40., 0., 50., 40.),
            rect(40., 0., 50., 40.),
            rect(300., 0., 100., 40.),
        ];
        let mut guides = vec![];
        let moving = [false, true, true, false];
        let raw = vec2(4., 3.);
        let delta = snap(&r, &moving, raw, Rect::EVERYTHING, 1., &mut guides);
        assert_eq!(delta, Vec2::ZERO);
        let gaps: Vec<_> = guides.iter().filter(|g| g.gap).collect();
        assert_eq!(gaps.len(), 2);
        assert_eq!(gaps[0].end - gaps[0].start, gaps[1].end - gaps[1].start);
        assert_eq!(gaps[0].at, 0.);
        guides.clear();
        assert_eq!(
            snap(&r, &moving, raw, rect(0., 0., 200., 200.), 1., &mut guides),
            raw
        );
        assert!(guides.is_empty());
    }
}
