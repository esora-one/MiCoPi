//! Multi-topic commands take explicit IDs. The view selection never becomes
//! hidden input to a workflow, a headless client or an attached editor.
use super::{invalid, ActionError, Operation, Style, Tree, Value, COORD_LIMIT};
use crate::engine::flow::{Arrangement, MAX_NODES};
use serde_json::json;
use std::collections::HashSet;

pub(super) fn schema(op: Operation, id: &Value, mut style: Value) -> (Value, Vec<&'static str>) {
    use Operation::*;
    let ids = json!({"type":"array","minItems":if op==FlowNodesArrange {2}else{1},
        "maxItems":MAX_NODES,"items":id,"description":"Distinct visible topic IDs. The first is the suggested focus."});
    match op {
        FlowNodesStyle => {
            style["description"] = json!(
                "Set only these properties on each topic. Omitted fields keep their own values."
            );
            (
                json!({"ids":ids,"style":style,
                "clear":{"type":"array","minItems":1,"maxItems":4,
                "items":{"type":"string","enum":["fill","stroke","text","bold"]},
                "description":"Restore automatic values for these fields. Do not set and clear the same field."},
                "reset":{"type":"boolean","description":"Restore the entire default style. Use alone with ids."}}),
                vec!["ids"],
            )
        }
        FlowNodesTranslate => {
            let delta = json!({"type":"integer","minimum":-2*COORD_LIMIT,"maximum":2*COORD_LIMIT});
            (
                json!({"ids":ids,"dx":delta,"dy":delta}),
                vec!["ids", "dx", "dy"],
            )
        }
        FlowNodesArrange => (
            json!({"ids":ids,"mode":{"type":"string","enum":Arrangement::ALL,
            "description":"Free layout. Align to the selection, distribute at least three topics between fixed endpoints, or tidy two or more into a row or column."}}),
            vec!["ids", "mode"],
        ),
        _ => unreachable!(),
    }
}

struct Patch {
    values: Style,
    fill: bool,
    stroke: bool,
    text: bool,
    bold: bool,
    shape: bool,
    size: bool,
}

impl Patch {
    fn parse(args: &Value) -> Result<Self, ActionError> {
        let style = &args["style"];
        let reset = args["reset"] == true;
        let mut clear = HashSet::new();
        if let Some(keys) = args["clear"].as_array() {
            for key in keys {
                let key = key.as_str().unwrap();
                if !clear.insert(key) || style.get(key).is_some() {
                    return Err(invalid("Set or clear each style property only once."));
                }
            }
        }
        if reset && (args.get("style").is_some() || !clear.is_empty()) {
            return Err(invalid("Use Reset style on its own."));
        }
        if !reset && clear.is_empty() && style.as_object().is_none_or(|s| s.is_empty()) {
            return Err(invalid("Choose a style property to change."));
        }
        let values = if style.is_null() {
            Style::default()
        } else {
            serde_json::from_value::<Style>(style.clone())?
        };
        values.validate().map_err(invalid)?;
        let changes = |key: &str| reset || clear.contains(key) || style.get(key).is_some();
        Ok(Self {
            values,
            fill: changes("fill"),
            stroke: changes("stroke"),
            text: changes("text"),
            bold: changes("bold"),
            shape: changes("shape"),
            size: changes("size"),
        })
    }

    fn apply(&self, style: &mut Style) {
        if self.fill {
            style.fill.clone_from(&self.values.fill);
        }
        if self.stroke {
            style.stroke.clone_from(&self.values.stroke);
        }
        if self.text {
            style.text.clone_from(&self.values.text);
        }
        if self.bold {
            style.bold = self.values.bold;
        }
        if self.shape {
            style.shape = self.values.shape;
        }
        if self.size {
            style.size = self.values.size;
        }
    }
}

enum Edit {
    Style(Patch),
    Translate(i32, i32),
    Arrange(Arrangement),
}

pub(super) struct Batch {
    ids: HashSet<u32>,
    focus: u32,
    edit: Edit,
}

impl Batch {
    pub(super) fn parse(op: Operation, args: &Value) -> Result<Self, ActionError> {
        use Operation::*;
        let raw = args["ids"]
            .as_array()
            .ok_or_else(|| invalid("Choose existing, visible topics."))?;
        let mut ids = HashSet::with_capacity(raw.len());
        let mut focus = None;
        for v in raw {
            let id = v
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .filter(|&n| n > 0 && n < u32::MAX && ids.insert(n))
                .ok_or_else(|| invalid("Choose distinct whole topic IDs."))?;
            focus.get_or_insert(id);
        }
        let focus = focus.ok_or_else(|| invalid("Choose existing, visible topics."))?;
        let delta = |key: &str| {
            args[key]
                .as_i64()
                .and_then(|v| i32::try_from(v).ok())
                .filter(|v| (-2 * COORD_LIMIT..=2 * COORD_LIMIT).contains(v))
                .ok_or_else(|| invalid("Use a whole map offset."))
        };
        let edit = match op {
            FlowNodesStyle => Edit::Style(Patch::parse(args)?),
            FlowNodesTranslate => Edit::Translate(delta("dx")?, delta("dy")?),
            FlowNodesArrange => {
                let mode: Arrangement = serde_json::from_value(args["mode"].clone())?;
                if ids.len() < mode.minimum() {
                    return Err(invalid("Select more topics for this arrangement."));
                }
                Edit::Arrange(mode)
            }
            _ => unreachable!(),
        };
        Ok(Self { ids, focus, edit })
    }

    pub(super) fn apply(self, candidate: &mut Tree) -> Result<u32, ActionError> {
        let targets = candidate.visible_targets(&self.ids).map_err(invalid)?;
        match self.edit {
            Edit::Style(patch) => {
                for i in targets {
                    patch.apply(&mut candidate.nodes[i].style);
                }
            }
            Edit::Translate(dx, dy) => candidate
                .translate_topics(&targets, dx, dy)
                .map_err(invalid)?,
            Edit::Arrange(mode) => candidate.arrange_topics(&targets, mode).map_err(invalid)?,
        }
        Ok(self.focus)
    }
}
