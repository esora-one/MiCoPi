//! Interactive Flow view. Only Session actions publish document changes.
use super::*;
use crate::{
    application::{flow::Flow, Action as Request, Session},
    engine::flow::{Placement, Tree, ROOT},
};
mod canvas;
use crate::engine::flow::layout;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum FileCommand {
    New,
    Open,
    SaveAs,
    Outline,
}

#[derive(Clone, Copy)]
enum Command {
    File(FileCommand),
    Save,
    Add(Placement),
    Rename,
    Delete,
    Toggle(u32),
    Undo,
    Redo,
    Select(u32),
    Move(u32, u32, Placement, u64),
    Arrow(Key),
    Fit,
    SwitchLayout,
    Zoom(f32),
    Commit,
    Cancel,
}

struct Draft {
    id: u32,
    target: u32,
    text: String,
    revision: u64,
    insertion: Option<(Placement, Tree)>,
    focus: bool,
}

struct Drag {
    source: u32,
    revision: u64,
}

pub(super) struct View {
    generation: u64,
    selected: u32,
    draft: Option<Draft>,
    drag: Option<Drag>,
    balanced: bool,
    pan: Vec2,
    zoom: Option<f32>,
    reveal: bool,
    pub(super) error: Option<String>,
}

impl Default for View {
    fn default() -> Self {
        Self {
            generation: 0,
            selected: ROOT,
            draft: None,
            drag: None,
            balanced: true,
            pan: Vec2::ZERO,
            zoom: None,
            reveal: false,
            error: None,
        }
    }
}

impl View {
    pub(super) fn has_draft(&self) -> bool {
        self.draft.is_some()
    }

    fn fit(&mut self) {
        self.pan = Vec2::ZERO;
        self.zoom = None;
    }

    fn sync(&mut self, flow: &Flow) {
        if self.generation != flow.generation() {
            self.generation = flow.generation();
            self.selected = ROOT;
            self.drag = None;
            self.error = None;
            self.fit();
        }
        if self
            .drag
            .as_ref()
            .is_some_and(|d| d.revision != flow.revision())
        {
            self.drag = None;
            self.error = Some("The map changed. Refresh before editing.".into());
        }
        if flow.tree().node(self.selected).is_none() {
            self.selected = ROOT;
        }
    }

    pub(super) fn execute(&mut self, s: &mut Session, action: &str, mut args: Value) -> bool {
        if args.get("expected_flow_revision").is_none() {
            args["expected_flow_revision"] = json!(s.flow().revision());
        }
        match s.apply(Request::new(action, args)) {
            Ok(reply) => {
                self.error = None;
                self.sync(s.flow());
                if action != "flow.save" {
                    self.selected =
                        reply["result"]["node_id"].as_u64().unwrap_or(ROOT as u64) as u32;
                    self.reveal = true;
                }
                true
            }
            Err(error) => {
                self.error = Some(error.message);
                false
            }
        }
    }

    pub(super) fn finish(&mut self, s: &mut Session) -> bool {
        let Some(mut draft) = self.draft.take() else {
            return true;
        };
        let (action, args) = if let Some((placement, _)) = &draft.insertion {
            (
                "flow.node.add",
                json!({"target":draft.target,"text":draft.text,
                "placement":placement.id(),"expected_flow_revision":draft.revision}),
            )
        } else {
            (
                "flow.node.rename",
                json!({"id":draft.id,"text":draft.text,
                "expected_flow_revision":draft.revision}),
            )
        };
        if self.execute(s, action, args) {
            true
        } else {
            draft.focus = true;
            self.draft = Some(draft);
            false
        }
    }

    fn begin(&mut self, flow: &Flow, placement: Option<Placement>) {
        let target = self.selected;
        let (id, text, insertion) = match placement {
            Some(placement) => {
                let text = crate::i18n::text("New topic").into_owned();
                match flow.preview_add(target, placement, text.clone()) {
                    Ok((id, tree)) => (id, text, Some((placement, tree))),
                    Err(error) => {
                        self.error = Some(error.message);
                        return;
                    }
                }
            }
            None => {
                let Some(node) = flow.tree().node(target) else {
                    return;
                };
                (target, node.text.clone(), None)
            }
        };
        self.draft = Some(Draft {
            id,
            target,
            text,
            revision: flow.revision(),
            insertion,
            focus: true,
        });
        self.reveal = true;
        self.error = None;
    }

    fn command(&mut self, s: &mut Session, command: Command) -> Option<FileCommand> {
        use Command::*;
        if matches!(command, Cancel) {
            self.draft = None;
            self.drag = None;
            self.error = None;
            self.reveal = true;
            return None;
        }
        if !self.finish(s) {
            return None;
        }
        let id = self.selected;
        match command {
            File(cmd) => return Some(cmd),
            Save if s.flow().path().is_none() => return Some(FileCommand::SaveAs),
            Save => {
                self.execute(s, "flow.save", json!({}));
            }
            Add(placement) => self.begin(s.flow(), Some(placement)),
            Rename => self.begin(s.flow(), None),
            Delete if id != ROOT => {
                self.execute(s, "flow.node.delete", json!({"id":id}));
            }
            Toggle(id) => {
                if let Some(node) = s.flow().tree().node(id) {
                    self.execute(
                        s,
                        "flow.node.collapse",
                        json!({"id":id,"collapsed":!node.collapsed}),
                    );
                }
            }
            Undo if s.flow().can_undo() => {
                self.execute(s, "flow.undo", json!({}));
            }
            Redo if s.flow().can_redo() => {
                self.execute(s, "flow.redo", json!({}));
            }
            Move(source, target, placement, rev) => {
                self.execute(
                    s,
                    "flow.node.move",
                    json!({"id":source,"target":target,
                    "placement":placement.id(),"expected_flow_revision":rev}),
                );
            }
            Select(target) => {
                self.selected = target;
                self.error = None;
            }
            Arrow(key) => self.navigate(s, key),
            Fit => self.fit(),
            SwitchLayout => {
                self.balanced = !self.balanced;
                self.fit();
            }
            Zoom(factor) => {
                let old = self.zoom.unwrap_or(1.);
                let zoom = if factor == 0. {
                    1.
                } else {
                    (old * factor).clamp(0.005, 3.)
                };
                self.pan *= zoom / old;
                self.zoom = Some(zoom);
                self.reveal = true;
            }
            _ => {}
        }
        None
    }

    fn navigate(&mut self, s: &mut Session, key: Key) {
        let items = layout::arrange(s.flow().tree(), self.balanced);
        let Some(i) = items.iter().position(|t| t.id == self.selected) else {
            return;
        };
        let here = &items[i];
        let neighbor = if matches!(key, Key::ArrowUp | Key::ArrowDown) {
            items
                .iter()
                .filter(|t| {
                    t.column == here.column
                        && if key == Key::ArrowUp {
                            t.row < here.row
                        } else {
                            t.row > here.row
                        }
                })
                .min_by(|a, b| {
                    (a.row - here.row)
                        .abs()
                        .total_cmp(&(b.row - here.row).abs())
                })
        } else {
            let step = if key == Key::ArrowLeft { -1 } else { 1 };
            if here.column * step < 0 {
                here.parent.map(|p| &items[p])
            } else {
                items
                    .iter()
                    .find(|t| t.parent == Some(i) && t.column == here.column + step)
            }
        };
        if let Some(t) = neighbor {
            self.selected = t.id;
            self.reveal = true;
        } else if s.flow().tree().node(here.id).is_some_and(|n| n.collapsed)
            && matches!(key, Key::ArrowRight | Key::ArrowLeft)
        {
            self.execute(
                s,
                "flow.node.collapse",
                json!({"id":here.id,"collapsed":false}),
            );
        }
    }

    fn shortcut(&self, ui: &Ui, stale: bool) -> Option<Command> {
        use Command::*;
        ui.input_mut(|input| {
            if input.events.iter().any(|e| matches!(e, Event::Ime(_))) {
                return None;
            }
            if input.consume_key(Modifiers::NONE, Key::Escape) {
                return Some(Cancel);
            }
            if stale || self.drag.is_some() {
                return None;
            }
            let command = Modifiers::COMMAND;
            let shift = command | Modifiers::SHIFT;
            if input.consume_key(shift, Key::S) {
                return Some(File(FileCommand::SaveAs));
            }
            if input.consume_key(command, Key::S) {
                return Some(Save);
            }
            if input.consume_key(command, Key::O) {
                return Some(File(FileCommand::Open));
            }
            if input.consume_key(command, Key::N) {
                return Some(File(FileCommand::New));
            }
            if self.draft.is_some() {
                return None;
            }
            if input.consume_key(shift, Key::Z) || input.consume_key(command, Key::Y) {
                return Some(Redo);
            }
            if input.consume_key(command, Key::Z) {
                return Some(Undo);
            }
            let plain = Modifiers::NONE;
            if input.consume_key(plain, Key::Tab) {
                return Some(Add(Placement::Child));
            }
            if input.consume_key(plain, Key::Enter) {
                return Some(Add(if self.selected == ROOT {
                    Placement::Child
                } else {
                    Placement::After
                }));
            }
            if input.consume_key(plain, Key::F2) {
                return Some(Rename);
            }
            if input.consume_key(plain, Key::Delete) || input.consume_key(plain, Key::Backspace) {
                return Some(Delete);
            }
            for key in [
                Key::ArrowUp,
                Key::ArrowDown,
                Key::ArrowLeft,
                Key::ArrowRight,
            ] {
                if input.consume_key(plain, key) {
                    return Some(Arrow(key));
                }
            }
            None
        })
    }

    fn toolbar(
        &self,
        ui: &mut Ui,
        a: &Appearance,
        c: &theme::Colors,
        flow: &Flow,
        cmd: &mut Option<Command>,
    ) {
        use Command::*;
        let node = flow.tree().node(self.selected).unwrap();
        let branch = flow
            .tree()
            .nodes()
            .iter()
            .any(|n| n.parent == Some(node.id));
        let button = |ui: &mut Ui, title: &str, hint: &str, enabled: bool| {
            ui.add_enabled(enabled, Button::new(tr(title)))
                .on_hover_text(tr(hint))
                .clicked()
        };
        ui.horizontal_wrapped(|ui| {
            ui.add_space(a.panel_padding);
            let name = flow
                .path()
                .and_then(|path| path.file_name())
                .and_then(|n| n.to_str())
                .unwrap_or("Untitled.micoflow");
            let marker = if flow.dirty() || self.has_draft() {
                "* "
            } else {
                ""
            };
            let width = (ui.max_rect().width() * 0.25).clamp(a.font_size * 8., a.font_size * 16.);
            ui.scope_builder(
                UiBuilder::new().max_rect(Rect::from_min_size(
                    ui.cursor().min,
                    vec2(width, a.control_height),
                )),
                |ui| {
                    ui.add(
                        Label::new(RichText::new(format!("{marker}{name}")).strong()).truncate(),
                    )
                    .on_hover_text(name);
                },
            );
            ui.add_space(a.item_spacing);
            if button(ui, "New", "Ctrl+N", true) {
                *cmd = Some(File(FileCommand::New));
            }
            if button(ui, "Open…", "Ctrl+O", true) {
                *cmd = Some(File(FileCommand::Open));
            }
            if button(ui, "Save", "Ctrl+S", true) {
                *cmd = Some(Save);
            }
            if button(ui, "Save As…", "Ctrl+Shift+S", true) {
                *cmd = Some(File(FileCommand::SaveAs));
            }
            ui.separator();
            if button(ui, "Undo", "Ctrl+Z", flow.can_undo()) {
                *cmd = Some(Undo);
            }
            if button(ui, "Redo", "Ctrl+Y", flow.can_redo()) {
                *cmd = Some(Redo);
            }
            ui.separator();
            if button(
                ui,
                "Note outline",
                "Browse or import Markdown headings",
                true,
            ) {
                *cmd = Some(File(FileCommand::Outline));
            }
        });
        ui.add_space(a.item_spacing);
        ui.horizontal_wrapped(|ui| {
            ui.add_space(a.panel_padding);
            if ui
                .add(Button::new(tr("+ Child").color(c.accent_text)).fill(c.tint(0.18)))
                .on_hover_text("Tab")
                .clicked()
            {
                *cmd = Some(Add(Placement::Child));
            }
            if button(ui, "+ Sibling", "Enter", node.id != ROOT) {
                *cmd = Some(Add(Placement::After));
            }
            if button(ui, "Edit", "F2", true) {
                *cmd = Some(Rename);
            }
            if button(
                ui,
                if node.collapsed { "Expand" } else { "Collapse" },
                "Fold or Expand Branch",
                branch,
            ) {
                *cmd = Some(Toggle(self.selected));
            }
            if button(ui, "Delete", "Delete Branch", node.id != ROOT) {
                *cmd = Some(Delete);
            }
            ui.separator();
            ui.label(tr("Auto layout").color(c.muted));
            if ui.selectable_label(self.balanced, tr("Balanced")).clicked() && !self.balanced {
                *cmd = Some(SwitchLayout);
            }
            if ui
                .selectable_label(!self.balanced, tr("Right tree"))
                .clicked()
                && self.balanced
            {
                *cmd = Some(SwitchLayout);
            }
        });
    }

    fn footer(
        &self,
        ui: &mut Ui,
        a: &Appearance,
        c: &theme::Colors,
        count: usize,
        cmd: &mut Option<Command>,
    ) {
        ui.horizontal(|ui| {
            if ui.button("−").on_hover_text(tr("Zoom Out")).clicked() {
                *cmd = Some(Command::Zoom(0.8));
            }
            let zoom = self.zoom.unwrap_or(1.) * 100.;
            if ui
                .button(format!("{zoom:.0}%"))
                .on_hover_text("100%")
                .clicked()
            {
                *cmd = Some(Command::Zoom(0.));
            }
            if ui.button("+").on_hover_text(tr("Zoom In")).clicked() {
                *cmd = Some(Command::Zoom(1.25));
            }
            if ui.button(tr("Fit to Window")).clicked() {
                *cmd = Some(Command::Fit);
            }
            ui.add_space(a.item_spacing);
            ui.label(
                RichText::new(format!("{}  {count}", crate::i18n::text("Topics"))).color(c.muted),
            );
            if ui.available_width() > a.font_size * 16. {
                ui.separator();
                let hint = if self.draft.is_some() {
                    "Enter to confirm · Esc to cancel"
                } else if self.drag.is_some() {
                    "Drop on a topic to nest, or on its top or bottom edge to reorder."
                } else {
                    "Double-click to edit · Drag a topic to move · Scroll to zoom"
                };
                ui.add(Label::new(tr(hint).color(c.muted)).truncate())
                    .on_hover_text(tr(hint));
            }
        });
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        a: &Appearance,
        c: &theme::Colors,
        s: &mut Session,
    ) -> Option<FileCommand> {
        self.sync(s.flow());
        let stale = self
            .draft
            .as_ref()
            .is_some_and(|d| d.revision != s.flow().revision());
        let mut cmd = self.shortcut(ui, stale);
        ui.add_enabled_ui(!stale, |ui| self.toolbar(ui, a, c, s.flow(), &mut cmd));
        if stale {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                tr("Map changed. Copy your draft before discarding it."),
            );
            ui.horizontal(|ui| {
                ui.text_edit_singleline(&mut self.draft.as_mut().unwrap().text);
                if ui.button(tr("Discard draft")).clicked() {
                    cmd = Some(Command::Cancel);
                }
            });
        } else if let Some(message) = &self.error {
            ui.horizontal_wrapped(|ui| {
                if ui.small_button("×").clicked() {
                    cmd = Some(Command::Cancel);
                }
                ui.colored_label(ui.visuals().error_fg_color, tr(message.as_str()));
            });
        }
        let mut file = None;
        if let Some(action) = cmd.take() {
            file = self.command(s, action);
            ui.ctx().request_repaint();
        }
        ui.add_space(a.item_spacing);
        let height = (ui.available_height() - a.control_height - a.section_spacing).max(1.);
        ui.add_enabled_ui(!stale, |ui| {
            self.canvas(ui, a, c, s.flow(), height, &mut cmd);
            self.footer(ui, a, c, s.flow().tree().nodes().len(), &mut cmd);
        });
        if let Some(action) = cmd {
            ui.ctx().request_repaint();
            file = self.command(s, action).or(file);
        }
        file
    }
}
