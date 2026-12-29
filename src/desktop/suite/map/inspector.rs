//! Contextual tools stay beside the canvas. All edits are returned to View
//! for dispatch through the same revision-checked Session commands as the CLI.
use super::*;
use crate::engine::flow::{Shape as TopicShape, Size as TopicSize, MAX_LABEL};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Panel {
    Style,
    Arrange,
    Links,
    Export,
}

#[derive(Default, PartialEq)]
struct Mixed {
    fill: bool,
    stroke: bool,
    text: bool,
    shape: bool,
    size: bool,
    bold: bool,
}

struct Input {
    id: Id,
    key: &'static str,
    original: String,
    revision: u64,
    text: String,
}

pub(super) struct Inspector {
    pub panel: Option<Panel>,
    edge: Option<(u32, u32)>,
    input: Option<Input>,
    dimensions: Option<(u64, u32, (u32, u32, bool))>,
    svg: bool,
    scale: u32,
    dark: bool,
    transparent: bool,
}

impl Default for Inspector {
    fn default() -> Self {
        Self {
            panel: None,
            edge: None,
            input: None,
            dimensions: None,
            svg: false,
            scale: 2,
            dark: false,
            transparent: false,
        }
    }
}

fn parse_hex(s: &str) -> Result<Option<String>, &'static str> {
    if s.is_empty() {
        return Ok(None);
    }
    let hex = s.strip_prefix('#').unwrap_or(s);
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Use a six-digit #RRGGBB color.");
    }
    Ok(Some(format!("#{}", hex.to_ascii_uppercase())))
}

fn section(ui: &mut Ui, a: &Appearance, c: &theme::Colors, title: &str) {
    ui.add_space(a.item_spacing);
    ui.label(tr(title).small().color(c.muted));
}

fn swatch(ui: &mut Ui, color: Color32, size: f32, active: bool) -> Response {
    let (r, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    ui.painter().circle_filled(r.center(), size * 0.39, color);
    if active || response.hovered() {
        ui.painter().circle_stroke(
            r.center(),
            size * 0.48,
            Stroke::new(1.6_f32, ui.visuals().strong_text_color()),
        );
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

impl Inspector {
    pub fn toggle(&mut self, panel: Panel) {
        self.panel = (self.panel != Some(panel)).then_some(panel);
        self.input = None;
        self.edge = None;
    }

    pub fn link(&mut self, from: u32, to: u32) {
        self.panel = Some(Panel::Links);
        self.edge = Some((from, to));
        self.input = None;
    }

    pub fn is_active(&self, link: &Link) -> bool {
        self.panel == Some(Panel::Links) && self.edge == Some((link.from, link.to))
    }

    pub fn input_id(&self) -> Option<Id> {
        self.input.as_ref().map(|field| field.id)
    }

    pub fn editing(&self) -> bool {
        self.input.is_some()
    }

    pub fn dirty(&self) -> bool {
        self.input
            .as_ref()
            .is_some_and(|field| field.text != field.original)
    }

    pub fn stale(&self, revision: u64) -> bool {
        self.dirty()
            && self
                .input
                .as_ref()
                .is_some_and(|field| field.revision != revision)
    }

    pub fn discard(&mut self) {
        self.input = None;
    }

    pub fn draft(&mut self) -> Option<&mut String> {
        self.input.as_mut().map(|field| &mut field.text)
    }

    // Keyboard Save and product navigation can happen before egui reports a
    // lost focus. Finish the same field against its captured revision.
    pub fn pending(&self, flow: &Flow) -> Result<Option<Command>, &'static str> {
        if !self.dirty() {
            return Ok(None);
        }
        let field = self.input.as_ref().unwrap();
        if self.stale(flow.revision()) {
            return Err("The map changed. Refresh before editing.");
        }
        if field.key == "link-label" || field.key == "Line" {
            let Some(mut link) = flow
                .tree()
                .links()
                .iter()
                .find(|l| self.is_active(l))
                .cloned()
            else {
                return Err("Link not found.");
            };
            if field.key == "Line" {
                link.color = parse_hex(&field.text)?;
            } else {
                link.label = field.text.clone();
            }
            return Ok(Some(Command::ChangeLink(link, field.revision)));
        }
        Ok(Some(Self::color_patch(field.key, parse_hex(&field.text)?)))
    }

    fn color_patch(key: &str, color: Option<String>) -> Command {
        let field = match key {
            "Fill" => "fill",
            "Border" => "stroke",
            "Text" => "text",
            _ => unreachable!(),
        };
        Command::Style(if let Some(value) = color {
            json!({"style":{(field):value}})
        } else {
            json!({"clear":[field]})
        })
    }

    // Treat a text-field edit as one action, including a pasted hex value.
    fn edit(
        &mut self,
        ui: &mut Ui,
        key: &'static str,
        current: &str,
        limit: usize,
        revision: u64,
        mixed: bool,
    ) -> Result<Option<String>, &'static str> {
        // A committed map edit starts a new text-undo scope.
        let id = ui.id().with((key, revision));
        let mut input = if self.input.as_ref().is_some_and(|x| x.id == id) {
            self.input.take().unwrap()
        } else {
            Input {
                id,
                key,
                original: current.to_owned(),
                revision,
                text: current.to_owned(),
            }
        };
        let response = ui.add(
            TextEdit::singleline(&mut input.text)
                .id(id)
                .char_limit(limit)
                .hint_text(if mixed {
                    tr("Mixed")
                } else if limit == 7 {
                    RichText::new("#RRGGBB")
                } else {
                    tr("Optional label")
                })
                .desired_width(ui.available_width()),
        );
        if response.has_focus() {
            if self.input.is_none() {
                self.input = Some(input);
            }
        } else if response.lost_focus() && !ui.input(|i| i.key_pressed(Key::Escape)) {
            if input.revision != revision {
                return Err("The map changed. Refresh before editing.");
            }
            if input.text != current {
                return Ok(Some(input.text));
            }
        }
        Ok(None)
    }

    fn color(
        &mut self,
        ui: &mut Ui,
        a: &Appearance,
        name: &'static str,
        value: &mut Option<String>,
        default: Color32,
        revision: u64,
        mixed: bool,
    ) -> Result<bool, &'static str> {
        let mut changed = false;
        let color = value
            .as_ref()
            .and_then(|v| u32::from_str_radix(&v[1..], 16).ok())
            .map(diagram::rgb)
            .unwrap_or(default);
        let mut error = None;
        ui.push_id(name, |ui| {
            ui.horizontal(|ui| {
                let side = a.control_height * 0.75;
                let (r, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
                if mixed {
                    let ink = ui.visuals().weak_text_color();
                    ui.painter().rect_stroke(
                        r,
                        side * 0.3,
                        Stroke::new(1_f32, ink),
                        StrokeKind::Inside,
                    );
                    ui.painter().hline(
                        r.shrink(4.).x_range(),
                        r.center().y,
                        Stroke::new(1.5_f32, ink),
                    );
                } else {
                    ui.painter().rect_filled(r, side * 0.3, color);
                }
                ui.add_sized(
                    vec2(a.font_size * 4., a.control_height),
                    Label::new(tr(name)).truncate(),
                );
                if ui
                    .small_button("↺")
                    .on_hover_text(tr("Use automatic color"))
                    .clicked()
                {
                    *value = None;
                    changed = true;
                }
                let current = if mixed {
                    ""
                } else {
                    value.as_deref().unwrap_or_default()
                };
                match self.edit(ui, name, current, 7, revision, mixed) {
                    Ok(Some(s)) => match parse_hex(&s) {
                        Ok(color) => {
                            *value = color;
                            changed = true;
                        }
                        Err(e) => error = Some(e),
                    },
                    Err(e) => error = Some(e),
                    _ => {}
                }
            })
        });
        error.map_or(Ok(changed), Err)
    }

    fn style(
        &mut self,
        ui: &mut Ui,
        a: &Appearance,
        c: &theme::Colors,
        flow: &Flow,
        topic: &layout::Topic,
        selection: &BTreeSet<u32>,
        cmd: &mut Option<Command>,
    ) -> Result<(), &'static str> {
        let node = &flow.tree().nodes()[topic.source];
        let style = &node.style;
        let mut mixed = Mixed::default();
        let effective = |n: &crate::engine::flow::Node| {
            n.style.bold.unwrap_or(n.parent.is_none_or(|p| p == ROOT))
        };
        let count = selection.len();
        if count > 1 {
            for other in flow
                .tree()
                .nodes()
                .iter()
                .filter(|n| selection.contains(&n.id))
            {
                let s = &other.style;
                mixed.fill |= s.fill != style.fill;
                mixed.stroke |= s.stroke != style.stroke;
                mixed.text |= s.text != style.text;
                mixed.shape |= s.shape != style.shape;
                mixed.size |= s.size != style.size;
                mixed.bold |= effective(other) != effective(node);
            }
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!("{}  {count}", crate::i18n::text("Selected"))).strong(),
                );
                if mixed != Mixed::default() {
                    ui.label(tr("Mixed").small().color(c.muted));
                }
            });
        } else {
            ui.add(Label::new(RichText::new(&node.text).strong()).truncate())
                .on_hover_text(&node.text);
        }
        section(ui, a, c, "Color presets");
        ui.horizontal_wrapped(|ui| {
            for (fill, stroke) in [
                (0xd9ecff, 0x5092c0),
                (0xd4f1e9, 0x46a48d),
                (0xffe1bc, 0xcc8247),
                (0xf9d6dd, 0xc96d88),
                (0xe6dbfa, 0x9272bf),
                (0x48436d, 0x9484dd),
            ] {
                let hex = format!("#{fill:06X}");
                let active = !mixed.fill && style.fill.as_ref() == Some(&hex);
                if swatch(ui, diagram::rgb(fill), a.control_height, active)
                    .on_hover_text(&hex)
                    .clicked()
                {
                    *cmd = Some(Command::Style(json!({
                        "style": {"fill": hex, "stroke": format!("#{stroke:06X}")},
                        "clear": ["text"]
                    })));
                }
            }
        });
        section(ui, a, c, "Topic shape");
        ui.horizontal_wrapped(|ui| {
            for (v, title) in [
                (TopicShape::Rounded, "Rounded"),
                (TopicShape::Rectangle, "Rectangle"),
                (TopicShape::Pill, "Pill"),
            ] {
                if ui
                    .selectable_label(!mixed.shape && style.shape == v, tr(title))
                    .clicked()
                {
                    *cmd = Some(Command::Style(json!({"style":{"shape":v}})));
                }
            }
        });
        section(ui, a, c, "Text size");
        ui.horizontal_wrapped(|ui| {
            for (v, title) in [
                (TopicSize::Small, "Small"),
                (TopicSize::Normal, "Normal"),
                (TopicSize::Large, "Large"),
            ] {
                if ui
                    .selectable_label(!mixed.size && style.size == v, tr(title))
                    .clicked()
                {
                    *cmd = Some(Command::Style(json!({"style":{"size":v}})));
                }
            }
        });
        let mut bold = !mixed.bold && effective(node);
        if ui
            .add(egui::Checkbox::new(&mut bold, tr("Bold")).indeterminate(mixed.bold))
            .changed()
        {
            *cmd = Some(Command::Style(json!({"style":{"bold":bold}})));
        }
        ui.separator();
        section(ui, a, c, "Custom colors");
        let paint = palette(c).topic(topic, style);
        for (name, original, default, mixed) in [
            ("Fill", &style.fill, paint.fill, mixed.fill),
            ("Border", &style.stroke, paint.stroke, mixed.stroke),
            ("Text", &style.text, paint.text, mixed.text),
        ] {
            let mut value = original.clone();
            if self.color(ui, a, name, &mut value, default, flow.revision(), mixed)? {
                *cmd = Some(Self::color_patch(name, value));
            }
        }
        ui.add_space(a.item_spacing);
        if ui.button(tr("Reset style")).clicked() {
            *cmd = Some(Command::Style(json!({"reset":true})));
        }
        if count == 1 && flow.tree().layout() == MapLayout::Free {
            ui.separator();
            let at = node.position.unwrap();
            ui.label(
                RichText::new(format!("X  {}     Y  {}", at.x, at.y))
                    .monospace()
                    .color(c.muted),
            );
            if ui.button(tr("Reset free positions")).clicked() {
                *cmd = Some(Command::Arrange(MapLayout::Free, true));
            }
        }
        Ok(())
    }
}

pub(super) fn palette(c: &theme::Colors) -> diagram::Palette {
    diagram::Palette {
        panel: c.panel,
        text: c.text,
        stage: c.stage,
        accent: c.accent,
        blush: c.blush,
        dark: c.dark,
    }
}

impl Inspector {
    fn export(
        &mut self,
        ui: &mut Ui,
        a: &Appearance,
        c: &theme::Colors,
        flow: &Flow,
        cmd: &mut Option<Command>,
    ) {
        section(ui, a, c, "Format");
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.svg, false, "PNG");
            ui.selectable_value(&mut self.svg, true, "SVG");
        });
        section(ui, a, c, "Export scale");
        ui.horizontal_wrapped(|ui| {
            for n in 1..=4 {
                ui.selectable_value(&mut self.scale, n, format!("{n}×"));
            }
        });
        section(ui, a, c, "Export theme");
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.dark, false, tr("White paper"));
            ui.selectable_value(&mut self.dark, true, tr("Graphite"));
        });
        ui.checkbox(&mut self.transparent, tr("Transparent background"));
        ui.separator();
        if self
            .dimensions
            .is_none_or(|(rev, scale, _)| rev != flow.revision() || scale != self.scale)
        {
            self.dimensions = Some((
                flow.revision(),
                self.scale,
                flow.export_dimensions(self.scale),
            ));
        }
        let (w, h, fits) = self.dimensions.unwrap().2;
        ui.label(RichText::new(format!("{w} × {h} px")).strong());
        ui.label(tr("All visible topics and links, without the grid.").color(c.muted));
        if !fits && !self.svg {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                tr("Reduce the scale or choose SVG."),
            );
        }
        ui.add_space(a.item_spacing);
        let title = if self.svg {
            "Export SVG…"
        } else {
            "Export PNG…"
        };
        if ui
            .add_enabled(
                fits || self.svg,
                Button::new(tr(title).color(c.accent_text)).fill(c.tint(0.20)),
            )
            .clicked()
        {
            *cmd = Some(Command::File(FileCommand::Export {
                svg: self.svg,
                scale: self.scale,
                dark: self.dark,
                transparent: self.transparent,
            }));
        }
    }
}

impl Inspector {
    fn links(
        &mut self,
        ui: &mut Ui,
        a: &Appearance,
        c: &theme::Colors,
        flow: &Flow,
        id: u32,
        linking: bool,
        cmd: &mut Option<Command>,
    ) -> Result<(), &'static str> {
        let tree = flow.tree();
        let topic = tree.node(id).unwrap();
        ui.add(Label::new(RichText::new(&topic.text).strong()).truncate())
            .on_hover_text(&topic.text);
        if ui
            .add_enabled(
                tree.nodes().len() > 1,
                Button::new(
                    tr(if linking { "Cancel link" } else { "+ New link" }).color(c.accent_text),
                )
                .fill(c.tint(0.18)),
            )
            .clicked()
        {
            *cmd = Some(Command::Connect);
        }
        if linking {
            ui.label(tr("Choose a target topic · Esc to cancel").color(c.accent_text));
        }
        let edges = tree
            .links()
            .iter()
            .filter(|l| l.from == id || l.to == id)
            .collect::<Vec<_>>();
        let current = edges
            .iter()
            .copied()
            .find(|l| self.is_active(l))
            .or_else(|| edges.first().copied());
        self.edge = current.map(|l| (l.from, l.to));
        let Some(edge) = current else {
            ui.label(tr("No links on this topic.").color(c.muted));
            return Ok(());
        };
        ui.separator();
        section(ui, a, c, "Connected topics");
        ScrollArea::vertical()
            .id_salt("incident-links")
            .max_height(a.control_height * 4.)
            .show(ui, |ui| {
                for l in edges {
                    let (direction, other) = if l.from == id {
                        ("→", l.to)
                    } else {
                        ("←", l.from)
                    };
                    let name = &tree.node(other).unwrap().text;
                    if ui
                        .add(
                            Button::selectable(self.is_active(l), format!("{direction}  {name}"))
                                .truncate(),
                        )
                        .on_hover_text(name)
                        .clicked()
                    {
                        self.link(l.from, l.to);
                    }
                }
            });
        let mut next = edge.clone();
        section(ui, a, c, "Link label");
        if let Some(text) = self.edit(
            ui,
            "link-label",
            &edge.label,
            MAX_LABEL,
            flow.revision(),
            false,
        )? {
            next.label = text;
        }
        section(ui, a, c, "Link color");
        ui.horizontal_wrapped(|ui| {
            for hex in [0x09848a, 0x4877b2, 0xbf773b, 0xcd577b, 0x8e6dcd, 0x74c9b9] {
                let value = format!("#{hex:06X}");
                if swatch(
                    ui,
                    diagram::rgb(hex),
                    a.control_height,
                    next.color.as_ref() == Some(&value),
                )
                .on_hover_text(&value)
                .clicked()
                {
                    next.color = Some(value);
                }
            }
        });
        self.color(
            ui,
            a,
            "Line",
            &mut next.color,
            palette(c).link(edge),
            flow.revision(),
            false,
        )?;
        ui.add_space(a.item_spacing);
        if ui.button(tr("Remove link")).clicked() {
            *cmd = Some(Command::RemoveLink(edge.from, edge.to));
        } else if &next != edge {
            *cmd = Some(Command::ChangeLink(next, flow.revision()));
        }
        Ok(())
    }
}

impl View {
    pub(super) fn tools(
        &mut self,
        ui: &mut Ui,
        a: &Appearance,
        c: &theme::Colors,
        flow: &Flow,
        height: f32,
        cmd: &mut Option<Command>,
    ) {
        let Some(panel) = self.inspector.panel else {
            self.canvas(ui, a, c, flow, height, cmd);
            return;
        };
        let width = (a.font_size * 18.5).min(ui.available_width() * 0.49);
        let full = ui.available_width();
        let (outer, _) = ui.allocate_exact_size(vec2(full, height), Sense::hover());
        let mut area = outer;
        area.max.x -= width + a.item_spacing;
        ui.scope_builder(UiBuilder::new().max_rect(area), |ui| {
            self.canvas(ui, a, c, flow, height, cmd);
        });
        let mut side = outer;
        side.min.x = side.max.x - width;
        ui.painter().rect_filled(side, a.corner_radius, c.panel);
        let mut pane = ui.new_child(
            UiBuilder::new()
                .max_rect(side.shrink(a.panel_padding))
                .id_salt("flow-inspector"),
        );
        pane.set_clip_rect(side.intersect(ui.clip_rect()));
        pane.horizontal(|ui| {
            let title = match panel {
                Panel::Style => "Topic style",
                Panel::Arrange => "Arrange topics",
                Panel::Links => "Links",
                Panel::Export => "Export map",
            };
            ui.label(tr(title).strong().color(c.accent_text));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("×").on_hover_text(tr("Close")).clicked() {
                    *cmd = Some(Command::Panel(panel));
                }
            });
        });
        pane.separator();
        let id = self.selected;
        ScrollArea::vertical()
            .id_salt(("flow-options", panel as u8))
            .auto_shrink([false, false])
            .show(&mut pane, |ui| {
                let result = match panel {
                    Panel::Arrange => {
                        self.arrange_panel(ui, a, c, cmd);
                        Ok(())
                    }
                    Panel::Style if self.selection.is_empty() => {
                        ui.label(tr("Select a topic to edit its style.").color(c.muted));
                        Ok(())
                    }
                    Panel::Style => {
                        let topic = self
                            .plot
                            .as_ref()
                            .and_then(|plot| plot.items.iter().find(|t| t.id == id))
                            .expect("selected topic in the synchronized plot");
                        self.inspector
                            .style(ui, a, c, flow, topic, &self.selection, cmd)
                    }
                    Panel::Links if self.selection.len() != 1 => {
                        ui.label(tr("Select one topic to edit its links.").color(c.muted));
                        Ok(())
                    }
                    Panel::Links => {
                        self.inspector
                            .links(ui, a, c, flow, id, self.linking.is_some(), cmd)
                    }
                    Panel::Export => {
                        self.inspector.export(ui, a, c, flow, cmd);
                        Ok(())
                    }
                };
                if let Err(message) = result {
                    self.error = Some(message.into());
                }
            });
    }
}
