//! Export a snapshot of the visible map without touching the map's file,
//! selection, history or the current Paint document.
use super::{invalid, ActionError, ActionResult, Digest, Flow, Path, Sha256, Tree, Value};
use crate::{
    application::codec,
    engine::flow::{
        diagram::{self, Palette},
        layout,
    },
};
use ecolor::Color32;
use emath::{Pos2, Rect};
use serde_json::json;
mod fonts;
mod raster;
mod svg;

const MAX_SIDE: u32 = 16384;
const MAX_PIXELS: u64 = 16_777_216;
const MARGIN: f32 = 36.;

pub(super) fn schema() -> Value {
    json!({
        "path":{"type":"string","minLength":1,"maxLength":32768,"description":"Output .png or .svg file. Extension selects the format."},
        "format":{"type":"string","enum":["png","svg"],"description":"If specified, must match the extension."},
        "scale":{"type":"integer","minimum":1,"maximum":4,"default":1},
        "theme":{"type":"string","enum":["paper","graphite"],"default":"paper"},
        "transparent":{"type":"boolean","default":false},
        "overwrite":{"type":"boolean","default":false}
    })
}

pub(super) fn format(path: &Path, args: &Value) -> Result<&'static str, ActionError> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    let format = if ext.eq_ignore_ascii_case("png") {
        "png"
    } else if ext.eq_ignore_ascii_case("svg") {
        "svg"
    } else {
        return Err(invalid("Choose a .png or .svg file."));
    };
    if path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .contains(':')
        || path.to_string_lossy().contains('\0')
        || args["format"].as_str().is_some_and(|s| s != format)
    {
        return Err(invalid("Choose a regular file matching the export format."));
    }
    if args
        .get("scale")
        .is_some_and(|v| !matches!(v.as_u64(), Some(1..=4)))
    {
        return Err(invalid("Choose an integer export scale from 1 to 4."));
    }
    Ok(format)
}

fn guard(path: &Path, overwrite: bool) -> Result<(), ActionError> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if !meta.is_file() => return Err(invalid("Choose a regular output file.")),
        Ok(_) => {
            if !overwrite {
                return Err(ActionError::new(
                    "flow_file_exists",
                    "Choose a new name or confirm overwrite.",
                ));
            }
            if codec::is_project(path)? {
                return Err(invalid("Flow export cannot replace a Paint project."));
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(e) => return Err(e.into()),
    }
    Ok(())
}

fn frame(rects: &[Rect], links: &[diagram::Connection]) -> Rect {
    let bounds = diagram::bounds(rects, links).expand(MARGIN);
    Rect::from_min_max(bounds.min.floor(), bounds.max.ceil())
}

impl Flow {
    /// Report the exact export size for the desktop before opening the chooser.
    pub fn export_dimensions(&self, scale: u32) -> (u32, u32, bool) {
        let items = layout::visible(self.tree());
        let rects = diagram::rects(&items);
        let links = diagram::connections(self.tree(), &items, &rects);
        let r = frame(&rects, &links);
        let w = (r.width() as u32).saturating_mul(scale);
        let h = (r.height() as u32).saturating_mul(scale);
        (w, h, png_fits(w, h))
    }
}

fn png_fits(w: u32, h: u32) -> bool {
    w.max(h) <= MAX_SIDE && u64::from(w) * u64::from(h) <= MAX_PIXELS
}

pub(super) fn write(flow: &Flow, args: &Value) -> ActionResult {
    let path = Path::new(args["path"].as_str().unwrap());
    let format = format(path, args)?;
    let guard = || guard(path, args["overwrite"] == true);
    guard()?;
    let scale = args["scale"].as_u64().unwrap_or(1) as u32;
    let palette = Palette::export(args["theme"] == "graphite");
    let scene = Scene::build(flow.tree(), palette, args["transparent"] == true);
    let width = scene.area.width() as u32 * scale;
    let height = scene.area.height() as u32 * scale;
    let bytes = if format == "png" {
        if !png_fits(width, height) {
            return Err(ActionError::new("flow_export_size","PNG exceeds 16384 pixels per side or 16 megapixels. Reduce the scale or export SVG."));
        }
        raster::png(&scene, width, height, scale as f32)?
    } else {
        svg::encode(&scene, width, height)
    };
    codec::write_sibling(path, &bytes, guard)?;
    Ok(
        json!({"path":path,"format":format,"width":width,"height":height,
        "bytes":bytes.len(),"sha256":format!("{:x}",Sha256::digest(&bytes)),
        "flow_revision":flow.revision(),"node_count":scene.node_count,"link_count":scene.link_count}),
    )
}

struct Scene<'a> {
    area: Rect,
    background: Option<Color32>,
    elements: Vec<Element<'a>>,
    node_count: usize,
    link_count: usize,
}

enum Element<'a> {
    Curve {
        points: [Pos2; 4],
        width: f32,
        ink: Color32,
        dashed: bool,
    },
    Arrow([Pos2; 3], Color32),
    Card {
        rect: Rect,
        radius: f32,
        fill: Color32,
        edge: Color32,
        label: &'a str,
        font: f32,
        fg: Color32,
        bold: bool,
        rows: usize,
    },
}

impl<'a> Scene<'a> {
    fn build(tree: &'a Tree, palette: Palette, transparent: bool) -> Self {
        let items = layout::visible(tree);
        let rects = diagram::rects(&items);
        let links = diagram::connections(tree, &items, &rects);
        let area = frame(&rects, &links);
        let mut elements = Vec::new();
        for (i, t) in items.iter().enumerate().skip(1) {
            elements.push(Element::Curve {
                points: diagram::branch(rects[t.parent.unwrap()], rects[i]),
                ink: palette.branch_line(t, &tree.nodes()[t.source].style),
                width: if t.column.abs() == 1 { 2.35 } else { 1.6 },
                dashed: false,
            });
        }
        for link in &links {
            let ink = palette.link(&tree.links()[link.index]);
            elements.push(Element::Curve {
                points: link.curve,
                ink,
                width: 2.,
                dashed: true,
            });
            elements.push(Element::Arrow(link.arrow, ink));
        }
        for link in &links {
            if let Some(rect) = link.label {
                let info = &tree.links()[link.index];
                let ink = palette.link(info);
                elements.push(Element::Card {
                    rect,
                    radius: 12.,
                    fill: palette.panel,
                    edge: ink,
                    label: &info.label,
                    font: 12.,
                    fg: palette.text,
                    bold: false,
                    rows: 1,
                });
            }
        }
        for (t, &rect) in items.iter().zip(&rects) {
            let node = &tree.nodes()[t.source];
            let p = palette.topic(t, &node.style);
            elements.push(Element::Card {
                rect,
                radius: p.radius,
                fill: p.fill,
                edge: p.stroke,
                label: &node.text,
                font: p.font,
                fg: p.text,
                bold: p.bold,
                rows: 2,
            });
        }
        Self {
            area,
            background: (!transparent).then_some(palette.stage),
            elements,
            node_count: items.len(),
            link_count: links.len(),
        }
    }
}
