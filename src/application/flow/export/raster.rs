//! A small antialiased CPU renderer. Work on strokes is proportional to the
//! length of the path, including long diagonals, not its bounding-box area.
use super::*;
use ab_glyph::{point, Font};
use emath::{pos2, Vec2};
use image::{ImageEncoder, Rgba, RgbaImage};

struct Canvas {
    pixels: RgbaImage,
    top_left: Pos2,
    scale: f32,
}

impl Canvas {
    fn map(&self, p: Pos2) -> Pos2 {
        ((p - self.top_left) * self.scale).to_pos2()
    }

    fn blend(&mut self, x: u32, y: u32, ink: Color32, coverage: f32) {
        if coverage <= 0. {
            return;
        }
        let Some(dst) = self.pixels.get_pixel_mut_checked(x, y) else {
            return;
        };
        let rgba = ink.to_array();
        if coverage >= 1. {
            *dst = Rgba(rgba);
            return;
        }
        let rest = (1. - coverage) * (dst[3] as f32 / 255.);
        let opacity = coverage + rest;
        for i in 0..3 {
            dst[i] = ((rgba[i] as f32 * coverage + dst[i] as f32 * rest) / opacity).round() as u8;
        }
        dst[3] = (opacity * 255.).round() as u8;
    }

    fn shade(&mut self, r: Rect, mut sample: impl FnMut(Pos2) -> (Color32, f32)) {
        for y in r.top().floor() as u32..(r.bottom().ceil() as u32).min(self.pixels.height()) {
            for x in r.left().floor() as u32..(r.right().ceil() as u32).min(self.pixels.width()) {
                let (ink, a) = sample(pos2(x as f32 + 0.5, y as f32 + 0.5));
                self.blend(x, y, ink, a);
            }
        }
    }

    fn card(&mut self, r: Rect, radius: f32, fill: Color32, edge: Color32) {
        let r = Rect::from_min_max(self.map(r.min), self.map(r.max));
        let radius = radius * self.scale;
        let half = self.scale * 0.5;
        let inner = r.size() * 0.5 - Vec2::splat(radius);
        self.shade(r.expand(half + 1.), |p| {
            let q = (p - r.center()).abs() - inner;
            let dist = q.max(Vec2::ZERO).length() + q.max_elem().min(0.) - radius;
            let border = (dist + half + 0.5).clamp(0., 1.);
            (fill.lerp_to_gamma(edge, border), half + 0.5 - dist)
        });
    }

    fn segment(&mut self, a: Pos2, b: Pos2, ink: Color32, radius: f32) {
        let v = b - a;
        let length = v.length_sq().max(0.00001);
        self.shade(Rect::from_two_pos(a, b).expand(radius + 1.), |p| {
            let t = ((p - a).dot(v) / length).clamp(0., 1.);
            (ink, radius + 0.5 - (a + v * t).distance(p))
        });
    }

    fn curve(&mut self, points: [Pos2; 4], width: f32, ink: Color32, dashed: bool) {
        let points = points.map(|p| self.map(p));
        let length = points.windows(2).map(|p| p[0].distance(p[1])).sum::<f32>();
        let steps = (length / (6. * self.scale)).ceil().max(12.) as usize;
        let mut a = points[0];
        let mut draw = true;
        let mut left = 7. * self.scale;
        for i in 1..=steps {
            let b = diagram::at(points, i as f32 / steps as f32);
            if dashed {
                let mut d = a.distance(b);
                while d > 0.0001 {
                    let step = d.min(left);
                    let end = a + (b - a) * (step / d);
                    if draw {
                        self.segment(a, end, ink, width * self.scale * 0.5);
                    }
                    left -= step;
                    d -= step;
                    a = end;
                    if left <= 0.0001 {
                        draw = !draw;
                        left = if draw { 7. } else { 5. } * self.scale;
                    }
                }
            } else {
                self.segment(a, b, ink, width * self.scale * 0.5);
            }
            a = b;
        }
    }

    fn arrow(&mut self, points: [Pos2; 3], ink: Color32) {
        let [a, b, c] = points.map(|p| self.map(p));
        let axis = ((b - a) + (c - a)).normalized();
        let side = axis.rot90();
        let length = 10. * self.scale;
        self.shade(Rect::from_points(&[a, b, c]).expand(1.), |p| {
            let y = (p - a).dot(axis);
            let x = (p - a).dot(side).abs();
            (ink, (length - y).min(y * 0.48 - x) + 0.5)
        });
    }

    fn line(&mut self, fonts: &fonts::Fonts, line: fonts::Line, em: f32, bold: bool, fg: Color32) {
        let mut origin = self.map(line.origin);
        for c in line.text.chars() {
            let l = fonts.letter(c, em, bold);
            let glyph =
                l.id.with_scale_and_position(l.scale * self.scale, point(origin.x, origin.y));
            if let Some(outline) = l.face.outline_glyph(glyph) {
                let min = outline.px_bounds().min;
                outline.draw(|x, y, coverage| {
                    self.blend(min.x as u32 + x, min.y as u32 + y, fg, coverage);
                });
            }
            origin.x += l.advance * self.scale;
        }
    }
}

pub(super) fn png(
    scene: &Scene<'_>,
    width: u32,
    height: u32,
    scale: f32,
) -> Result<Vec<u8>, ActionError> {
    let fonts = fonts::Fonts::new(scene);
    let bg = scene.background.unwrap_or(Color32::TRANSPARENT);
    let mut canvas = Canvas {
        pixels: RgbaImage::from_pixel(width, height, Rgba(bg.to_array())),
        top_left: scene.area.min,
        scale,
    };
    for element in &scene.elements {
        match *element {
            Element::Curve {
                points,
                width,
                ink,
                dashed,
            } => canvas.curve(points, width, ink, dashed),
            Element::Arrow(points, ink) => canvas.arrow(points, ink),
            Element::Card {
                rect,
                radius,
                fill,
                edge,
                label,
                font,
                fg,
                bold,
                rows,
            } => {
                canvas.card(rect, radius, fill, edge);
                for line in fonts.lines(label, rect, font, bold, rows) {
                    canvas.line(&fonts, line, font, bold, fg);
                }
            }
        }
    }
    let mut bytes = Vec::new();
    image::codecs::png::PngEncoder::new(&mut bytes)
        .write_image(
            &canvas.pixels,
            width,
            height,
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|e| ActionError::new("flow_export", e.to_string()))?;
    Ok(bytes)
}
