use super::*;
use layout::Topic;
use std::sync::Arc;

// Map-space geometry is stable across pan, zoom and inspector changes. Keep
// its routing index out of the steady frame path, including during a drag.
pub(super) struct Plot {
    pub(super) revision: u64,
    pub(super) items: Vec<Topic>,
    rects: Vec<Rect>,
    links: Vec<diagram::Connection>,
    bounds: Rect,
}

impl Plot {
    pub(super) fn build(tree: &Tree, revision: u64) -> Arc<Self> {
        let items = layout::visible(tree);
        let rects = diagram::rects(&items);
        let links = diagram::connections(tree, &items, &rects);
        let bounds = diagram::bounds(&rects, &links);
        Arc::new(Self {
            revision,
            items,
            rects,
            links,
            bounds,
        })
    }
}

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

fn connector(p: &Painter, curve: [Pos2; 4], stroke: Stroke) {
    p.add(egui::epaint::CubicBezierShape::from_points_stroke(
        curve,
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

fn displayed<'a>(draft: &'a Option<Draft>, flow: &'a Flow) -> &'a Tree {
    draft
        .as_ref()
        .and_then(|d| d.insertion.as_ref().map(|(_, t)| t))
        .unwrap_or(flow.tree())
}

impl View {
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
        let plot =
            if let Some((_, preview)) = self.draft.as_ref().and_then(|d| d.insertion.as_ref()) {
                Plot::build(preview, flow.revision())
            } else {
                Arc::clone(self.plot.as_ref().expect("view synchronized before canvas"))
            };
        let items = plot.items.as_slice();
        if !items.iter().any(|t| t.id == self.selected) {
            self.only(ROOT);
        }
        let palette = inspector::palette(c);
        let panning = self.pan_gesture(ui, area, &bg);
        let transform = self.geometry(ui, area, items, &plot.rects, plot.bounds, a);
        self.guides.clear();
        let z = transform.scaling;
        let mut map_rects = std::borrow::Cow::Borrowed(plot.rects.as_slice());
        let mut links = std::borrow::Cow::Borrowed(plot.links.as_slice());
        if self.drag.as_ref().is_some_and(|d| d.free.is_some()) {
            self.preview_position(ui, area, transform, flow.tree(), map_rects.to_mut(), cmd);
            links = std::borrow::Cow::Owned(diagram::connections(flow.tree(), items, &map_rects));
        }
        let rects: Vec<_> = map_rects.iter().map(|&r| transform.mul_rect(r)).collect();
        let fs = layout::FONT * z;
        dot_grid(&p, area, area.center() + self.pan, fs * 1.7, c);
        if !panning {
            self.box_gesture(
                ui,
                &bg,
                area,
                transform,
                items,
                &rects,
                flow.revision(),
                cmd,
            );
        }
        let tree = displayed(&self.draft, flow);
        let mut edit_rect = None;
        let mut start_drag = None;
        // Egui counts successive clicks across widgets. A toolbar click or a
        // modified selection click must never start a rename on another card.
        let previous = ui
            .input(|i| i.pointer.primary_clicked())
            .then(|| self.last_topic_click.take())
            .flatten();
        for (i, t) in items.iter().enumerate().skip(1) {
            let from = rects[t.parent.unwrap()];
            let to = rects[i];
            if !area.intersects(from.union(to)) {
                continue;
            }
            let line = if t.column.abs() == 1 { 2.35 } else { 1.6 };
            connector(
                &p,
                diagram::branch(from, to),
                Stroke::new(
                    (line * z).max(0.65),
                    palette.branch_line(t, &tree.nodes()[t.source].style),
                ),
            );
        }
        self.draw_links(ui, &p, &bg, tree, &links, transform, &rects, palette, cmd);
        if bg.clicked()
            && !panning
            && cmd.is_none()
            && self.draft.is_none()
            && self.linking.is_none()
            && !ui.input(|i| i.modifiers.shift || i.modifiers.ctrl || i.modifiers.command)
        {
            *cmd = Some(Command::Pick(BTreeSet::new(), self.selected));
        }
        if let Some((from, _)) = self.linking {
            if let Some(source) = items.iter().position(|t| t.id == from) {
                if let Some(pointer) = ui
                    .input(|i| i.pointer.hover_pos())
                    .filter(|p| area.contains(*p))
                {
                    let start = rects[source].center();
                    p.line_segment([start, pointer], Stroke::new(1.7_f32, c.accent_text));
                    p.circle_filled(pointer, 3., c.accent_text);
                    ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
                }
            }
        }
        // Guides and the marquee stay behind cards, text and fold controls.
        self.draw_selection(&p, c, items, &rects);
        guides::paint(&p, transform, &self.guides, c);
        for (i, t) in items.iter().enumerate() {
            let r = rects[i];
            if !r.intersects(area) {
                continue;
            }
            let id = ui.id().with(("flow-topic", flow.generation(), t.id));
            let node = &tree.nodes()[t.source];
            let hit = ui.interact(r.intersect(area), id, Sense::click_and_drag());
            if ui.is_enabled() && !panning && self.draft.is_none() && self.marquee.is_none() {
                if let Some((from, rev)) = self.linking {
                    if hit.clicked() {
                        *cmd = Some(if t.id == from {
                            Command::Cancel
                        } else {
                            Command::Link(from, t.id, rev)
                        });
                    }
                } else {
                    let mods = ui.input(|i| i.modifiers);
                    if hit.clicked() {
                        let plain = !(mods.command || mods.ctrl || mods.shift);
                        if plain
                            && previous == Some(t.id)
                            && (hit.double_clicked() || hit.triple_clicked())
                        {
                            *cmd = Some(Command::RenameAt(t.id));
                        } else {
                            self.last_topic_click = plain.then_some(t.id);
                            *cmd = Some(self.click_topic(t.id, mods));
                        }
                    }
                    if hit.drag_started_by(PointerButton::Primary) && !self.inspector.dirty() {
                        start_drag = Some((t.id, r));
                    }
                }
                if self.drag.is_none() && hit.hovered() {
                    hit.clone()
                        .on_hover_text(&node.text)
                        .on_hover_cursor(CursorIcon::PointingHand);
                }
            }
            let paint = palette.topic(t, &node.style);
            let ink = paint.stroke;
            let selected = self
                .draft
                .as_ref()
                .map_or_else(|| self.highlighted().contains(&t.id), |d| d.id == t.id)
                || (hit.hovered() && self.linking.is_some());
            let fill = if hit.hovered() && !selected {
                paint.fill.lerp_to_gamma(c.text, 0.06)
            } else {
                paint.fill
            };
            let edge = paint.stroke;
            let radius = paint.radius * z;
            if selected {
                p.rect_stroke(
                    r.expand(3. * z),
                    radius + 2.,
                    Stroke::new(
                        if self.selection.len() > 1 && t.id == self.selected {
                            2.35
                        } else {
                            (1.7 * z).max(1.2)
                        },
                        c.accent_text,
                    ),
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
                    paint.font * z,
                    paint.text,
                    paint.bold,
                );
            }
            if tree.has_children(t.source) && fs >= 7. {
                let side = if r.center().x < rects[0].center().x {
                    -1.
                } else {
                    1.
                };
                let center = r.center() + vec2(side * (r.width() * 0.5 + fs * 0.85), 0.);
                let fold = Rect::from_center_size(center, Vec2::splat(fs * 1.35));
                if fold.intersects(area) {
                    let toggle = ui.interact(fold.intersect(area), id.with("fold"), Sense::click());
                    if toggle.clicked() && !panning && self.draft.is_none() {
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
        if let Some(drag) = self.drag.as_ref().filter(|d| d.free.is_none()) {
            let pointer = ui
                .input(|i| i.pointer.interact_pos())
                .filter(|p| area.contains(*p));
            let site = pointer.and_then(|pos| drop_site(items, &rects, pos, drag.source));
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
        if let Some((id, r)) = start_drag {
            self.start_drag(ui, flow, items, id, r);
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
