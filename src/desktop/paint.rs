//! Paint owns the dock, canvas shortcuts and detached panel presentation.
//! Studio keeps the same Session and drafts while another product is visible.
use super::*;

impl Studio {
    pub(super) fn paint_frame(
        &mut self,
        ctx: &Context,
        frame_start: Instant,
        prior_input: u64,
        diagnostics_changed: bool,
        accept_shortcuts: bool,
    ) {
        if self.dock.find_tab(&Panel::Canvas).is_none() {
            self.editor.packets.clear();
            self.editor.brush_adjust = None;
            self.editor.symmetry_placement = None;
            self.editor.canvas = Rect::NOTHING;
            self.editor.image_rect = Rect::NOTHING;
        }
        if accept_shortcuts {
            self.editor.shortcuts(ctx);
        }
        self.run_actions(ctx);
        self.editor.blocked = self.settings_open
            || self.editor.palette.is_some()
            || self.editor.new_open
            || self.editor.geometry.is_some()
            || self.editor.export_draft.is_some()
            || self.editor.transform.is_some()
            || self.editor.liquify.is_some()
            || self.editor.command_form.is_some()
            || self.replay.open;
        self.editor.contact_draft_allowed = self.editor.contact_draft_modal()
            && !self.settings_open
            && (self.editor.palette.is_none() || self.editor.command_palette_open())
            && !self.editor.new_open
            && self.editor.export_draft.is_none()
            && (self.editor.transform.is_none() || self.editor.guarded_transform_modal())
            && (self.editor.command_form.is_none() || self.editor.guarded_command_form())
            && !self.replay.open;
        if self.editor.blocked
            && !self.editor.contact_draft_allowed
            && self.editor.movement_gesture.is_some()
        {
            self.editor.finish_stroke();
        }
        self.editor.headers.clear();
        self.draw_shell(ctx);
        let a = self.editor.settings.ui.clone();
        let colors = theme::Colors::for_context(ctx, &a);
        if self.dock.translations.tab_context_menu.close_button != crate::i18n::text("Hide Window")
        {
            self.dock.translations.tab_context_menu.close_button =
                localize("Hide Window").into_owned();
        }
        if self.dock.translations.tab_context_menu.eject_button != crate::i18n::text("Float Window")
        {
            self.dock.translations.tab_context_menu.eject_button =
                localize("Float Window").into_owned();
        }
        let main_docking_bounds = ctx.available_rect();
        ctx.data_mut(|d| d.insert_temp(Id::new("native-group-main-bounds"), main_docking_bounds));
        // Render the main tree independently; detached trees belong to real OS viewports.
        let separate = !ctx.embed_viewports();
        let mut main = DockState::new(vec![]);
        if separate {
            std::mem::swap(main.main_surface_mut(), self.dock.main_surface_mut());
            main.translations = self.dock.translations.clone();
        }
        CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(colors.background)
                    .inner_margin(Margin::same(a.outer_padding as i8)),
            )
            .show(ctx, |ui| {
                // Card shadows are known only after layout; reserve their slot beneath the dock.
                let shadows = ui.painter().add(Shape::Noop);
                let style = native_windows::dock_style(ctx, &a);
                let can_float = self.dock.iter_surfaces().filter(|s| !s.is_empty()).count() < 32;
                DockArea::new(if separate { &mut main } else { &mut self.dock })
                    .id(Id::new("micopi-workspace"))
                    .style(style)
                    .draggable_tabs(false)
                    .show_close_buttons(false)
                    .show_leaf_close_all_buttons(false)
                    .show_leaf_collapse_buttons(false)
                    .show_inside(
                        ui,
                        &mut panels::Viewer {
                            editor: &mut self.editor,
                            can_float,
                            native: None,
                            single_leaf: false,
                            focused: self.dock_before_focus.is_some(),
                        },
                    );
                let radius = theme::card_radius(&a);
                let soft = Shadow {
                    offset: [0, 1],
                    blur: 6,
                    spread: 0,
                    color: colors.shadow.gamma_multiply(0.7),
                };
                let cards: Vec<Shape> = self
                    .editor
                    .headers
                    .values()
                    .map(|h| soft.as_shape(h.card, radius).into())
                    .collect();
                ui.painter().set(shadows, Shape::Vec(cards));
                let rects: Vec<Rect> = self.editor.headers.values().map(|h| h.card).collect();
                group_bar::splitter_handles(ui, &rects, &a);
                // The title mark and status dot align with the outermost card edge.
                if let Some(left) = self
                    .editor
                    .headers
                    .values()
                    .map(|h| h.card.left())
                    .min_by(f32::total_cmp)
                {
                    ctx.data_mut(|d| d.insert_temp(Id::new("workspace-card-left"), left));
                }
            });
        if separate {
            std::mem::swap(main.main_surface_mut(), self.dock.main_surface_mut());
            self.absorb_native_surfaces(main);
            self.render_native_windows(ctx);
        }
        let area = ctx.content_rect();
        let area_changed = ctx.data_mut(|data| {
            let key = Id::new("reported-plugin-window-area");
            let changed = data.get_temp::<Rect>(key) != Some(area);
            if changed {
                data.insert_temp(key, area);
            }
            changed
        });
        if self.editor.session.ui.get("windows.actual").is_none()
            || (self.layout_changed.is_some() && !self.painting_active())
            || area_changed
        {
            self.report_windows();
        }
        if diagnostics_changed || self.editor.session.desktop_diagnostics.is_none() {
            self.report_diagnostics();
        }
        self.settings_window(ctx);
        self.editor.plugin_command_window(ctx);
        self.replay_window(ctx);
        self.editor.palette_ui(ctx);
        self.new_document_window(ctx);
        self.editor.canvas_geometry_window(ctx);
        self.editor.export_window(ctx);
        self.editor.transform_window(ctx);
        self.editor.liquify_window(ctx);
        self.editor.selected_merge_window(ctx);
        self.run_actions(ctx);
        let framework_focused = ctx.input(|i| i.focused);
        if let Some(diagnostics) = self.editor.session.desktop_diagnostics.as_mut() {
            if diagnostics["framework_focused"].as_bool() != Some(framework_focused) {
                diagnostics["framework_focused"] = serde_json::json!(framework_focused);
            }
        }
        if !framework_focused
            && self.editor.input_owned
            && self
                .dock
                .find_tab(&Panel::Canvas)
                .is_some_and(|(s, _, _)| s.is_main())
        {
            self.editor.finish_stroke();
            self.editor.pen_active = false;
        }
        self.editor.release_command_sync();
        self.editor.push_gui_parameters();
        self.editor.push_gui_view();
        let timings = &mut self.editor.session.drawing_performance;
        if timings.input_count() != prior_input {
            let now = Instant::now();
            timings.input_ui.observe(now.duration_since(frame_start));
            self.last_input_frame = Some(now);
        }
    }
}
