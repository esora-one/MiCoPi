//! Navigation owns presentation only. The existing editor keeps Paint's Session.
use super::*;
use crate::ui::suite::markdown::Preview;
use serde_json::{json, Value};

mod flow;
mod home;
mod note;

pub(super) struct Suite {
    pub(super) active: Destination,
    preview: Option<Preview>,
    flow: flow::View,
    note: note::View,
    launch_action: Option<Action>,
    error: Option<&'static str>,
}

impl Suite {
    pub(super) fn new(editor: &mut Editor, requested: Destination) -> Self {
        // Older customized workbench manifests still need a working way into Paint.
        let active = if editor
            .session
            .registry
            .actions
            .get("suite.switch")
            .is_some_and(|a| a.operation == Some(crate::application::Operation::SuiteSwitch))
        {
            requested
        } else {
            Destination::Paint
        };
        editor.session.suite_active = Some(active);
        Self {
            active,
            launch_action: None,
            preview: None,
            flow: Default::default(),
            note: Default::default(),
            error: None,
        }
    }

    pub(super) fn window_title(&self, artwork: &str, dirty: bool) -> String {
        let marker = if dirty { "* " } else { "" };
        match self.active {
            Destination::Paint => format!("{marker}{artwork} — MiCoPi Paint"),
            Destination::Home => format!("{marker}{}", crate::i18n::text("MiCoPi Home")),
            product => format!(
                "{} — MiCoPi {}{}",
                self.preview.as_ref().map_or("", |p| &p.name),
                label(product),
                if dirty { "  ·  Paint *" } else { "" }
            ),
        }
    }

    fn open_preview(&mut self, path: &std::path::Path) -> Result<(), &'static str> {
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let file = std::fs::File::open(path).map_err(|_| "Cannot read this Markdown file.")?;
        let preview = Preview::read(name, file)?;
        self.preview = Some(preview);
        self.flow = Default::default();
        self.note = Default::default();
        Ok(())
    }
}

fn label(dest: Destination) -> &'static str {
    match dest {
        Destination::Home => "Home",
        Destination::Paint => "Paint",
        Destination::Flow => "Flow",
        Destination::Note => "Note",
    }
}

impl Studio {
    pub(super) fn flow_unsaved(&self) -> bool {
        self.editor.session.flow().dirty()
    }

    pub(super) fn confirm_discard_flow(&self) -> bool {
        !self.flow_unsaved()
            || self
                .editor
                .native
                .as_ref()
                .is_some_and(Native::confirm_discard_flow)
    }

    pub(super) fn navigate(&mut self, ctx: &Context, destination: Destination) {
        if self.suite.active != destination {
            self.editor
                .core("suite.switch", json!({"destination":destination.id()}));
            ctx.request_repaint();
        }
    }

    pub(super) fn apply_destination(&mut self, ctx: &Context, target: &Value) {
        let Some(destination) = target.as_str().and_then(Destination::parse) else {
            return;
        };
        let launch = self.suite.launch_action.take();
        let blocked = self.switch_workspace_idle().is_err()
            || self.editor.adjusting_brush()
            || self.editor.straight_stroke.is_some()
            || self.editor.packets.iter().any(|p| {
                matches!(
                    p.phase,
                    crate::platform::windows::desktop_bridge::PenPhase::Down
                )
            })
            || self.preview.is_some()
            || self.editor.native.as_ref().is_some_and(Native::is_sizing)
            || ctx.input(|i| i.pointer.any_down());
        if blocked {
            let error = "Finish the current interaction before switching products.";
            self.editor.status = error.into();
            self.editor.session.suite_result =
                Some(json!({"status":"failed","destination":target,"error":error}));
            return;
        }
        if destination != self.suite.active {
            if let Some(id) = ctx.memory(|m| m.focused()) {
                ctx.memory_mut(|m| m.surrender_focus(id));
            }
            Popup::close_all(ctx);
            // Do not retain native handles to viewports that egui will destroy.
            // Their placement and tabs remain in the Paint dock tree.
            self.native_windows.clear();
            self.editor.headers.clear();
            self.editor.packets.clear();
            self.editor.pen_hover = None;
            self.editor.mouse_position = None;
            self.editor.canvas = Rect::NOTHING;
            self.editor.image_rect = Rect::NOTHING;
            self.suite.active = destination;
            self.editor.session.suite_active = Some(destination);
            self.editor.session.desktop_diagnostics = None;
            if let Some(ui) = self.editor.session.ui.as_object_mut() {
                ui.remove("windows.actual");
            }
            ctx.request_repaint();
        }
        if destination == Destination::Paint && !self.editor.blocked {
            if let Some(action) = launch {
                self.editor.actions.push(action);
            }
        }
        self.editor.session.suite_result = Some(json!({"status":"applied","destination":target}));
    }

    pub(super) fn suite_navigation(&mut self, ui: &mut Ui, rect: Rect) {
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(rect)
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                let a = &self.editor.settings.ui;
                ui.label(RichText::new("MiCoPi").font(theme::strong(ui.ctx(), a.font_size + 2.)));
                ui.add_space(a.section_spacing);
                for dest in Destination::ALL {
                    let title = if dest == Destination::Home {
                        tr(label(dest))
                    } else {
                        RichText::new(label(dest))
                    };
                    if ui
                        .selectable_label(self.suite.active == dest, title)
                        .clicked()
                    {
                        self.navigate(ui.ctx(), dest);
                    }
                }
            },
        );
    }

    pub(super) fn suite_frame(&mut self, ctx: &Context) {
        self.service_native_capture_waits(ctx, &[]);
        // OS close and explicit attached commands still use the host's normal guards.
        self.run_actions(ctx);
        self.draw_shell(ctx);
        let a = &self.editor.settings.ui;
        let c = theme::Colors::new(a);
        let mut next = None;
        CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(c.background)
                    .inner_margin(a.outer_padding),
            )
            .show(ctx, |ui| {
                if self.suite.active == Destination::Home {
                    let file = self
                        .editor
                        .session
                        .file
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .map(|n| n.to_string_lossy());
                    next = home::show(
                        ui,
                        a,
                        &c,
                        file.as_deref(),
                        self.editor.session.doc.dirty,
                        !self.editor.blocked,
                    );
                    return;
                }
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(a.panel_padding);
                    if ui.button(tr("Open Markdown…")).clicked() {
                        if let Some(path) = self
                            .editor
                            .native
                            .as_ref()
                            .and_then(Native::markdown_dialog)
                        {
                            self.suite.error = self.suite.open_preview(&path).err();
                        }
                    }
                    let preview = self.suite.preview.get_or_insert_with(example);
                    ui.add_space(a.panel_padding);
                    ui.add(Label::new(RichText::new(&preview.name).strong()).truncate())
                        .on_hover_text(&preview.name);
                    ui.add_space(a.panel_padding);
                    ui.label(tr("Read-only preview").color(c.muted));
                    if let Some(message) = self.suite.error {
                        ui.colored_label(ui.visuals().error_fg_color, tr(message));
                    }
                });
                ui.add_space(a.panel_padding);
                let preview = self.suite.preview.as_ref().unwrap();
                ui.push_id(self.suite.active, |ui| match self.suite.active {
                    Destination::Flow => self.suite.flow.show(ui, a, &c, preview),
                    Destination::Note => self.suite.note.show(ui, a, &c, preview),
                    _ => unreachable!(),
                });
            });
        if let Some((dest, action)) = next {
            if self
                .editor
                .core("suite.switch", json!({"destination":dest.id()}))
            {
                self.suite.launch_action = action;
                ctx.request_repaint();
            }
        }
    }
}

fn example() -> Preview {
    Preview::read(
        "Lanterns.md".into(),
        include_bytes!("lanterns.md").as_slice(),
    )
    .expect("valid bundled outline")
}

#[cfg(test)]
mod tests;
