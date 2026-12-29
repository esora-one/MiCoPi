//! Map-space drawing geometry shared by desktop, PNG and SVG.
//! No window, painter, font cache or selection state is needed here.
use super::{
    layout::{Topic, FONT},
    Link, Shape, Style, Tree, ROOT,
};
use ecolor::Color32;
use emath::{pos2, vec2, Pos2, Rect};
use std::collections::HashMap;

#[derive(Clone, Copy)]
pub struct Palette {
    pub stage: Color32,
    pub panel: Color32,
    pub text: Color32,
    pub accent: Color32,
    pub blush: Color32,
    pub dark: bool,
}

pub struct Paint {
    pub fill: Color32,
    pub stroke: Color32,
    pub text: Color32,
    pub radius: f32,
    pub bold: bool,
    pub font: f32,
}

pub fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

fn custom(value: &Option<String>) -> Option<Color32> {
    u32::from_str_radix(value.as_deref()?.strip_prefix('#')?, 16)
        .ok()
        .map(rgb)
}

fn legible(fill: Color32) -> Color32 {
    let light = |u: u8| {
        let v = u as f32 / 255.;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let luma = light(fill.r()) * 0.2126 + light(fill.g()) * 0.7152 + light(fill.b()) * 0.0722;
    if luma > 0.19 {
        rgb(0x221f2e)
    } else {
        Color32::WHITE
    }
}

impl Palette {
    pub fn export(dark: bool) -> Self {
        if dark {
            Self {
                stage: rgb(0x131217),
                panel: rgb(0x24222b),
                text: rgb(0xf1edf6),
                accent: rgb(0xb8a2e4),
                blush: rgb(0xf2b49c),
                dark,
            }
        } else {
            Self {
                stage: Color32::WHITE,
                panel: rgb(0xfcfbfe),
                text: rgb(0x2e2738),
                accent: rgb(0xb8a2e4),
                blush: rgb(0xf0a98f),
                dark,
            }
        }
    }

    pub fn branch(&self, id: u32) -> Color32 {
        let ink = match id % 5 {
            1 | 2 => self.accent,
            0 => rgb(0x71c8b5),
            3 => self.blush,
            _ => rgb(0x8dbbf0),
        };
        if self.dark {
            ink
        } else {
            ink.lerp_to_gamma(self.text, 0.28)
        }
    }

    pub fn branch_line(&self, t: &Topic, style: &Style) -> Color32 {
        custom(&style.stroke)
            .unwrap_or_else(|| self.branch(t.branch))
            .lerp_to_gamma(self.stage, 0.2)
    }

    pub fn link(&self, link: &Link) -> Color32 {
        custom(&link.color).unwrap_or_else(|| {
            if self.dark {
                rgb(0x78ded5)
            } else {
                rgb(0x087d82)
            }
        })
    }

    pub fn topic(&self, t: &Topic, style: &Style) -> Paint {
        let ink = self.branch(t.branch);
        let root = t.id == ROOT;
        let major = t.column.abs() == 1;
        let fill = custom(&style.fill).unwrap_or_else(|| {
            if root {
                self.panel
                    .lerp_to_gamma(self.accent, if self.dark { 0.39 } else { 0.46 })
            } else if major {
                self.panel
                    .lerp_to_gamma(ink, if self.dark { 0.20 } else { 0.16 })
            } else {
                self.panel
            }
        });
        let stroke = custom(&style.stroke)
            .unwrap_or_else(|| ink.lerp_to_gamma(fill, if root || major { 0.18 } else { 0.62 }));
        let text = custom(&style.text).unwrap_or_else(|| {
            if style.fill.is_some() {
                legible(fill)
            } else {
                self.text
            }
        });
        let radius = match style.shape {
            Shape::Rounded => 11.,
            Shape::Pill => t.size()[1] / 2.,
            Shape::Rectangle => 0.,
        };
        Paint {
            fill,
            stroke,
            text,
            radius,
            bold: style.bold.unwrap_or(root || major),
            font: FONT * style.size.scale() * if root { 1.1 } else { 1. },
        }
    }
}

pub fn rects(items: &[Topic]) -> Vec<Rect> {
    items
        .iter()
        .map(|t| {
            Rect::from_center_size(pos2(t.center.x as f32, t.center.y as f32), t.size().into())
        })
        .collect()
}

/// Use the facing edges when a free topic moves above or behind its parent.
pub fn branch(from: Rect, to: Rect) -> [Pos2; 4] {
    let delta = to.center() - from.center();
    let horizontal = delta.x.abs() > (from.width() + to.width()) * 0.5
        || delta.y.abs() < (from.height() + to.height()) * 0.5;
    let (a, b) = if horizontal {
        if delta.x >= 0. {
            (from.right_center(), to.left_center())
        } else {
            (from.left_center(), to.right_center())
        }
    } else if delta.y >= 0. {
        (from.center_bottom(), to.center_top())
    } else {
        (from.center_top(), to.center_bottom())
    };
    let d = if horizontal {
        vec2((b.x - a.x) * 0.55, 0.)
    } else {
        vec2(0., (b.y - a.y) * 0.55)
    };
    [a, a + d, b - d, b]
}

pub fn at([a, b, c, d]: [Pos2; 4], t: f32) -> Pos2 {
    let u = 1. - t;
    (a.to_vec2() * (u * u * u)
        + b.to_vec2() * (3. * u * u * t)
        + c.to_vec2() * (3. * u * t * t)
        + d.to_vec2() * (t * t * t))
        .to_pos2()
}

pub struct Connection {
    pub index: usize,
    pub curve: [Pos2; 4],
    pub arrow: [Pos2; 3],
    pub label: Option<Rect>,
}

impl Connection {
    pub fn bounds(&self) -> Rect {
        let mut r = Rect::from_points(&self.curve).union(Rect::from_points(&self.arrow));
        if let Some(label) = self.label {
            r = r.union(label);
        }
        r
    }
}

fn connection(index: usize, link: &Link, a: Rect, b: Rect) -> Connection {
    let delta = b.center() - a.center();
    // Opposite directions use opposite sides, even between siblings.
    let axis = if delta.x.abs() > delta.y.abs() * 1.7 {
        vec2(0., if delta.x >= 0. { -1. } else { 1. })
    } else {
        vec2(if delta.y >= 0. { 1. } else { -1. }, 0.)
    };
    let start = a.center() + axis * a.size() * 0.5;
    let end = b.center() + axis * b.size() * 0.5;
    let arc = (delta.length() * 0.23 + 44.).clamp(64., 200.);
    let bend = axis * arc;
    let along = axis.rot90();
    let extent = ((end - start).dot(axis)).max(0.);
    let curve = [
        start,
        start + bend + axis * extent,
        end + bend + axis * (extent - (end - start).dot(axis)),
        end,
    ];
    let arrow = [
        end,
        end + axis * 10. + along * 4.8,
        end + axis * 10. - along * 4.8,
    ];
    let label = (!link.label.is_empty()).then(|| {
        let width = link
            .label
            .chars()
            .map(|c| if c.is_ascii() { 7.5 } else { 13. })
            .sum::<f32>();
        Rect::from_center_size(at(curve, 0.5), vec2((width + 24.).clamp(42., 210.), 24.))
    });
    Connection {
        index,
        curve,
        arrow,
        label,
    }
}

pub fn connections(tree: &Tree, items: &[Topic], rects: &[Rect]) -> Vec<Connection> {
    if tree.links().is_empty() {
        return Vec::new();
    }
    let visible: HashMap<_, _> = items.iter().enumerate().map(|(i, t)| (t.id, i)).collect();
    tree.links()
        .iter()
        .enumerate()
        .filter_map(|(i, link)| {
            let a = rects[*visible.get(&link.from)?];
            let b = rects[*visible.get(&link.to)?];
            Some(connection(i, link, a, b))
        })
        .collect()
}

pub fn bounds(rects: &[Rect], links: &[Connection]) -> Rect {
    rects
        .iter()
        .copied()
        .chain(links.iter().map(Connection::bounds))
        .fold(Rect::NOTHING, Rect::union)
}
