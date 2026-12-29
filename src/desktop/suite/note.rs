use super::*;

#[derive(Default)]
pub(super) struct View {
    selected: Option<usize>,
    reset: bool,
}

impl View {
    pub(super) fn show(&mut self, ui: &mut Ui, a: &Appearance, c: &theme::Colors, doc: &Preview) {
        let row = a.control_height.max(a.font_size * 1.6);
        let mut jump = None;
        ui.horizontal_top(|ui| {
            if !doc.headings.is_empty() {
                let w = a.left_panel_width.min(ui.available_width() * 0.32);
                ui.allocate_ui(vec2(w, ui.available_height()), |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(w);
                        ui.label(tr("Document outline").strong().color(c.muted));
                        ui.add_space(a.panel_padding);
                        ScrollArea::vertical().id_salt("outline").show(ui, |ui| {
                            for (i, h) in doc.headings.iter().enumerate() {
                                ui.horizontal(|ui| {
                                    ui.add_space(h.depth as f32 * a.panel_padding);
                                    if ui
                                        .add(
                                            Button::selectable(self.selected == Some(i), &h.title)
                                                .truncate(),
                                        )
                                        .on_hover_text(&h.title)
                                        .clicked()
                                    {
                                        self.selected = Some(i);
                                        jump = Some(h.line);
                                    }
                                });
                            }
                        });
                    });
                });
            }
            ui.vertical(|ui| {
                Frame::new()
                    .fill(c.panel)
                    .corner_radius(a.corner_radius)
                    .inner_margin(a.section_spacing)
                    .show(ui, |ui| {
                        ui.set_min_size(ui.available_size());
                        let mut area = ScrollArea::both().id_salt("source").auto_shrink(false);
                        if !self.reset {
                            area = area.scroll_offset(Vec2::ZERO);
                            self.reset = true;
                        }
                        if let Some(line) = jump {
                            area = area.scroll_offset(vec2(0., line as f32 * row));
                        }
                        ui.spacing_mut().item_spacing.y = 0.;
                        area.show_rows(ui, row, doc.lines.len(), |ui, range| {
                            for i in range {
                                let heading =
                                    doc.headings.binary_search_by_key(&i, |h| h.line).ok();
                                let source = &doc.lines[i];
                                ui.horizontal(|ui| {
                                    ui.set_height(row);
                                    ui.add_sized(
                                        [a.font_size * 4., row],
                                        Label::new(
                                            RichText::new(format!("{:>5}", i + 1))
                                                .monospace()
                                                .color(c.muted),
                                        ),
                                    );
                                    ui.add_space(a.panel_padding);
                                    let text = RichText::new(source).monospace().size(a.font_size);
                                    let text = if heading.is_some() {
                                        text.color(c.accent_text).strong()
                                    } else {
                                        text.color(c.text)
                                    };
                                    ui.add(Label::new(text).extend().selectable(true));
                                });
                            }
                        });
                    });
            });
        });
    }
}
