//! Measure once in map units. The raster and vector writers use the same
//! line breaks, cap the rows and keep the original string in SVG titles.
use super::*;
use ab_glyph::{Font, FontArc, GlyphId, ScaleFont};

pub(super) struct Fonts {
    regular: FontArc,
    strong: FontArc,
    fallback: Vec<FontArc>,
}

fn installed(names: &[&str]) -> Option<FontArc> {
    names.iter().find_map(|name| {
        let bytes = std::fs::read(name).ok()?;
        FontArc::try_from_vec(bytes).ok()
    })
}

pub(super) struct Letter<'a> {
    pub face: &'a FontArc,
    pub id: GlyphId,
    pub scale: f32,
    pub advance: f32,
}

pub(super) struct Line {
    pub text: String,
    pub width: f32,
    pub origin: Pos2,
}

impl Fonts {
    pub fn new(scene: &Scene<'_>) -> Self {
        let regular = installed(&[
            "C:/Windows/Fonts/segoeui.ttf",
            "/System/Library/Fonts/Supplemental/Arial.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        ])
        .unwrap_or_else(|| FontArc::try_from_slice(epaint_default_fonts::UBUNTU_LIGHT).unwrap());
        let strong = installed(&[
            "C:/Windows/Fonts/seguisb.ttf",
            "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
        ])
        .unwrap_or_else(|| regular.clone());
        let mut fallback = Vec::new();
        let mut missing = std::collections::BTreeSet::new();
        for element in &scene.elements {
            if let Element::Card { label, bold, .. } = element {
                let font = if *bold { &strong } else { &regular };
                missing.extend(label.chars().filter(|&ch| font.glyph_id(ch).0 == 0));
            }
        }
        // Only open large system faces if this particular map needs them.
        for paths in [
            &[
                "C:/Windows/Fonts/msyh.ttc",
                "C:/Windows/Fonts/msyh.ttf",
                "C:/Windows/Fonts/simhei.ttf",
                "/System/Library/Fonts/STHeiti Medium.ttc",
                "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            ][..],
            &[
                "C:/Windows/Fonts/YuGothM.ttc",
                "C:/Windows/Fonts/meiryo.ttc",
                "/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc",
            ],
            &[
                "C:/Windows/Fonts/malgun.ttf",
                "C:/Windows/Fonts/gulim.ttc",
                "/System/Library/Fonts/AppleSDGothicNeo.ttc",
            ],
            &[
                "C:/Windows/Fonts/seguisym.ttf",
                "/System/Library/Fonts/Apple Symbols.ttf",
            ],
        ] {
            if missing.is_empty() {
                break;
            }
            if let Some(face) = installed(paths) {
                let count = missing.len();
                missing.retain(|&ch| face.glyph_id(ch).0 == 0);
                if missing.len() != count {
                    fallback.push(face);
                }
            }
        }
        if !missing.is_empty() {
            fallback
                .push(FontArc::try_from_slice(epaint_default_fonts::NOTO_EMOJI_REGULAR).unwrap());
        }
        Self {
            regular,
            strong,
            fallback,
        }
    }

    pub fn letter(&self, c: char, em: f32, bold: bool) -> Letter<'_> {
        let main = if bold { &self.strong } else { &self.regular };
        let face = std::iter::once(main)
            .chain(&self.fallback)
            .find(|f| f.glyph_id(c).0 != 0)
            .unwrap_or(main);
        let id = face.glyph_id(c);
        let scale =
            em * face.height_unscaled() / face.units_per_em().unwrap_or(face.height_unscaled());
        let advance = face.as_scaled(scale).h_advance(id);
        Letter {
            face,
            id,
            scale,
            advance,
        }
    }

    pub fn lines(&self, label: &str, rect: Rect, em: f32, bold: bool, rows: usize) -> Vec<Line> {
        let cap = rect.width() - if rows == 1 { 12. } else { em * 1.6 };
        let advance = |c| self.letter(c, em, bold).advance;
        let mut remaining = label.trim();
        let mut lines = Vec::new();
        while !remaining.is_empty() && lines.len() < rows {
            let mut used = 0.;
            let mut end = remaining.len();
            let mut space = None;
            for (i, c) in remaining.char_indices() {
                if c.is_whitespace() {
                    space = Some(i);
                }
                used += advance(c);
                if used > cap {
                    end = i;
                    break;
                }
            }
            let clipped = end < remaining.len();
            let last = lines.len() + 1 == rows;
            if clipped && !last {
                if let Some(i) = space.filter(|i| *i > 0) {
                    end = i;
                }
            }
            let mut text = remaining[..end].trim_end().to_owned();
            let mut width: f32 = text.chars().map(advance).sum();
            if clipped && last {
                let dots = advance('…');
                while width + dots > cap {
                    let Some(c) = text.pop() else {
                        break;
                    };
                    width -= advance(c);
                }
                width += dots;
                text.push('…');
            }
            lines.push(Line {
                text,
                width,
                origin: rect.center(),
            });
            remaining = remaining[end..].trim_start();
        }
        let count = lines.len() as f32;
        for (i, line) in lines.iter_mut().enumerate() {
            line.origin.x -= line.width * 0.5;
            line.origin.y += ((i as f32 - (count - 1.) * 0.5) * 1.23 + 0.35) * em;
        }
        lines
    }
}
