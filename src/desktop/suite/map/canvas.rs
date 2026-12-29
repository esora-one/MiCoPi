use super::*;
use layout::Topic;

struct DropSite {
    target: usize,
    placement: Placement,
    valid: bool,
}

fn drop_site(items: &[Topic], rects: &[Rect], pointer: Pos2, source: u32) -> Option<DropSite> {
    let target = rects.iter().position(|rect| rect.contains(pointer))?;
    let rect = rects[target];
    let fraction = (pointer.y - rect.top()) / rect.height();
    let placement = if items[target].id == ROOT {
        Placement::Child
    } else if fraction < 0.25 {
        Placement::Before
    } else if fraction > 0.75 {
        Placement::After
    } else {
        Placement::Child
    };
    let mut at = Some(target);
    while let Some(i) = at {
        if items[i].id == source {
            return Some(DropSite {
                target,
                placement,
                valid: false,
            });
        }
        at = items[i].parent;
    }
    Some(DropSite {
        target,
        placement,
        valid: true,
    })
}

fn color(c: &theme::Colors, branch: u32) -> Color32 {
    let tint = match branch % 5 {
        1 | 2 => c.accent,
        0 => theme::rgb(0x71c8b5),
        3 => c.blush,
        _ => theme::rgb(0x8dbbf0),
    };
    if c.dark {
        tint
    } else {
        tint.lerp_to_gamma(c.text, 0.28)
    }
}

// Keep the full label and insertion line visible, including near a viewport
// edge. A crowded map may have no room left for a floating label.
fn drag_label(area: Rect, pointer: Pos2, target: Rect, size: Vec2, gap: f32) -> Option<Rect> {
    let centers = area.shrink2(size * 0.5);
    if !centers.is_positive() {
        return None;
    }
    [
        pos2(pointer.x, target.top() - gap - size.y * 0.5),
        pos2(pointer.x, target.bottom() + gap + size.y * 0.5),
        pos2(target.right() + gap + size.x * 0.5, pointer.y),
        pos2(target.left() - gap - size.x * 0.5, pointer.y),
    ]
    .into_iter()
    .map(|pos| Rect::from_center_size(centers.clamp(pos), size))
    .find(|r| !r.intersects(target.expand(gap * 0.9)))
}

fn connector(p: &Painter, from: Pos2, to: Pos2, stroke: Stroke) {
    let bend = vec2((to.x - from.x) * 0.55, 0.);
    p.add(egui::epaint::CubicBezierShape::from_points_stroke(
        [from, from + bend, to - bend, to],
        false,
        Color32::TRANSPARENT,
        stroke,
    ));
}

fn topic_text(ui: &Ui, p: &Painter, rect: Rect, text: &str, fs: f32, fg: Color32, strong: bool) {
    if fs < 4. {
        return;
    }
    let font = if strong {
        theme::strong(ui.ctx(), fs)
    } else {
        FontId::proportional(fs)
    };
    let mut job =
        egui::text::LayoutJob::simple(text.into(), font, fg, (rect.width() - fs * 1.6).max(1.));
    job.wrap.max_rows = 2;
    job.wrap.break_anywhere = false;
    job.halign = Align::Center;
    let galley = p.layout_job(job);
    let at = rect.center() - vec2(0., galley.size().y * 0.5);
    p.with_clip_rect(p.clip_rect().intersect(rect))
        .galley(at, galley, fg);
}

fn dot_grid(p: &Painter, area: Rect, origin: Pos2, step: f32, c: &theme::Colors) {
    let spacing = step.clamp(18., 42.);
    let start = area.min
        + vec2(
            (origin.x - area.min.x).rem_euclid(spacing),
            (origin.y - area.min.y).rem_euclid(spacing),
        );
    let ink = c
        .stage
        .lerp_to_gamma(c.muted, if c.dark { 0.17 } else { 0.26 });
    let mut y = start.y;
    while y < area.bottom() {
        let mut x = start.x;
        while x < area.right() {
            p.circle_filled(pos2(x, y), 0.8, ink);
            x += spacing;
        }
        y += spacing;
    }
}

impl View {
    fn geometry(
        &mut self,
        ui: &Ui,
        area: Rect,
        bg: &Response,
        items: &[Topic],
        a: &Appearance,
    ) -> (Vec<Rect>, f32) {
        let fs = a.font_size;
        // Preserve readable text on smaller screens by narrowing columns
        // and letting long labels wrap before scaling down the entire map.
        let width = (area.width() / fs / 7.).clamp(9.4, 12.6);
        let gap = (width - 8.1).max(2.8);
        let size = vec2(fs * width, (fs * 3.4).max(a.control_height * 1.4));
        let step = size + vec2(fs * gap, fs * 1.65);
        let mut bounds = Rect::NOTHING;
        let mut rects: Vec<_> = items
            .iter()
            .map(|t| {
                let scale = if t.id == ROOT { 1.13 } else { 1. };
                let rect = Rect::from_center_size(
                    pos2(t.column as f32 * step.x, t.row * step.y),
                    size * scale,
                );
                bounds = bounds.union(rect);
                rect
            })
            .collect();
        let fit = (area.size() / (bounds.size() + Vec2::splat(fs * 5.)))
            .min_elem()
            .clamp(0.001, 1.15);
        let zoom = self.zoom.get_or_insert(fit);
        if self.draft.is_none() && self.drag.is_none() && ui.is_enabled() {
            if bg.dragged() {
                self.pan += bg.drag_delta();
            }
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
        if self.drag.is_some() && ui.is_enabled() {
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
        let z = *zoom;
        let center = bounds.center();
        let origin = area.center() + self.pan;
        for rect in &mut rects {
            *rect = Rect::from_center_size(origin + (rect.center() - center) * z, rect.size() * z);
        }
        if self.reveal {
            self.reveal = false;
            let focus = self.draft.as_ref().map_or(self.selected, |d| d.id);
            if let Some(i) = items.iter().position(|t| t.id == focus) {
                let safe = area.shrink(fs * 1.6);
                let node = rects[i];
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
                for rect in &mut rects {
                    *rect = rect.translate(delta);
                }
            }
        }
        (rects, z)
    }

    pub(super) fn canvas(
        &mut self,
        ui: &mut Ui,
        a: &Appearance,
        c: &theme::Colors,
        flow: &Flow,
        height: f32,
        cmd: &mut Option<Command>,
    ) {
        let (area, bg) =
            ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click_and_drag());
        let p = ui.painter_at(area);
        p.rect_filled(area, a.corner_radius, c.stage);
        let projected = self
            .draft
            .as_ref()
            .and_then(|d| d.insertion.as_ref().map(|(_, t)| t));
        let items = layout::arrange(projected.unwrap_or(flow.tree()), self.balanced);
        if !items.iter().any(|t| t.id == self.selected) {
            self.selected = ROOT;
        }
        let (rects, z) = self.geometry(ui, area, &bg, &items, a);
        let fs = a.font_size * z;
        dot_grid(&p, area, area.center() + self.pan, fs * 1.7, c);
        let tree = self
            .draft
            .as_ref()
            .and_then(|d| d.insertion.as_ref().map(|(_, t)| t))
            .unwrap_or(flow.tree());
        let active = self.draft.as_ref().map_or(self.selected, |d| d.id);
        let mut edit_rect = None;
        for (i, t) in items.iter().enumerate().skip(1) {
            let from = rects[t.parent.unwrap()];
            let to = rects[i];
            if !area.intersects(from.union(to)) {
                continue;
            }
            let dir = t.column.signum() as f32;
            let ink = color(c, t.branch);
            let start = from.center() + vec2(dir * from.width() * 0.5, 0.);
            let end = to.center() - vec2(dir * to.width() * 0.5, 0.);
            let line = if t.column.abs() == 1 { 2.35 } else { 1.6 };
            connector(
                &p,
                start,
                end,
                Stroke::new((line * z).max(0.65), ink.lerp_to_gamma(c.stage, 0.20)),
            );
        }
        for (i, t) in items.iter().enumerate() {
            let r = rects[i];
            if !r.intersects(area) {
                continue;
            }
            let id = ui.id().with(("flow-topic", flow.generation(), t.id));
            let node = &tree.nodes()[t.source];
            let hit = ui.interact(r.intersect(area), id, Sense::click_and_drag());
            if ui.is_enabled() && self.draft.is_none() {
                if hit.double_clicked() {
                    self.selected = t.id;
                    *cmd = Some(Command::Rename);
                } else if hit.clicked() {
                    *cmd = Some(Command::Select(t.id));
                }
                if hit.drag_started_by(PointerButton::Primary) && t.id != ROOT {
                    self.selected = t.id;
                    self.drag = Some(Drag {
                        source: t.id,
                        revision: flow.revision(),
                    });
                }
                if self.drag.is_none() && hit.hovered() {
                    hit.clone()
                        .on_hover_text(&node.text)
                        .on_hover_cursor(CursorIcon::PointingHand);
                }
            }
            let root = t.id == ROOT;
            let major = t.column.abs() == 1;
            let ink = color(c, t.branch);
            let selected = t.id == active;
            let fill = if root {
                c.tint(if c.dark { 0.39 } else { 0.46 })
            } else if major {
                c.panel.lerp_to_gamma(ink, if c.dark { 0.20 } else { 0.16 })
            } else if hit.hovered() {
                c.raised
            } else {
                c.panel
            };
            let edge = if root || major {
                ink.lerp_to_gamma(fill, 0.18)
            } else {
                ink.lerp_to_gamma(fill, 0.62)
            };
            let radius = (a.corner_radius * z + fs * 0.25).min(r.height() * 0.44);
            if selected {
                p.rect_stroke(
                    r.expand(3. * z),
                    radius + 2.,
                    Stroke::new((1.7 * z).max(0.8), ink),
                    StrokeKind::Outside,
                );
            }
            p.rect(
                r,
                radius,
                fill,
                Stroke::new(z.max(0.6), edge),
                StrokeKind::Inside,
            );
            if self.draft.as_ref().is_some_and(|d| d.id == t.id) {
                edit_rect = Some(r);
            } else {
                topic_text(
                    ui,
                    &p,
                    r,
                    &node.text,
                    if root { fs * 1.1 } else { fs },
                    c.text,
                    root || major,
                );
            }
            if tree.has_children(t.source) && fs >= 7. {
                let side = if t.column < 0 { -1. } else { 1. };
                let center = r.center() + vec2(side * (r.width() * 0.5 + fs * 0.85), 0.);
                let fold = Rect::from_center_size(center, Vec2::splat(fs * 1.35));
                if fold.intersects(area) {
                    let toggle = ui.interact(fold.intersect(area), id.with("fold"), Sense::click());
                    if toggle.clicked() && self.draft.is_none() {
                        *cmd = Some(Command::Toggle(t.id));
                    }
                    p.circle(
                        center,
                        fs * 0.55,
                        if toggle.hovered() { c.raised } else { c.panel },
                        Stroke::new(1_f32, ink),
                    );
                    let d = fs * 0.25;
                    p.hline(
                        center.x - d..=center.x + d,
                        center.y,
                        Stroke::new(1.3_f32, ink),
                    );
                    if node.collapsed {
                        p.vline(
                            center.x,
                            center.y - d..=center.y + d,
                            Stroke::new(1.3_f32, ink),
                        );
                    }
                    toggle
                        .on_hover_text(tr(if node.collapsed { "Expand" } else { "Collapse" }))
                        .on_hover_cursor(CursorIcon::PointingHand);
                }
            }
        }
        if items.len() == 1 && tree.nodes().len() == 1 && self.draft.is_none() {
            p.text(
                rects[0].center_bottom() + vec2(0., a.section_spacing * 1.7),
                Align2::CENTER_TOP,
                crate::i18n::text("Double-click to rename · Tab to add a child"),
                FontId::proportional(a.font_size),
                c.muted,
            );
        }
        if let Some(drag) = &self.drag {
            let pointer = ui
                .input(|i| i.pointer.interact_pos())
                .filter(|p| area.contains(*p));
            let site = pointer.and_then(|pos| drop_site(&items, &rects, pos, drag.source));
            let valid = site.as_ref().is_some_and(|s| s.valid);
            ui.ctx().set_cursor_icon(if valid {
                CursorIcon::Grabbing
            } else {
                CursorIcon::NotAllowed
            });
            if let Some(site) = &site {
                let r = rects[site.target];
                let ink = if valid {
                    c.accent_text
                } else {
                    ui.visuals().error_fg_color
                };
                if !valid || site.placement == Placement::Child {
                    p.rect_stroke(
                        r.expand(4.),
                        a.corner_radius,
                        Stroke::new(3_f32, ink),
                        StrokeKind::Outside,
                    );
                } else {
                    let y = if site.placement == Placement::Before {
                        r.top() - fs * 0.52
                    } else {
                        r.bottom() + fs * 0.52
                    };
                    p.hline(r.x_range(), y, Stroke::new(3_f32, ink));
                    p.circle_filled(pos2(r.left(), y), 3., ink);
                }
            }
            if let Some(pos) = pointer {
                if let Some(source) = tree.node(drag.source) {
                    let target = site
                        .as_ref()
                        .map_or(Rect::from_center_size(pos, Vec2::ZERO), |s| rects[s.target]);
                    let font = theme::strong(ui.ctx(), a.font_size);
                    let mut job =
                        egui::text::LayoutJob::simple_singleline(source.text.clone(), font, c.text);
                    job.wrap = egui::text::TextWrapping::truncate_at_width(a.font_size * 13.);
                    let text = p.layout_job(job);
                    let size = text.size() + vec2(a.font_size * 1.6, a.font_size);
                    if let Some(ghost) = drag_label(
                        area.shrink(2.),
                        pos,
                        target,
                        size,
                        a.font_size.max(fs * 0.85),
                    ) {
                        p.rect(
                            ghost,
                            a.corner_radius,
                            c.raised,
                            Stroke::new(1.5_f32, c.accent),
                            StrokeKind::Inside,
                        );
                        p.galley(ghost.center() - text.size() * 0.5, text, c.text);
                    }
                }
            }
            if !ui.input(|i| i.pointer.primary_down()) {
                if ui.input(|i| i.pointer.primary_released()) {
                    if let Some(site) = site.filter(|s| s.valid) {
                        *cmd = Some(Command::Move(
                            drag.source,
                            items[site.target].id,
                            site.placement,
                            drag.revision,
                        ));
                    }
                }
                self.drag = None;
                ui.ctx().request_repaint();
            }
        }
        if let (Some(draft), Some(rect)) = (&mut self.draft, edit_rect) {
            if ui.is_enabled() {
                inline_editor(ui, area, a, rect, draft, cmd);
            }
        }
    }
}

fn inline_editor(
    ui: &mut Ui,
    area: Rect,
    a: &Appearance,
    rect: Rect,
    draft: &mut Draft,
    cmd: &mut Option<Command>,
) {
    use egui::text::{CCursor, CCursorRange};
    let id = ui.id().with(("flow-text", draft.revision, draft.id));
    let starting = std::mem::take(&mut draft.focus);
    if starting {
        let mut state = TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
        state.cursor.set_char_range(Some(CCursorRange::two(
            CCursor::new(0),
            CCursor::new(draft.text.chars().count()),
        )));
        TextEdit::store_state(ui.ctx(), id, state);
        ui.memory_mut(|m| m.request_focus(id));
    }
    let size = vec2(
        (rect.width() - a.item_spacing * 2.).max(a.font_size * 10.),
        a.control_height.max(a.font_size * 1.8),
    )
    .min(area.size());
    let edit = Rect::from_center_size(rect.center(), size);
    let mut field = ui.new_child(
        UiBuilder::new()
            .max_rect(edit)
            .layout(Layout::left_to_right(Align::Center)),
    );
    field.set_clip_rect(area.intersect(ui.clip_rect()));
    let response = field.add_sized(
        size,
        TextEdit::singleline(&mut draft.text)
            .id(id)
            .font(FontId::proportional(a.font_size))
            .char_limit(crate::engine::flow::MAX_CHARS)
            .horizontal_align(Align::Center)
            .vertical_align(Align::Center)
            .desired_width(size.x),
    );
    if starting {
        // The toolbar release that created this field counts as an outside
        // click. Reassert focus after TextEdit processes that pointer event.
        response.request_focus();
    } else if response.lost_focus() && cmd.is_none() {
        *cmd = Some(Command::Commit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn flow_drag_label_keeps_targets_clear_near_each_edge() {
        let area = Rect::from_min_size(Pos2::ZERO, vec2(640., 480.));
        for center in [
            pos2(100., 25.),
            pos2(540., 455.),
            pos2(100., 240.),
            pos2(540., 240.),
        ] {
            let topic = Rect::from_center_size(center, vec2(200., 50.));
            let label = drag_label(area, center, topic, vec2(120., 30.), 15.).unwrap();
            assert!(area.contains_rect(label));
            assert!(!label.intersects(topic.expand(10.)));
        }
        assert!(drag_label(area, area.center(), area, vec2(120., 30.), 15.).is_none());
    }
}
