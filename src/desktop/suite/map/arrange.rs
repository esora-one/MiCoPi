//! Selection-wide placement controls. Commands use the same named modes
//! and minimum counts as the headless arrangement implementation.
use super::*;
use Arrangement::*;

fn caption(ui: &mut Ui, a: &Appearance, c: &theme::Colors, title: &str) {
    ui.add_space(a.item_spacing);
    ui.label(tr(title).small().color(c.muted));
}

fn alignment_icon(
    p: &Painter,
    center: Pos2,
    s: f32,
    ink: Color32,
    accent: Color32,
    mode: Arrangement,
) {
    let vertical = matches!(mode, Top | VerticalCenter | Bottom);
    let at = |x, y| {
        center
            + if vertical {
                vec2(y, x) * s
            } else {
                vec2(x, y) * s
            }
    };
    let side = match mode {
        Left | Top => -1.,
        Right | Bottom => 1.,
        _ => 0.,
    };
    p.line_segment(
        [at(side * 8., -8.), at(side * 8., 8.)],
        Stroke::new(s.max(1.), accent),
    );
    for (row, w) in [(-4., 11.), (3., 7.)] {
        let start = side * (6. - w * 0.5) - w * 0.5;
        let rect = Rect::from_two_pos(at(start, row - 1.6), at(start + w, row + 1.6));
        p.rect_filled(rect, s, ink);
    }
}

fn align_row(
    ui: &mut Ui,
    a: &Appearance,
    c: &theme::Colors,
    compact: bool,
    modes: [(Arrangement, &str); 3],
    cmd: &mut Option<Command>,
) {
    let width = ((ui.available_width() - 2. * ui.spacing().item_spacing.x) / 3.).max(1.);
    ui.horizontal(|ui| {
        for (mode, label) in modes {
            let text = crate::i18n::text(label);
            let (r, response) = ui.allocate_exact_size(
                vec2(width, a.control_height * if compact { 1.12 } else { 1.94 }),
                Sense::click(),
            );
            response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), text.as_ref())
            });
            if response.clicked() {
                *cmd = Some(Command::Align(mode));
            }
            let hover = response.hovered() || response.is_pointer_button_down_on();
            let p = ui.painter_at(r);
            let color = if hover { c.accent_text } else { c.text };
            p.rect_filled(
                r,
                a.corner_radius * 0.75,
                if hover { c.tint(0.28) } else { c.raised },
            );
            alignment_icon(
                &p,
                if compact {
                    r.center()
                } else {
                    r.center_top() + vec2(0., r.height() * 0.32)
                },
                a.font_size / 13.,
                color,
                c.accent_text,
                mode,
            );
            if !compact {
                let mut job = egui::text::LayoutJob::simple_singleline(
                    text.to_string(),
                    FontId::proportional(a.small_font_size),
                    color,
                );
                job.wrap = egui::text::TextWrapping::truncate_at_width((r.width() - 4.).max(1.));
                let label = p.layout_job(job);
                p.galley(
                    r.center_top() + vec2(0., r.height() * 0.75) - label.size() * 0.5,
                    label,
                    color,
                );
            }
            response
                .on_hover_text(text)
                .on_hover_cursor(CursorIcon::PointingHand);
        }
    });
}

fn pair(ui: &mut Ui, a: &Appearance, modes: [(Arrangement, &str); 2], cmd: &mut Option<Command>) {
    let width = ((ui.available_width() - ui.spacing().item_spacing.x) * 0.5).max(1.);
    ui.horizontal(|ui| {
        for (mode, label) in modes {
            if ui
                .add_sized(
                    vec2(width, a.control_height * 1.12),
                    Button::new(tr(label)).truncate(),
                )
                .on_hover_text(tr(label))
                .clicked()
            {
                *cmd = Some(Command::Align(mode));
            }
        }
    });
}

fn compact_pair(
    ui: &mut Ui,
    a: &Appearance,
    c: &theme::Colors,
    title: &str,
    modes: [Arrangement; 2],
    cmd: &mut Option<Command>,
) {
    let width = (a.control_height * 1.6).min(ui.available_width() * 0.22);
    ui.horizontal(|ui| {
        let remaining = (ui.available_width() - 2. * (width + ui.spacing().item_spacing.x)).max(1.);
        ui.add_sized(
            vec2(remaining, a.control_height),
            Label::new(tr(title).small().color(c.text)).truncate(),
        )
        .on_hover_text(tr(title));
        for (mode, icon, hint) in [(modes[0], "↔", "Horizontal"), (modes[1], "↕", "Vertical")] {
            if ui
                .add_sized(
                    vec2(width, a.control_height),
                    Button::new(RichText::new(icon).size(a.font_size * 1.25)),
                )
                .on_hover_text(tr(hint))
                .clicked()
            {
                *cmd = Some(Command::Align(mode));
            }
        }
    });
}

impl View {
    pub(super) fn arrange_panel(
        &self,
        ui: &mut Ui,
        a: &Appearance,
        c: &theme::Colors,
        cmd: &mut Option<Command>,
    ) {
        let compact = ui.clip_rect().height() < a.control_height * 16.5;
        let count = self.selection.len();
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(format!("{}  {count}", crate::i18n::text("Selected"))).strong());
            if ui
                .small_button(tr("Select All"))
                .on_hover_text("Ctrl+A")
                .clicked()
            {
                *cmd = Some(Command::SelectAll);
            }
        });
        if count < 2 {
            ui.label(tr("Ctrl+click topics or drag a box around them.").color(c.muted));
        }
        let free = self.layout == MapLayout::Free;
        if !free {
            ui.label(tr("Switch to Free layout to arrange topics.").color(c.muted));
            if ui
                .button(tr("Switch to Free").color(c.accent_text))
                .clicked()
            {
                *cmd = Some(Command::Arrange(MapLayout::Free, false));
            }
        }
        ui.add_enabled_ui(free && count >= 2, |ui| {
            if !compact {
                caption(ui, a, c, "Auto arrange");
            }
            pair(
                ui,
                a,
                [(TidyRow, "Tidy row"), (TidyColumn, "Tidy column")],
                cmd,
            );
            caption(ui, a, c, "Align to selection");
            align_row(
                ui,
                a,
                c,
                compact,
                [
                    (Left, "Left"),
                    (HorizontalCenter, "Center"),
                    (Right, "Right"),
                ],
                cmd,
            );
            align_row(
                ui,
                a,
                c,
                compact,
                [(Top, "Top"), (VerticalCenter, "Middle"), (Bottom, "Bottom")],
                cmd,
            );
        });
        ui.separator();
        ui.add_enabled_ui(free && count >= 3, |ui| {
            if compact {
                compact_pair(
                    ui,
                    a,
                    c,
                    "Equal gaps",
                    [DistributeHorizontalGaps, DistributeVerticalGaps],
                    cmd,
                );
                compact_pair(
                    ui,
                    a,
                    c,
                    "Equal centers",
                    [DistributeHorizontalCenters, DistributeVerticalCenters],
                    cmd,
                );
                return;
            }
            caption(ui, a, c, "Equal gaps");
            pair(
                ui,
                a,
                [
                    (DistributeHorizontalGaps, "Horizontal"),
                    (DistributeVerticalGaps, "Vertical"),
                ],
                cmd,
            );
            caption(ui, a, c, "Equal centers");
            pair(
                ui,
                a,
                [
                    (DistributeHorizontalCenters, "Horizontal"),
                    (DistributeVerticalCenters, "Vertical"),
                ],
                cmd,
            );
        });
        if count < 3 {
            ui.label(
                tr("Select at least three topics to distribute.")
                    .small()
                    .color(c.muted),
            );
        }
        if compact {
            return;
        }
        ui.separator();
        let mut snap = self.snap;
        if ui
            .add_enabled(free, egui::Checkbox::new(&mut snap, tr("Snap to topics")))
            .changed()
        {
            *cmd = Some(Command::Snap);
        }
        ui.label(
            tr("Hold Alt while dragging to bypass snapping.")
                .small()
                .color(c.muted),
        );
    }
}
