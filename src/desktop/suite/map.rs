//! Interactive Flow view. Only Session actions publish document changes.
use super::*;
use crate::{
    application::{flow::Flow, Action as Request, Session},
    engine::flow::{
        diagram, layout, Arrangement, Layout as MapLayout, Link, Placement, Position, Tree, ROOT,
    },
};
use std::collections::BTreeSet;
mod arrange;
mod camera;
mod canvas;
mod connections;
mod fonts;
mod guides;
mod inspector;
mod selection;
use inspector::{Inspector, Panel};
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum FileCommand {
    New,
    Open,
    SaveAs,
    Outline,
    Export {
        svg: bool,
        scale: u32,
        dark: bool,
        transparent: bool,
    },
}

enum Command {
    File(FileCommand),
    Save,
    Add(Placement),
    Rename,
    RenameAt(u32),
    Delete,
    Toggle(u32),
    Undo,
    Redo,
    Select(u32),
    Pick(BTreeSet<u32>, u32),
    SelectAll,
    Align(Arrangement),
    Snap,
    MarqueeTool,
    Translate(Vec<u32>, i32, i32, u64),
    Move(u32, u32, Placement, u64),
    Arrow(Key),
    Fit,
    Arrange(MapLayout, bool),
    Position(u32, Position, bool, u64),
    Panel(Panel),
    Style(Value),
    Connect,
    Link(u32, u32, u64),
    Inspect(u32, u32),
    ChangeLink(Link, u64),
    RemoveLink(u32, u32),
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

struct FreeDrag {
    press: Pos2,
    pan: Vec2,
    branch: bool,
    ids: Vec<u32>,
    moving: Vec<bool>,
}

struct Drag {
    free: Option<FreeDrag>,
    source: u32,
    revision: u64,
}

pub(super) struct View {
    generation: u64,
    // Keyboard focus stays valid when the selection is empty.
    selected: u32,
    last_topic_click: Option<u32>,
    selection: BTreeSet<u32>,
    marquee: Option<selection::Marquee>,
    box_tool: bool,
    panning: Option<PointerButton>,
    snap: bool,
    guides: Vec<guides::Guide>,
    draft: Option<Draft>,
    drag: Option<Drag>,
    layout: MapLayout,
    plot: Option<std::sync::Arc<canvas::Plot>>,
    coverage: fonts::Coverage,
    free_center: Option<Pos2>,
    focus_panel: bool,
    inspector: Inspector,
    linking: Option<(u32, u64)>,
    exported: Option<String>,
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
            last_topic_click: None,
            selection: BTreeSet::from([ROOT]),
            marquee: None,
            box_tool: true,
            panning: None,
            snap: true,
            guides: Vec::new(),
            draft: None,
            drag: None,
            layout: MapLayout::Balanced,
            plot: None,
            coverage: fonts::Coverage::default(),
            free_center: None,
            focus_panel: false,
            inspector: Inspector::default(),
            linking: None,
            exported: None,
            pan: Vec2::ZERO,
            zoom: None,
            reveal: false,
            error: None,
        }
    }
}

impl View {
    pub(super) fn has_draft(&self) -> bool {
        self.draft.is_some() || self.inspector.dirty()
    }

    fn fit(&mut self) {
        self.pan = Vec2::ZERO;
        self.zoom = None;
        self.free_center = None;
        self.focus_panel = false;
    }

    fn sync(&mut self, flow: &Flow) {
        if self.generation != flow.generation() {
            self.generation = flow.generation();
            self.only(ROOT);
            self.last_topic_click = None;
            self.marquee = None;
            self.panning = None;
            self.guides.clear();
            if !self.inspector.dirty() {
                self.inspector = Inspector::default();
            }
            self.plot = None;
            self.linking = None;
            self.exported = None;
            self.drag = None;
            self.error = None;
            self.fit();
        }
        if self.layout != flow.tree().layout() {
            self.layout = flow.tree().layout();
            self.fit();
        }
        if self.linking.is_some_and(|(_, rev)| rev != flow.revision()) {
            self.linking = None;
            self.error = Some("The map changed. Refresh before editing.".into());
        }
        if self
            .drag
            .as_ref()
            .is_some_and(|d| d.revision != flow.revision())
        {
            self.drag = None;
            self.error = Some("The map changed. Refresh before editing.".into());
        }
        if self
            .marquee
            .as_ref()
            .is_some_and(|m| m.revision != flow.revision())
        {
            self.marquee = None;
            self.error = Some("The map changed. Refresh before editing.".into());
        }
        if self
            .plot
            .as_ref()
            .is_none_or(|p| p.revision != flow.revision())
        {
            let plot = canvas::Plot::build(flow.tree(), flow.revision());
            self.retain_visible(&plot.items);
            self.plot = Some(plot);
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
                self.exported = None;
                if action == "flow.export" {
                    let result = &reply["result"];
                    self.exported = Some(format!(
                        "{} × {}  ·  {}",
                        result["width"],
                        result["height"],
                        result["path"].as_str().unwrap_or_default()
                    ));
                } else if !matches!(
                    action,
                    "flow.save"
                        | "flow.layout"
                        | "flow.node.position"
                        | "flow.nodes.translate"
                        | "flow.nodes.arrange"
                        | "flow.nodes.style"
                        | "flow.link.edit"
                        | "flow.link.remove"
                ) {
                    let focus = reply["result"]["node_id"].as_u64().unwrap_or(ROOT as u64) as u32;
                    if !(self.selection.len() > 1
                        && matches!(action, "flow.undo" | "flow.redo" | "flow.node.collapse"))
                    {
                        self.only(focus);
                        self.reveal = true;
                    }
                }
                true
            }
            Err(error) => {
                self.error = Some(error.message);
                false
            }
        }
    }

    fn apply_design(&mut self, s: &mut Session, edit: Command) -> bool {
        match edit {
            Command::Style(mut patch) => {
                patch["ids"] = json!(self.targets());
                self.execute(s, "flow.nodes.style", patch)
            }
            Command::ChangeLink(link, revision) => {
                let mut args = json!({"id":link.from,"target":link.to,"label":link.label,"expected_flow_revision":revision});
                if let Some(color) = link.color {
                    args["color"] = json!(color);
                }
                self.execute(s, "flow.link.edit", args)
            }
            _ => unreachable!(),
        }
    }

    pub(super) fn finish(&mut self, s: &mut Session) -> bool {
        match self.inspector.pending(s.flow()) {
            Ok(Some(edit)) => {
                if !self.apply_design(s, edit) {
                    return false;
                }
                self.inspector.discard();
            }
            Ok(None) => {}
            Err(error) => {
                self.error = Some(error.into());
                return false;
            }
        }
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
            if self.draft.is_none()
                && !self.inspector.editing()
                && self.linking.is_none()
                && self.drag.is_none()
                && self.marquee.is_none()
                && self.error.is_none()
                && self.exported.is_none()
            {
                self.selection.clear();
            }
            self.marquee = None;
            self.guides.clear();
            self.draft = None;
            self.inspector.discard();
            self.linking = None;
            self.exported = None;
            self.drag = None;
            self.error = None;
            return None;
        }
        if !self.finish(s) {
            return None;
        }
        let id = self.selected;
        if self.selection.len() != 1 && matches!(command, Add(_) | Rename | Delete | Connect) {
            return None;
        }
        if !matches!(command, Connect | Zoom(_) | Fit) {
            self.linking = None;
        }
        match command {
            File(cmd) => return Some(cmd),
            Save if s.flow().path().is_none() => return Some(FileCommand::SaveAs),
            Save => {
                self.execute(s, "flow.save", json!({}));
            }
            Add(placement) => self.begin(s.flow(), Some(placement)),
            Rename => self.begin(s.flow(), None),
            RenameAt(id) => {
                self.only(id);
                self.begin(s.flow(), None);
            }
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
                self.only(target);
                self.error = None;
            }
            Pick(ids, focus) => self.pick(ids, focus),
            SelectAll => {
                let ids = self
                    .plot
                    .as_ref()
                    .unwrap()
                    .items
                    .iter()
                    .map(|t| t.id)
                    .collect();
                self.pick(ids, self.selected);
            }
            Snap => self.snap = !self.snap,
            MarqueeTool => self.box_tool = !self.box_tool,
            Translate(ids, dx, dy, revision) => {
                self.execute(
                    s,
                    "flow.nodes.translate",
                    json!({"ids":ids,"dx":dx,"dy":dy,"expected_flow_revision":revision}),
                );
            }
            Align(mode) => {
                if self.selection.len() >= mode.minimum()
                    && self.execute(
                        s,
                        "flow.nodes.arrange",
                        json!({"ids":self.targets(),"mode":mode}),
                    )
                {
                    self.reveal = true;
                }
            }
            Arrow(key) => self.navigate(s, key),
            Fit => self.fit(),
            Arrange(layout, reset) => {
                if self.execute(s, "flow.layout", json!({"layout":layout,"reset":reset})) {
                    self.fit();
                }
            }
            Position(source, pt, branch, revision) => {
                self.execute(s,"flow.node.position",json!({"id":source,"x":pt.x,"y":pt.y,"branch":branch,"expected_flow_revision":revision}));
            }
            Panel(panel) => {
                self.inspector.toggle(panel);
                self.fit();
                self.focus_panel = self.selection.len() == 1
                    && matches!(
                        self.inspector.panel,
                        Some(inspector::Panel::Style | inspector::Panel::Links)
                    );
            }
            edit @ (Style(_) | ChangeLink(..)) => {
                self.apply_design(s, edit);
            }
            Connect => {
                self.linking = if self.linking.is_none() {
                    Some((id, s.flow().revision()))
                } else {
                    None
                };
                self.error = None;
            }
            Link(from, to, revision) => {
                if self.execute(
                    s,
                    "flow.link.add",
                    json!({"id":from,"target":to,"expected_flow_revision":revision}),
                ) {
                    self.inspector.link(from, to);
                    self.fit();
                    self.focus_panel = true;
                }
            }
            Inspect(from, to) => {
                self.only(from);
                if self.inspector.panel != Some(inspector::Panel::Links) {
                    self.fit();
                }
                self.inspector.link(from, to);
                self.focus_panel = true;
            }
            RemoveLink(from, to) => {
                self.execute(s, "flow.link.remove", json!({"id":from,"target":to}));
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
                // Group fitting is for Arrange. Explicit zoom must be able to
                // inspect part of a selection larger than the viewport.
                self.reveal = self.selection.len() == 1;
            }
            _ => {}
        }
        None
    }

    fn navigate(&mut self, s: &mut Session, key: Key) {
        let items = layout::visible(s.flow().tree());
        let Some(i) = items.iter().position(|t| t.id == self.selected) else {
            return;
        };
        let here = &items[i];
        let neighbor = if self.layout == MapLayout::Free {
            let score = |t: &layout::Topic| {
                let dx = t.center.x - here.center.x;
                let dy = t.center.y - here.center.y;
                let (ahead, across) = match key {
                    Key::ArrowRight => (dx, dy),
                    Key::ArrowLeft => (-dx, dy),
                    Key::ArrowUp => (-dy, dx),
                    _ => (dy, dx),
                };
                (ahead > 0).then_some(ahead + across.abs() * 3)
            };
            items
                .iter()
                .filter_map(|t| Some((score(t)?, t)))
                .min_by_key(|(distance, _)| *distance)
                .map(|(_, t)| t)
        } else if matches!(key, Key::ArrowUp | Key::ArrowDown) {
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
            self.only(t.id);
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
            if stale || self.drag.is_some() || self.marquee.is_some() || self.panning.is_some() {
                return None;
            }
            let command = Modifiers::COMMAND;
            let shift = command | Modifiers::SHIFT;
            if input.consume_key(command, Key::E) {
                return Some(Panel(inspector::Panel::Export));
            }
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
            if self.draft.is_some() || self.inspector.editing() {
                return None;
            }
            if input.consume_key(command, Key::A) {
                return Some(SelectAll);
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
        let single = self.selection.len() == 1;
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
            if ui
                .selectable_label(
                    self.inspector.panel == Some(inspector::Panel::Export),
                    tr("Export…"),
                )
                .on_hover_text("Ctrl+E")
                .clicked()
            {
                *cmd = Some(Panel(inspector::Panel::Export));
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
            ui.separator();
            if ui
                .selectable_label(self.box_tool, tr("Box select"))
                .on_hover_text(tr("Drag empty space to select · Space+drag to pan"))
                .clicked()
            {
                *cmd = Some(MarqueeTool);
            }
            if ui
                .add_enabled(
                    self.layout == MapLayout::Free,
                    Button::selectable(self.snap && self.layout == MapLayout::Free, tr("Snap")),
                )
                .on_hover_text(tr("Snap to topics in Free layout · Hold Alt to bypass"))
                .clicked()
            {
                *cmd = Some(Snap);
            }
        });
        ui.add_space(a.item_spacing);
        ui.horizontal_wrapped(|ui| {
            ui.add_space(a.panel_padding);
            if ui
                .add_enabled(
                    single,
                    Button::new(tr("+ Child").color(c.accent_text)).fill(c.tint(0.18)),
                )
                .on_hover_text("Tab")
                .clicked()
            {
                *cmd = Some(Add(Placement::Child));
            }
            if button(ui, "+ Sibling", "Enter", single && node.id != ROOT) {
                *cmd = Some(Add(Placement::After));
            }
            if button(ui, "Edit", "F2", single) {
                *cmd = Some(Rename);
            }
            if button(
                ui,
                if node.collapsed { "Expand" } else { "Collapse" },
                "Fold or Expand Branch",
                single && branch,
            ) {
                *cmd = Some(Toggle(self.selected));
            }
            if button(ui, "Delete", "Delete Branch", single && node.id != ROOT) {
                *cmd = Some(Delete);
            }
            ui.separator();
            if ui
                .selectable_label(
                    self.inspector.panel == Some(inspector::Panel::Style),
                    tr("Style"),
                )
                .clicked()
            {
                *cmd = Some(Panel(inspector::Panel::Style));
            }
            if ui
                .selectable_label(
                    self.inspector.panel == Some(inspector::Panel::Arrange),
                    tr("Arrange"),
                )
                .clicked()
            {
                *cmd = Some(Panel(inspector::Panel::Arrange));
            }
            if ui
                .add_enabled(
                    single && flow.tree().nodes().len() > 1,
                    Button::selectable(self.linking.is_some(), tr("Connect")),
                )
                .on_hover_text(tr("Choose a target topic · Esc to cancel"))
                .clicked()
            {
                *cmd = Some(Connect);
            }
            if ui
                .selectable_label(
                    self.inspector.panel == Some(inspector::Panel::Links),
                    tr("Links"),
                )
                .clicked()
            {
                *cmd = Some(Panel(inspector::Panel::Links));
            }
            ui.separator();
            for (mode, title) in [
                (MapLayout::Balanced, "Balanced"),
                (MapLayout::Right, "Right tree"),
                (MapLayout::Free, "Free"),
            ] {
                if ui
                    .selectable_label(self.layout == mode, tr(title))
                    .clicked()
                    && self.layout != mode
                {
                    *cmd = Some(Arrange(mode, false));
                }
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
            let picked = self.highlighted().len();
            if picked > 1 || self.marquee.is_some() {
                ui.label(
                    RichText::new(format!(
                        "{}  {picked} / {count}",
                        crate::i18n::text("Selected")
                    ))
                    .strong()
                    .color(c.accent_text),
                );
            } else {
                ui.label(
                    RichText::new(format!("{}  {count}", crate::i18n::text("Topics")))
                        .color(c.muted),
                );
            }
            if ui.available_width() > a.font_size * 16. {
                ui.separator();
                let hint = if self.draft.is_some() {
                    "Enter to confirm · Esc to cancel"
                } else if self.linking.is_some() {
                    "Choose a target topic · Esc to cancel"
                } else if self.marquee.is_some() {
                    "Shift adds · Ctrl toggles · Esc cancels"
                } else if self.drag.as_ref().is_some_and(|d| d.free.is_some()) {
                    if self.snap {
                        "Snap to topics in Free layout · Hold Alt to bypass"
                    } else {
                        "Esc to cancel"
                    }
                } else if self.selection.len() > 1 {
                    if self.layout == MapLayout::Free {
                        "Drag selected topics · Style or Arrange · Esc to clear"
                    } else {
                        "Style selected topics or switch to Free to arrange"
                    }
                } else if self.layout == MapLayout::Free
                    && self.drag.as_ref().is_none_or(|d| d.free.is_some())
                {
                    "Drag to position · Ctrl+drag branch · Shift+drag to reparent"
                } else if self.drag.is_some() {
                    "Drop on a topic to nest, or on its top or bottom edge to reorder."
                } else {
                    "Ctrl+click to select topics · Space+drag to pan · Scroll to zoom"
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
        self.coverage.ensure(ui.ctx(), s.flow());
        let stale = self
            .draft
            .as_ref()
            .is_some_and(|d| d.revision != s.flow().revision())
            || self.inspector.stale(s.flow().revision());
        let mut cmd = self.shortcut(ui, stale);
        ui.add_enabled_ui(!stale, |ui| self.toolbar(ui, a, c, s.flow(), &mut cmd));
        if stale {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                tr("Map changed. Copy your draft before discarding it."),
            );
            ui.horizontal(|ui| {
                if let Some(text) = self
                    .draft
                    .as_mut()
                    .map(|d| &mut d.text)
                    .or_else(|| self.inspector.draft())
                {
                    ui.text_edit_singleline(text);
                }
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
        if let Some(path) = &self.exported {
            ui.horizontal(|ui| {
                if ui.small_button("×").clicked() {
                    cmd = Some(Command::Cancel);
                }
                ui.label(tr("Exported").color(c.accent_text));
                ui.add(Label::new(path).truncate()).on_hover_text(path);
            });
        }
        let mut file = None;
        if let Some(action) = cmd.take() {
            let input = self.inspector.input_id();
            file = self.command(s, action);
            // A keyboard save can finish the input before TextEdit sees a
            // focus change. The next Undo belongs to Flow, not the old field.
            if let Some(id) = input.filter(|_| !self.inspector.dirty()) {
                ui.memory_mut(|m| m.surrender_focus(id));
                self.inspector.discard();
            }
            ui.ctx().request_repaint();
        }
        ui.add_space(a.item_spacing);
        let height = (ui.available_height() - a.control_height - a.section_spacing).max(1.);
        ui.add_enabled_ui(!stale, |ui| {
            if stale {
                self.canvas(ui, a, c, s.flow(), height, &mut cmd);
            } else {
                self.tools(ui, a, c, s.flow(), height, &mut cmd);
            }
            self.footer(ui, a, c, s.flow().tree().nodes().len(), &mut cmd);
        });
        if let Some(action) = cmd {
            ui.ctx().request_repaint();
            file = self.command(s, action).or(file);
        }
        file
    }
}
