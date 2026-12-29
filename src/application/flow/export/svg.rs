use super::*;
use std::fmt::Write;

fn escape(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\u{fffe}' | '\u{ffff}' => out.push('\u{fffd}'),
            _ => out.push(c),
        }
    }
    out
}

fn color(ink: Color32) -> String {
    format!("#{:02X}{:02X}{:02X}", ink.r(), ink.g(), ink.b())
}

fn point(p: Pos2) -> String {
    format!("{:.2},{:.2}", p.x, p.y)
}

pub(super) fn encode(scene: &Scene<'_>, width: u32, height: u32) -> Vec<u8> {
    let fonts = fonts::Fonts::new(scene);
    let r = scene.area;
    let mut out = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="{} {} {} {}" font-family="Segoe UI, Arial, Microsoft YaHei, sans-serif">
"#,
        r.left(),
        r.top(),
        r.width(),
        r.height()
    );
    if let Some(bg) = scene.background {
        writeln!(
            out,
            r#"<rect x="{}" y="{}" width="{}" height="{}" fill="{}"/>"#,
            r.left(),
            r.top(),
            r.width(),
            r.height(),
            color(bg)
        )
        .unwrap();
    }
    for element in &scene.elements {
        match *element {
            Element::Curve {
                points: [a, b, c, d],
                width,
                ink,
                dashed,
            } => {
                let dash = if dashed {
                    r#" stroke-dasharray="7 5""#
                } else {
                    ""
                };
                writeln!(out,r#"<path d="M{} C{} {} {}" fill="none" stroke="{}" stroke-width="{width}" stroke-linecap="round"{dash}/>"#,point(a),point(b),point(c),point(d),color(ink)).unwrap();
            }
            Element::Arrow([a, b, c], ink) => {
                writeln!(
                    out,
                    r#"<polygon points="{} {} {}" fill="{}"/>"#,
                    point(a),
                    point(b),
                    point(c),
                    color(ink)
                )
                .unwrap();
            }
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
                writeln!(out,r#"<g><title>{}</title><rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" rx="{radius:.2}" fill="{}" stroke="{}"/>"#,escape(label),rect.left(),rect.top(),rect.width(),rect.height(),color(fill),color(edge)).unwrap();
                for line in fonts.lines(label, rect, font, bold, rows) {
                    writeln!(out,r#"<text x="{:.2}" y="{:.2}" font-size="{font:.2}" font-weight="{}" fill="{}" textLength="{:.2}" lengthAdjust="spacingAndGlyphs" xml:space="preserve">{}</text>"#,line.origin.x,line.origin.y,if bold {600} else {400},color(fg),line.width,escape(&line.text)).unwrap();
                }
                out.push_str("</g>\n");
            }
        }
    }
    out.push_str("</svg>\n");
    out.into_bytes()
}
