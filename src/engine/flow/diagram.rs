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

#[derive(Clone, Copy)]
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

// A bounded spatial index keeps routing independent of the canvas zoom and
// avoids scanning every topic at every sample of a long link.
#[derive(Default)]
struct Obstacles(HashMap<(i32, i32), Vec<Rect>>);

impl Obstacles {
    fn cells(r: Rect) -> impl Iterator<Item = (i32, i32)> {
        let cell = |v: f32| (v / 128.).floor() as i32;
        (cell(r.left())..=cell(r.right()))
            .flat_map(move |x| (cell(r.top())..=cell(r.bottom())).map(move |y| (x, y)))
    }
    fn add(&mut self, r: Rect) {
        for key in Self::cells(r) {
            self.0.entry(key).or_default().push(r);
        }
    }
    fn intersects(&self, r: Rect) -> bool {
        Self::cells(r).any(|key| {
            self.0
                .get(&key)
                .is_some_and(|rs| rs.iter().any(|other| r.intersects(*other)))
        })
    }
}

fn route(index: usize, link: &Link, a: Rect, b: Rect, obstacles: &Obstacles) -> Connection {
    let delta = b.center() - a.center();
    let horizontal = delta.x.abs() > delta.y.abs() * 1.7;
    // Reverse links start on opposite sides. If the preferred side is
    // blocked, try the gap between the endpoints and several shorter or
    // wider arcs. Never change document geometry to create a route.
    let axis = if horizontal {
        vec2(0., if delta.x >= 0. { -1. } else { 1. })
    } else {
        vec2(if delta.y >= 0. { 1. } else { -1. }, 0.)
    };
    let width = link
        .label
        .chars()
        .map(|c| if c.is_ascii() { 7.5 } else { 13. })
        .sum::<f32>();
    let size = vec2((width + 24.).clamp(42., 210.), 24.);
    let bend = (delta.length() * 0.23 + 44.).clamp(64., 200.);
    let mut best = None;
    let mut cost = usize::MAX;
    for factor in [1_f32, 0., 0.55, -1., 1.8, -1.8] {
        let (curve, incoming) = if factor == 0. {
            let forward = if horizontal {
                vec2(delta.x.signum(), 0.)
            } else {
                vec2(0., delta.y.signum())
            };
            let offset = axis * a.size().min(b.size()) * if horizontal { 0.12 } else { 0.23 };
            let start = a.center() + forward * a.size() * 0.5 + offset;
            let end = b.center() - forward * b.size() * 0.5 + offset;
            let gap = (end - start).dot(forward);
            if gap < 26. {
                continue;
            }
            let d = forward * gap * 0.48;
            ([start, start + d, end - d, end], -forward)
        } else {
            let out = axis * factor.signum();
            let start = a.center() + out * a.size() * 0.5;
            let end = b.center() + out * b.size() * 0.5;
            let depth = (end - start).dot(out);
            let d = out * (bend * factor.abs() + depth.max(0.));
            ([start, start + d, end + d - out * depth, end], out)
        };
        let side = incoming.rot90() * 4.8;
        let tip = curve[3];
        let base = tip + incoming * 10.;
        let arrow = [tip, base + side, base - side];
        let mut label = None;
        let mut score = 0;
        if !link.label.is_empty() {
            for t in [0.5, 0.36, 0.64] {
                let r = Rect::from_center_size(at(curve, t), size);
                label = Some(r);
                if !obstacles.intersects(r.expand(4.)) {
                    break;
                }
                label = None;
            }
            if label.is_none() {
                score += 100;
                label = Some(Rect::from_center_size(at(curve, 0.5), size));
            }
        }
        let samples = (delta.length() / 16.).clamp(12., 64.) as usize;
        for i in 1..samples {
            let p = at(curve, i as f32 / samples as f32);
            if obstacles.intersects(Rect::from_min_max(p, p)) {
                score += 1;
            }
            if score >= cost {
                break;
            }
        }
        if score < cost {
            best = Some(Connection {
                index,
                curve,
                arrow,
                label,
            });
            cost = score;
            if cost == 0 {
                break;
            }
        }
    }
    best.expect("the first arc always supplies a route")
}

pub fn connections(tree: &Tree, items: &[Topic], rects: &[Rect]) -> Vec<Connection> {
    if tree.links().is_empty() {
        return Vec::new();
    }
    let mut blockers = Obstacles::default();
    for &r in rects {
        blockers.add(r);
    }
    let visible: HashMap<_, _> = items.iter().enumerate().map(|(i, t)| (t.id, i)).collect();
    tree.links()
        .iter()
        .enumerate()
        .filter_map(|(i, link)| {
            let a = rects[*visible.get(&link.from)?];
            let b = rects[*visible.get(&link.to)?];
            let edge = route(i, link, a, b, &blockers);
            if let Some(label) = edge.label {
                blockers.add(label);
            }
            Some(edge)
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
