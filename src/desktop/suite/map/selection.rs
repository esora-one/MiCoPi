//! Selection and rubber-band feedback are transient view state. The map only
//! sees an explicit list of stable IDs when an edit is committed.
use super::*;
use egui::emath::TSTransform;
use layout::Topic;

#[derive(Clone, Copy)]
enum Gesture {
    Replace,
    Add,
    Toggle,
}

impl Gesture {
    fn new(m: Modifiers) -> Self {
        if m.command || m.ctrl {
            Self::Toggle
        } else if m.shift {
            Self::Add
        } else {
            Self::Replace
        }
    }

    fn set(self, selection: &BTreeSet<u32>, hits: impl Iterator<Item = u32>) -> BTreeSet<u32> {
        let mut next = match self {
            Self::Replace => BTreeSet::new(),
            _ => selection.clone(),
        };
        for id in hits {
            if !matches!(self, Self::Toggle) || !next.remove(&id) {
                next.insert(id);
            }
        }
        next
    }
}

pub(super) struct Marquee {
    pub revision: u64,
    origin: Pos2,
    gesture: Gesture,
    rect: Rect,
    preview: BTreeSet<u32>,
}

impl View {
    pub(super) fn only(&mut self, id: u32) {
        self.selected = id;
        self.selection.clear();
        self.selection.insert(id);
    }

    pub(super) fn pick(&mut self, ids: BTreeSet<u32>, preferred: u32) {
        self.selected = if ids.contains(&preferred) {
            preferred
        } else if ids.contains(&self.selected) {
            self.selected
        } else {
            ids.first().copied().unwrap_or(self.selected)
        };
        self.selection = ids;
        self.error = None;
    }

    pub(super) fn targets(&self) -> Vec<u32> {
        let mut ids = Vec::with_capacity(self.selection.len());
        if self.selection.contains(&self.selected) {
            ids.push(self.selected);
        }
        ids.extend(
            self.selection
                .iter()
                .copied()
                .filter(|&id| id != self.selected),
        );
        ids
    }

    pub(super) fn retain_visible(&mut self, items: &[Topic]) {
        let visible: BTreeSet<_> = items.iter().map(|t| t.id).collect();
        self.selection.retain(|id| visible.contains(id));
        if !visible.contains(&self.selected) {
            self.selected = self.selection.first().copied().unwrap_or(ROOT);
        }
    }

    pub(super) fn click_topic(&self, id: u32, modifiers: Modifiers) -> Command {
        let gesture = Gesture::new(modifiers);
        match gesture {
            Gesture::Replace => Command::Select(id),
            _ => Command::Pick(gesture.set(&self.selection, std::iter::once(id)), id),
        }
    }

    pub(super) fn highlighted(&self) -> &BTreeSet<u32> {
        self.marquee
            .as_ref()
            .map_or(&self.selection, |m| &m.preview)
    }

    pub(super) fn start_drag(&mut self, ui: &Ui, flow: &Flow, items: &[Topic], id: u32, r: Rect) {
        let mods = ui.input(|i| i.modifiers);
        let group = self.selection.len() > 1 && self.selection.contains(&id);
        let free = self.layout == MapLayout::Free && !mods.shift;
        if !free && (group || id == ROOT) {
            return;
        }
        if !group {
            self.only(id);
        } else {
            self.selected = id;
        }
        let free = free.then(|| {
            let branch = !group && (mods.command || mods.ctrl);
            let range = branch.then(|| flow.tree().branch(id).expect("visible branch"));
            let moving = items
                .iter()
                .map(|t| {
                    self.selection.contains(&t.id)
                        || range.as_ref().is_some_and(|r| r.contains(&t.source))
                })
                .collect();
            FreeDrag {
                press: ui.input(|i| i.pointer.press_origin()).unwrap_or(r.center()),
                pan: self.pan,
                branch,
                ids: self.targets(),
                moving,
            }
        });
        self.drag = Some(Drag {
            source: id,
            revision: flow.revision(),
            free,
        });
    }

    // Capture the pan gesture on press so changing Space midway cannot start
    // a selection or move the topic under the original pointer.
    pub(super) fn pan_gesture(&mut self, ui: &Ui, area: Rect, bg: &Response) -> bool {
        if !ui.is_enabled() || self.drag.is_some() || self.marquee.is_some() || self.draft.is_some()
        {
            self.panning = None;
            return false;
        }
        let space = ui.input(|i| i.key_down(Key::Space)) && !self.inspector.editing();
        if self.panning.is_none() && ui.rect_contains_pointer(area) {
            self.panning = ui.input(|i| {
                if i.pointer.button_pressed(PointerButton::Middle) {
                    Some(PointerButton::Middle)
                } else if space && i.pointer.primary_pressed() {
                    Some(PointerButton::Primary)
                } else {
                    None
                }
            });
        }
        if let Some(button) = self.panning {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            ui.input(|i| {
                if !i.pointer.button_pressed(button) {
                    self.pan += i.pointer.delta();
                }
                if !i.pointer.button_down(button) || !i.focused {
                    self.panning = None;
                }
            });
            return true;
        }
        if !self.box_tool && bg.dragged_by(PointerButton::Primary) {
            self.pan += bg.drag_delta();
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            return true;
        }
        if (space || !self.box_tool) && bg.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }
        false
    }

    pub(super) fn box_gesture(
        &mut self,
        ui: &Ui,
        bg: &Response,
        area: Rect,
        transform: TSTransform,
        items: &[Topic],
        rects: &[Rect],
        revision: u64,
        cmd: &mut Option<Command>,
    ) {
        if !self.box_tool
            || !ui.is_enabled()
            || self.linking.is_some()
            || self.draft.is_some()
            || self.drag.is_some()
        {
            return;
        }
        if bg.drag_started_by(PointerButton::Primary) {
            if let Some(origin) = ui
                .input(|i| i.pointer.press_origin())
                .filter(|p| area.contains(*p))
            {
                self.marquee = Some(Marquee {
                    revision,
                    origin: transform.inverse().mul_pos(origin),
                    gesture: Gesture::new(ui.input(|i| i.modifiers)),
                    rect: Rect::NOTHING,
                    preview: self.selection.clone(),
                });
            }
        }
        let Some(m) = &mut self.marquee else {
            return;
        };
        let (pointer, down, released, focused) = ui.input(|i| {
            (
                i.pointer.interact_pos(),
                i.pointer.primary_down(),
                i.pointer.primary_released(),
                i.focused,
            )
        });
        ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
        if let Some(pos) = pointer {
            m.rect = Rect::from_two_pos(transform.mul_pos(m.origin), area.clamp(pos));
            let hits = items
                .iter()
                .zip(rects)
                .filter(|(_, r)| m.rect.intersects(**r))
                .map(|(t, _)| t.id);
            m.preview = m.gesture.set(&self.selection, hits);
            if focused && released && area.contains(pos) {
                *cmd = Some(Command::Pick(std::mem::take(&mut m.preview), self.selected));
            }
        }
        if !down || !focused {
            self.marquee = None;
            ui.ctx().request_repaint();
        }
    }

    pub(super) fn draw_selection(
        &self,
        p: &Painter,
        c: &theme::Colors,
        items: &[Topic],
        rects: &[Rect],
    ) {
        if let Some(m) = &self.marquee {
            p.rect(
                m.rect,
                2.,
                c.accent.gamma_multiply(if c.dark { 0.15 } else { 0.22 }),
                Stroke::new(1.35_f32, c.accent_text),
                StrokeKind::Inside,
            );
        } else if self.selection.len() > 1 {
            let frame = items
                .iter()
                .zip(rects)
                .filter(|(t, _)| self.selection.contains(&t.id))
                .fold(Rect::NOTHING, |b, (_, r)| b.union(*r))
                .expand(8.);
            // Clip each rule before tessellation, including extreme free positions.
            if frame.is_positive() {
                let ink = Stroke::new(1_f32, c.accent_text.gamma_multiply(0.65));
                let clip = p.clip_rect();
                for x in [frame.left(), frame.right()] {
                    if clip.x_range().contains(x) && frame.intersects(clip) {
                        let r = frame.intersect(clip);
                        p.extend(Shape::dashed_line(
                            &[pos2(x, r.top()), pos2(x, r.bottom())],
                            ink,
                            5.,
                            4.,
                        ));
                    }
                }
                for y in [frame.top(), frame.bottom()] {
                    if clip.y_range().contains(y) && frame.intersects(clip) {
                        let r = frame.intersect(clip);
                        p.extend(Shape::dashed_line(
                            &[pos2(r.left(), y), pos2(r.right(), y)],
                            ink,
                            5.,
                            4.,
                        ));
                    }
                }
            }
        }
    }
}
