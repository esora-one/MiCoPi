//! Topic and link text can use a different script from the desktop catalog.
//! Keep the chosen UI face first and request extra coverage only on demand.
use super::*;
use crate::i18n::Language;
use egui::epaint::text::{FontInsert, FontPriority, InsertFontFamily};

#[derive(Default)]
pub(super) struct Coverage {
    checked: Option<(Language, u64)>,
}

impl Coverage {
    pub(super) fn ensure(&mut self, ctx: &Context, flow: &Flow) {
        let lang = crate::i18n::current();
        let key = (lang, flow.revision());
        if self.checked == Some(key) {
            return;
        }
        // A language switch queues replacement fonts for the next egui
        // pass. Inspect those faces, not the outgoing catalog's fonts.
        if self.checked.is_some_and(|(previous, _)| previous != lang) {
            self.checked = None;
            ctx.request_repaint();
            return;
        }
        self.checked = Some(key);
        let tree = flow.tree();
        let labels = tree
            .nodes()
            .iter()
            .map(|n| n.text.as_str())
            .chain(tree.links().iter().map(|l| l.label.as_str()));
        let mut han = false;
        let mut hangul = false;
        let regular = FontId::proportional(layout::FONT);
        ctx.fonts_mut(|fonts| {
            let check_han = matches!(lang, Language::Korean | Language::Japanese)
                && !fonts.definitions().font_data.contains_key("Flow Han");
            let check_hangul = lang != Language::Korean
                && !fonts.definitions().font_data.contains_key("Flow Hangul");
            for ch in labels.flat_map(str::chars) {
                if (!check_han || han) && (!check_hangul || hangul) {
                    break;
                }
                match ch {
                    '\u{3400}'..='\u{9fff}' if check_han && !han => {
                        han = !fonts.has_glyph(&regular, ch)
                    }
                    '\u{ac00}'..='\u{d7a3}' if check_hangul && !hangul => {
                        hangul = !fonts.has_glyph(&regular, ch)
                    }
                    _ => {}
                }
            }
        });
        if han {
            add(ctx, "Flow Han", &["msyh.ttc", "msyh.ttf", "simhei.ttf"]);
        }
        if hangul {
            add(ctx, "Flow Hangul", &["malgun.ttf", "gulim.ttc"]);
        }
    }
}

fn add(ctx: &Context, name: &str, paths: &[&str]) {
    let Some(bytes) = paths.iter().find_map(|file| {
        let bytes = std::fs::read(format!("C:/Windows/Fonts/{file}")).ok()?;
        ab_glyph::FontRef::try_from_slice(&bytes).ok()?;
        Some(bytes)
    }) else {
        return;
    };
    let mut families = vec![FontFamily::Proportional];
    let strong = theme::strong(ctx, layout::FONT).family;
    if strong != FontFamily::Proportional {
        families.push(strong);
    }
    ctx.add_font(FontInsert::new(
        name,
        FontData::from_owned(bytes),
        families
            .into_iter()
            .map(|family| InsertFontFamily {
                family,
                priority: FontPriority::Lowest,
            })
            .collect(),
    ));
    ctx.request_repaint();
}
