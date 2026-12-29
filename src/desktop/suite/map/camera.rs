use super::*;
use egui::emath::TSTransform;
use layout::Topic;

impl View {
    pub(super) fn geometry(
        &mut self,
        ui: &Ui,
        area: Rect,
        items: &[Topic],
        rects: &[Rect],
        bounds: Rect,
        a: &Appearance,
    ) -> TSTransform {
        let fs = a.font_size;
        let unit = fs / layout::FONT;
        let fit = (area.size() / (bounds.size() * unit + Vec2::splat(fs * 5.)))
            .min_elem()
            .clamp(0.001, 1.15);
        let focus_panel = std::mem::take(&mut self.focus_panel) && fit < 0.60;
        let zoom = self.zoom.get_or_insert(fit);
        if focus_panel {
            *zoom = zoom.max(0.90);
        }
        if self.draft.is_none()
            && self.drag.is_none()
            && self.marquee.is_none()
            && self.panning.is_none()
            && ui.is_enabled()
        {
            if let Some(pointer) = ui
                .input(|i| i.pointer.hover_pos())
                .filter(|p| area.contains(*p))
            {
                let scroll = ui.input(|i| i.smooth_scroll_delta.y);
                let next = (*zoom * (scroll * 0.003).exp()).clamp(fit.min(0.2), 3.);
                self.pan += (pointer - area.center() - self.pan) * (1. - next / *zoom);
                *zoom = next;
            }
        }
        // Allow a branch to cross the edge of a map larger than the viewport.
        if (self.drag.is_some() || self.marquee.is_some()) && ui.is_enabled() {
            if let Some(pos) = ui
                .input(|i| i.pointer.hover_pos().filter(|_| i.pointer.primary_down()))
                .filter(|p| area.contains(*p))
            {
                let edge = (fs * 2.).min(area.size().min_elem() * 0.2);
                let safe = area.shrink(edge);
                let shift = safe.clamp(pos) - pos;
                if shift != Vec2::ZERO {
                    self.pan += shift * ui.input(|i| i.stable_dt.min(0.05)) * 18.;
                    ui.ctx().request_repaint();
                }
            }
        }
        if self.reveal && self.draft.is_some() {
            *zoom = zoom.max(0.85);
        }
        let group = (self.reveal && self.selection.len() > 1 && self.draft.is_none()).then(|| {
            items
                .iter()
                .zip(rects)
                .filter(|(t, _)| self.selection.contains(&t.id))
                .fold(Rect::NOTHING, |b, (_, r)| b.union(*r))
        });
        if let Some(bounds) = group.filter(|b| b.is_positive()) {
            *zoom = zoom.min(
                (area.size() / (bounds.size() * unit + Vec2::splat(fs * 4.)))
                    .min_elem()
                    .max(0.001),
            );
        }
        let z = *zoom * unit;
        // A free drag changes the document bounds. Keep a fixed camera until
        // the next Fit so other topics and the grabbed point stay in place.
        let center = if self.layout == MapLayout::Free {
            *self.free_center.get_or_insert(bounds.center())
        } else {
            bounds.center()
        };
        let mut transform =
            TSTransform::new(area.center().to_vec2() + self.pan - center.to_vec2() * z, z);
        if focus_panel {
            if let Some(i) = items.iter().position(|t| t.id == self.selected) {
                let delta = area.center() - transform.mul_pos(rects[i].center());
                self.pan += delta;
                transform.translation += delta;
            }
        }
        if self.reveal {
            self.reveal = false;
            let focus = self.draft.as_ref().map_or(self.selected, |d| d.id);
            if let Some(i) = items.iter().position(|t| t.id == focus) {
                let safe = area.shrink(fs * 1.6);
                let node = transform.mul_rect(group.unwrap_or(rects[i]));
                let axis = |min: f32, max: f32, lo: f32, hi: f32| {
                    if max - min > hi - lo {
                        (hi + lo - min - max) * 0.5
                    } else {
                        (lo - min).max(0.) + (hi - max).min(0.)
                    }
                };
                let delta = vec2(
                    axis(node.left(), node.right(), safe.left(), safe.right()),
                    axis(node.top(), node.bottom(), safe.top(), safe.bottom()),
                );
                self.pan += delta;
                transform.translation += delta;
            }
        }
        transform
    }

    /// The drag draft lives only in map-space rectangles. The Session will
    /// validate the complete move, including any folded children, on release.
    pub(super) fn preview_position(
        &mut self,
        ui: &Ui,
        area: Rect,
        transform: TSTransform,
        tree: &Tree,
        rects: &mut [Rect],
        cmd: &mut Option<Command>,
    ) {
        let Some(drag) = &self.drag else { return };
        let Some(free) = &drag.free else { return };
        let pointer = ui
            .input(|i| i.pointer.interact_pos())
            .filter(|p| area.contains(*p) && ui.input(|i| i.focused));
        ui.ctx().set_cursor_icon(if pointer.is_some() {
            CursorIcon::Grabbing
        } else {
            CursorIcon::NotAllowed
        });
        if let Some(pos) = pointer {
            let at = tree.node(drag.source).unwrap().position.unwrap();
            let z = transform.scaling;
            let mut delta = ((pos - free.press - (self.pan - free.pan)) / z).round();
            if self.snap && !ui.input(|i| i.modifiers.alt) && delta != Vec2::ZERO {
                delta = guides::snap(
                    rects,
                    &free.moving,
                    delta,
                    transform.inverse().mul_rect(area),
                    z,
                    &mut self.guides,
                );
            }
            let next = Position {
                x: at.x.saturating_add(delta.x as i32),
                y: at.y.saturating_add(delta.y as i32),
            };
            for (&moving, r) in free.moving.iter().zip(rects) {
                if moving {
                    *r = r.translate(delta);
                }
            }
            if ui.input(|i| i.pointer.primary_released()) && next != at {
                *cmd = Some(if free.ids.len() > 1 {
                    Command::Translate(
                        free.ids.clone(),
                        delta.x as i32,
                        delta.y as i32,
                        drag.revision,
                    )
                } else {
                    Command::Position(drag.source, next, free.branch, drag.revision)
                });
            }
        }
        if !ui.input(|i| i.pointer.primary_down() && i.focused) {
            self.guides.clear();
            self.drag = None;
            ui.ctx().request_repaint();
        }
    }
}
