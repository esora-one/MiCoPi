//! Cross-links are separate from reparenting drop targets.
use super::*;
use egui::emath::TSTransform;

fn near(path: &[Pos2], point: Pos2) -> bool {
    path.windows(2).any(|p| {
        let v = p[1] - p[0];
        let t = ((point - p[0]).dot(v) / v.length_sq().max(0.001)).clamp(0., 1.);
        (p[0] + v * t).distance_sq(point) < 36.
    })
}

// Clip before generating dashes. A zoomed free link may span hundreds of
// thousands of screen points with only a short segment inside the view.
fn clip(area: Rect, a: Pos2, b: Pos2) -> Option<[Pos2; 2]> {
    let mut lo = 0_f32;
    let mut hi = 1_f32;
    for (p, d, min, max) in [
        (a.x, b.x - a.x, area.left(), area.right()),
        (a.y, b.y - a.y, area.top(), area.bottom()),
    ] {
        if d.abs() < 0.0001 {
            if p < min || p > max {
                return None;
            }
        } else {
            let from = (min - p) / d;
            let to = (max - p) / d;
            lo = lo.max(from.min(to));
            hi = hi.min(from.max(to));
        }
    }
    (lo < hi).then(|| [a.lerp(b, lo), a.lerp(b, hi)])
}

fn visible_path(curve: [Pos2; 4], area: Rect) -> Vec<Vec<Pos2>> {
    let mut paths: Vec<Vec<Pos2>> = Vec::new();
    let mut from = curve[0];
    let steps = (Rect::from_points(&curve).size().length() / 10.).clamp(20., 96.) as usize;
    for i in 1..=steps {
        let to = diagram::at(curve, i as f32 / steps as f32);
        if let Some([a, b]) = clip(area, from, to) {
            if let Some(last) = paths
                .last_mut()
                .filter(|v| v.last().unwrap().distance_sq(a) < 0.01)
            {
                last.push(b);
            } else {
                paths.push(vec![a, b]);
            }
        }
        from = to;
    }
    paths
}

impl View {
    pub(super) fn draw_links(
        &self,
        ui: &Ui,
        p: &Painter,
        bg: &Response,
        tree: &Tree,
        links: &[diagram::Connection],
        transform: TSTransform,
        rects: &[Rect],
        palette: diagram::Palette,
        cmd: &mut Option<Command>,
    ) {
        let area = p.clip_rect();
        let z = transform.scaling;
        let pointer = ui.input(|i| i.pointer.hover_pos()).filter(|pos| {
            self.draft.is_none()
                && self.drag.is_none()
                && self.marquee.is_none()
                && self.panning.is_none()
                && self.linking.is_none()
                && ui.is_enabled()
                && area.contains(*pos)
                && !rects.iter().any(|r| r.contains(*pos))
        });
        if self.linking.is_some() && bg.clicked() {
            *cmd = Some(Command::Cancel);
        }
        for link in links {
            if !area.intersects(transform.mul_rect(link.bounds())) {
                continue;
            }
            let edge = &tree.links()[link.index];
            let ink = palette.link(edge);
            let path = visible_path(
                link.curve.map(|pos| transform.mul_pos(pos)),
                area.expand(4.),
            );
            let label = link.label.map(|r| transform.mul_rect(r));
            let hover = pointer.is_some_and(|pos| {
                label.is_some_and(|r| r.contains(pos)) || path.iter().any(|part| near(part, pos))
            });
            if hover {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                if bg.clicked() {
                    *cmd = Some(Command::Inspect(edge.from, edge.to));
                }
            }
            let active = hover || self.inspector.is_active(edge);
            let stroke = Stroke::new(((if active { 3. } else { 2. }) * z).max(0.85), ink);
            for part in path {
                if z < 0.24 {
                    p.add(Shape::line(part, stroke));
                } else {
                    p.extend(Shape::dashed_line(&part, stroke, 7. * z, 5. * z));
                }
            }
            p.add(Shape::convex_polygon(
                link.arrow.map(|pos| transform.mul_pos(pos)).to_vec(),
                ink,
                Stroke::NONE,
            ));
        }
        // Paint labels after every path so other links cannot cross the text.
        for link in links {
            let Some(r) = link
                .label
                .map(|r| transform.mul_rect(r))
                .filter(|r| area.intersects(*r))
            else {
                continue;
            };
            let edge = &tree.links()[link.index];
            let ink = palette.link(edge);
            let active = self.inspector.is_active(edge);
            let fill = if active {
                palette.panel.lerp_to_gamma(ink, 0.16)
            } else {
                palette.panel
            };
            p.rect(
                r,
                12. * z,
                fill,
                Stroke::new(z.max(0.8), ink),
                StrokeKind::Inside,
            );
            if z >= 0.33 {
                let mut job = egui::text::LayoutJob::simple_singleline(
                    edge.label.clone(),
                    FontId::proportional(12. * z),
                    palette.text,
                );
                job.wrap =
                    egui::text::TextWrapping::truncate_at_width((r.width() - 12. * z).max(1.));
                let galley = p.layout_job(job);
                p.galley(r.center() - galley.size() * 0.5, galley, palette.text);
            }
        }
    }
}
