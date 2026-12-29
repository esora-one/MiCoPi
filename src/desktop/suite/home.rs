use super::*;

/// Each product is one focusable target, including the illustration and caption.
pub(super) fn show(
    ui: &mut Ui,
    a: &Appearance,
    c: &theme::Colors,
    file: Option<&str>,
    dirty: bool,
    can_replace: bool,
) -> Option<(Destination, Option<Action>)> {
    let mut next = None;
    let gap = a.section_spacing.max(a.font_size);
    let width = (ui.available_width() - 2. * gap).clamp(1., a.font_size * 74.);
    let wide = width >= a.font_size * 46.;
    let height = a.font_size * if wide { 15. } else { 6. };
    let top = ((ui.available_height() - height - 10. * gap) * 0.38).max(gap);
    ScrollArea::vertical().id_salt("suite-home").show(ui, |ui| {
        ui.add_space(if wide { top } else { gap });
        ui.horizontal_top(|ui| {
            ui.add_space(((ui.available_width() - width) * 0.5).max(0.));
            ui.vertical(|ui| {
                ui.set_width(width);
                ui.label(
                    tr("Choose a workspace")
                        .font(theme::strong(ui.ctx(), a.font_size * 2.1))
                        .color(c.text),
                );
                ui.add_space(gap * 1.5);
                let cards = |ui: &mut Ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(gap);
                    let w = if wide { (width - 2. * gap) / 3. } else { width };
                    for (dest, description) in [
                        (Destination::Paint, "Draw and edit artwork"),
                        (Destination::Flow, "Explore a mind map"),
                        (Destination::Note, "Read Markdown notes"),
                    ] {
                        let (rect, response) =
                            ui.allocate_exact_size(vec2(w, height), Sense::click());
                        let response = response.on_hover_cursor(CursorIcon::PointingHand);
                        response.widget_info(|| {
                            WidgetInfo::labeled(WidgetType::Button, true, label(dest))
                        });
                        if response.clicked() {
                            next = Some((dest, None));
                        }
                        let hot = response.hovered() || response.has_focus();
                        let painter = ui.painter_at(rect);
                        let radius = theme::card_radius(a);
                        painter.rect(
                            rect,
                            radius,
                            if hot { c.raised } else { c.panel },
                            Stroke::new(
                                if hot { 2_f32 } else { 1_f32 },
                                if hot { c.accent_text } else { c.border },
                            ),
                            StrokeKind::Inside,
                        );
                        let offset = a.font_size * 1.45;
                        let center = if wide {
                            rect.center_top() + vec2(0., height * 0.32)
                        } else {
                            rect.left_center() + vec2(height * 0.6, 0.)
                        };
                        emblem(
                            &painter,
                            dest,
                            center,
                            if wide { height * 0.21 } else { height * 0.33 },
                            c,
                        );
                        let pos = if wide {
                            rect.left_bottom() + vec2(offset, -offset * 2.9)
                        } else {
                            rect.left_center() + vec2(height * 1.2, -offset)
                        };
                        painter.text(
                            pos,
                            Align2::LEFT_CENTER,
                            label(dest),
                            theme::strong(ui.ctx(), a.font_size * 1.55),
                            c.text,
                        );
                        painter.text(
                            pos + vec2(0., offset * 1.55),
                            Align2::LEFT_CENTER,
                            crate::i18n::text(description),
                            FontId::proportional(a.font_size),
                            c.muted,
                        );
                        let p = pos2(rect.right() - offset, pos.y);
                        let line = Stroke::new(1.6_f32, if hot { c.accent_text } else { c.muted });
                        painter.line_segment([p - vec2(10., 0.), p], line);
                        painter.line(vec![p - vec2(5., 5.), p, p + vec2(-5., 5.)], line);
                    }
                };
                if wide {
                    ui.horizontal(cards);
                } else {
                    ui.vertical(cards);
                }
                ui.add_space(gap * 1.5);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = a.section_spacing;
                    for (title, action) in
                        [("New Canvas", Action::New), ("Open Artwork", Action::Open)]
                    {
                        if ui
                            .add_enabled(can_replace, Button::new(tr(title)))
                            .clicked()
                        {
                            next = Some((Destination::Paint, Some(action)));
                        }
                    }
                    if file.is_none() && !dirty {
                        return;
                    }
                    ui.label(tr("Current Artwork").color(c.muted));
                    let name = file
                        .map(str::to_owned)
                        .unwrap_or_else(|| crate::i18n::text("Untitled").into_owned());
                    if ui
                        .button(format!("{}{}", if dirty { "* " } else { "" }, name))
                        .clicked()
                    {
                        next = Some((Destination::Paint, None));
                    }
                });
            });
        });
    });
    next
}

fn emblem(p: &Painter, dest: Destination, center: Pos2, r: f32, c: &theme::Colors) {
    let at = |x, y| center + vec2(x, y) * r;
    let color = match dest {
        Destination::Paint => c.blush,
        Destination::Flow => c.accent,
        _ => theme::rgb(0x75c7bf),
    };
    let ink = color.lerp_to_gamma(c.text, if c.dark { 0.12 } else { 0.42 });
    let soft = color.lerp_to_gamma(c.panel, 0.78);
    let line = Stroke::new(r * 0.065, ink);
    match dest {
        Destination::Paint => {
            for (i, (x, y)) in [(-0.2, 0.08), (0.14, 0.14), (0., -0.16)]
                .into_iter()
                .enumerate()
            {
                p.circle_filled(at(x, y), r * 0.72, [soft, c.accent, color][i]);
            }
            let mut curve = Vec::new();
            for i in 0..=48 {
                let t = i as f32 / 48.;
                curve.push(at(
                    (t - 0.5) * 2.1,
                    0.48 - (t * 1.1) + (t * std::f32::consts::TAU).sin() * 0.22,
                ));
            }
            p.line(curve, Stroke::new(r * 0.11, c.panel));
        }
        Destination::Flow => {
            for y in [-0.75, 0., 0.75] {
                p.line(
                    vec![at(-0.65, 0.), at(-0.08, 0.), at(0.23, y), at(0.58, y)],
                    line,
                );
                p.circle_filled(at(0.71, y), 0.21 * r, ink);
            }
            p.circle_filled(at(-0.65, 0.), 0.4 * r, soft);
            p.circle_stroke(at(-0.65, 0.), 0.4 * r, line);
        }
        Destination::Note => {
            p.rect_filled(
                Rect::from_min_max(at(-0.84, -0.73), at(0.48, 0.96)),
                r * 0.16,
                soft,
            );
            p.rect(
                Rect::from_min_max(at(-0.55, -0.94), at(0.78, 0.72)),
                r * 0.15,
                c.panel,
                line,
                StrokeKind::Inside,
            );
            for (y, width) in [(-0.47, 0.3), (-0.08, 0.51), (0.24, 0.45)] {
                p.line_segment([at(-0.27, y), at(width, y)], line);
            }
        }
        Destination::Home => unreachable!(),
    }
}
