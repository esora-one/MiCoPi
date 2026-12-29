use super::*;

#[derive(Default)]
pub(super) struct View {
    pan: Vec2,
    zoom: Option<f32>,
}

// Each leaf receives a row. A parent spans the first and last child centers.
// Parent indices precede children, so one reverse pass resolves every subtree.
fn rows(doc: &Preview) -> (Vec<f32>, usize) {
    let mut centers = vec![0.; doc.headings.len()];
    let mut bounds = vec![None; doc.headings.len()];
    let mut leaves = 0;
    for (i, h) in doc.headings.iter().enumerate().rev() {
        let y = if let Some((lo, hi)) = bounds[i] {
            (lo + hi) * 0.5
        } else {
            leaves += 1;
            -(leaves as f32)
        };
        centers[i] = y;
        if let Some(parent) = h.parent {
            bounds[parent] = Some((y, bounds[parent].map_or(y, |(_, hi)| hi)));
        }
    }
    for center in &mut centers {
        *center += leaves as f32;
    }
    (centers, leaves)
}

impl View {
    pub(super) fn show(&mut self, ui: &mut Ui, a: &Appearance, c: &theme::Colors, doc: &Preview) {
        ui.horizontal(|ui| {
            if ui.button(tr("Fit to Window")).clicked() {
                *self = Self::default();
            }
            ui.label(tr("Drag to pan. Scroll to zoom.").color(c.muted));
        });
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, a.corner_radius, c.stage);
        if doc.headings.is_empty() {
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                crate::i18n::text("Add Markdown headings to see a map."),
                FontId::proportional(a.font_size),
                c.muted,
            );
            return;
        }
        let (rows, leaves) = rows(doc);
        let cols = doc.headings.iter().map(|h| h.depth).max().unwrap() + 1;
        let size = vec2(
            a.font_size * 14.,
            a.control_height.max(a.font_size * 2.) * 1.55,
        );
        let step = size + vec2(a.font_size * 4., a.font_size * 2.);
        let span = vec2(cols as f32, leaves as f32) * step;
        let fit = (rect.size() / span).min_elem().clamp(0.001, 1.25);
        let zoom = self.zoom.get_or_insert(fit);
        if response.dragged() {
            self.pan += response.drag_delta();
        }
        if response.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if let Some(pointer) = response.hover_pos() {
                let next = (*zoom * (scroll * 0.003).exp()).clamp(fit.min(0.25), 3.);
                self.pan += (pointer - rect.center() - self.pan) * (1. - next / *zoom);
                *zoom = next;
            }
        }
        let z = *zoom;
        let origin = rect.center() + self.pan - (span - step) * z * 0.5;
        let centers: Vec<_> = doc
            .headings
            .iter()
            .enumerate()
            .map(|(i, h)| origin + vec2(h.depth as f32, rows[i]) * step * z)
            .collect();
        for (i, h) in doc.headings.iter().enumerate() {
            if let Some(parent) = h.parent {
                let from = centers[parent] + vec2(size.x * z * 0.5, 0.);
                let to = centers[i] - vec2(size.x * z * 0.5, 0.);
                let bend = vec2((to.x - from.x) * 0.6, 0.);
                painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                    [from, from + bend, to - bend, to],
                    false,
                    Color32::TRANSPARENT,
                    Stroke::new((1.7 * z).max(0.5), c.muted),
                ));
            }
        }
        for (i, h) in doc.headings.iter().enumerate() {
            let node = Rect::from_center_size(centers[i], size * z);
            if !rect.intersects(node) {
                continue;
            }
            let root = h.parent.is_none();
            painter.rect(
                node,
                a.corner_radius * z,
                if root { c.tint(0.22) } else { c.panel },
                Stroke::new(1_f32, if root { c.accent } else { c.border }),
                StrokeKind::Inside,
            );
            if a.font_size * z < 4. {
                // Very large outlines fit as a structural overview. Zoom to read.
                continue;
            }
            let font = theme::strong(ui.ctx(), a.font_size * z);
            let mut job = egui::text::LayoutJob::simple_singleline(h.title.clone(), font, c.text);
            job.wrap = egui::text::TextWrapping::truncate_at_width(node.width() - a.font_size * z);
            let text = painter.layout_job(job);
            painter.galley(centers[i] - text.size() * 0.5, text, c.text);
            if response.hover_pos().is_some_and(|p| node.contains(p)) {
                response.clone().on_hover_text(&h.title);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn suite_map_centers_nested_and_disjoint_branches() {
        let doc = Preview::read(
            String::new(),
            b"# A\n## B\n## C\n### D\n### E\n# F".as_slice(),
        )
        .unwrap();
        let (y, leaves) = rows(&doc);
        assert_eq!(leaves, 4);
        assert_eq!(y, [0.75, 0., 1.5, 1., 2., 3.]);
    }
}
