//! Session-owned mind map. Flow history never borrows the painting journal.
use super::{ActionError, ActionResult, Operation, Session};
use crate::engine::flow::{
    check_text, Link, Placement, Position, Style, Tree, COORD_LIMIT, DEFAULT_TOPIC, MAX_CHARS,
    MAX_LABEL, ROOT,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};

mod batch;
mod export;
mod storage;
#[cfg(test)]
mod tests;

type Hash = [u8; 32];
fn invalid(reason: &str) -> ActionError {
    ActionError::new("invalid_flow", reason)
}

struct Outcome {
    bytes: Vec<u8>,
    hash: Hash,
    focus: u32,
}

impl Outcome {
    fn capture(tree: &Tree, focus: u32) -> Self {
        let bytes = serde_json::to_vec(tree).expect("serializable topic tree");
        Self {
            hash: Sha256::digest(&bytes).into(),
            bytes,
            focus,
        }
    }

    fn restore(&self, next_id: u32) -> Result<Tree, ActionError> {
        if Hash::from(Sha256::digest(&self.bytes)) != self.hash {
            return Err(invalid("Flow history failed its integrity check."));
        }
        let tree: Tree = serde_json::from_slice(&self.bytes)?;
        tree.validate(next_id).map_err(invalid)?;
        Ok(tree)
    }
}

#[derive(Default)]
struct History(VecDeque<Outcome>);
impl History {
    fn push(&mut self, value: Outcome) {
        self.0.push_back(value);
        let mut bytes = self.0.iter().map(|o| o.bytes.len()).sum::<usize>();
        while self.0.len() > 64 || bytes > 8 * 1024 * 1024 {
            bytes -= self.0.pop_front().unwrap().bytes.len();
        }
    }
}

pub struct Flow {
    tree: Tree,
    next_id: u32,
    revision: u64,
    generation: u64,
    focus: u32,
    undo: History,
    redo: History,
    saved: Option<Hash>,
    digest: Hash,
    file: Option<(PathBuf, Hash)>,
}

impl Default for Flow {
    fn default() -> Self {
        Self::create(Tree::new(DEFAULT_TOPIC), ROOT + 1, None, true)
    }
}

impl Session {
    pub fn flow(&self) -> &Flow {
        &self.flow
    }
}

impl Flow {
    pub fn tree(&self) -> &Tree {
        &self.tree
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn generation(&self) -> u64 {
        self.generation
    }
    pub fn dirty(&self) -> bool {
        self.saved != Some(self.digest)
    }
    pub fn path(&self) -> Option<&Path> {
        self.file.as_ref().map(|(p, _)| p.as_path())
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.0.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.0.is_empty()
    }

    fn create(tree: Tree, next_id: u32, file: Option<(PathBuf, Hash)>, clean: bool) -> Self {
        let digest = Outcome::capture(&tree, ROOT).hash;
        Self {
            tree,
            next_id,
            revision: 0,
            generation: 0,
            focus: ROOT,
            undo: History::default(),
            redo: History::default(),
            saved: clean.then_some(digest),
            digest,
            file,
        }
    }

    fn state(&self, include_nodes: bool) -> Value {
        let mut state = json!({"flow_revision": self.revision, "generation":self.generation,
            "node_id":self.focus, "node_count":self.tree.nodes().len(),
            "layout":self.tree.layout(), "link_count":self.tree.links().len(), "dirty":self.dirty(),
            "path":self.path(), "can_undo":self.can_undo(), "can_redo":self.can_redo()});
        if include_nodes {
            state["nodes"] = json!(self.tree.nodes());
            state["links"] = json!(self.tree.links());
        }
        state
    }

    fn travel(&mut self, undo: bool) -> Result<(), ActionError> {
        let (from, to) = if undo {
            (&mut self.undo, &mut self.redo)
        } else {
            (&mut self.redo, &mut self.undo)
        };
        let outcome = from.0.back().ok_or_else(|| {
            ActionError::new("flow_history", "No more Flow history in this direction.")
        })?;
        let restored = outcome.restore(self.next_id)?;
        to.push(Outcome::capture(&self.tree, self.focus));
        self.tree = restored;
        self.digest = outcome.hash;
        self.focus = outcome.focus;
        from.0.pop_back();
        self.revision += 1;
        Ok(())
    }

    /// Lay out a prospective insertion without reserving an ID or publishing
    /// history. Only the revision-checked add action can commit the draft.
    pub fn preview_add(
        &self,
        target: u32,
        placement: Placement,
        text: String,
    ) -> Result<(u32, Tree), ActionError> {
        let next = self
            .next_id
            .checked_add(1)
            .ok_or_else(|| invalid("Topic ID limit reached."))?;
        let mut candidate = self.tree.clone();
        candidate
            .add(self.next_id, target, placement, text)
            .map_err(invalid)?;
        candidate.validate(next).map_err(invalid)?;
        Ok((self.next_id, candidate))
    }

    fn edit(&mut self, op: Operation, args: &Value) -> Result<(), ActionError> {
        use Operation::*;
        let mut next = self.next_id;
        let id = args["id"].as_u64().unwrap_or_default() as u32;
        let target = args["target"].as_u64().unwrap_or_default() as u32;
        let placement = match args["placement"].as_str() {
            Some("after") => Placement::After,
            Some("before") => Placement::Before,
            _ => Placement::Child,
        };
        let text = || args["text"].as_str().unwrap().to_owned();
        let mut focus = id;
        let candidate = if op == FlowAdd {
            let (new_id, candidate) = self.preview_add(target, placement, text())?;
            focus = new_id;
            next += 1;
            candidate
        } else {
            let mut candidate = self.tree.clone();
            match op {
                FlowLayout => {
                    focus = self.focus;
                    candidate.set_layout(
                        serde_json::from_value(args["layout"].clone())?,
                        args["reset"] == true,
                    );
                }
                FlowNodesStyle | FlowNodesTranslate | FlowNodesArrange => {
                    focus = batch::Batch::parse(op, args)?.apply(&mut candidate)?;
                }
                FlowStyle => candidate
                    .style(id, serde_json::from_value(args["style"].clone())?)
                    .map_err(invalid)?,
                FlowPosition => candidate
                    .position(id, position(args)?, args["branch"] == true)
                    .map_err(invalid)?,
                FlowLinkAdd => candidate.add_link(link(args)),
                FlowLinkEdit => candidate
                    .change_link(id, target, Some(link(args)))
                    .map_err(invalid)?,
                FlowLinkRemove => candidate.change_link(id, target, None).map_err(invalid)?,
                FlowRename => candidate.rename(id, text()).map_err(invalid)?,
                FlowMove => candidate.relocate(id, target, placement).map_err(invalid)?,
                FlowDelete => focus = candidate.delete(id).map_err(invalid)?,
                FlowCollapse => candidate
                    .collapse(id, args["collapsed"] == true)
                    .map_err(invalid)?,
                _ => unreachable!(),
            }
            candidate.validate(next).map_err(invalid)?;
            candidate
        };
        if candidate != self.tree {
            let previous = match op {
                FlowAdd => target,
                FlowLayout => self.focus,
                FlowNodesStyle | FlowNodesTranslate | FlowNodesArrange => focus,
                _ => id,
            };
            self.undo.push(Outcome::capture(&self.tree, previous));
            self.redo.0.clear();
            self.digest = Outcome::capture(&candidate, focus).hash;
            self.tree = candidate;
            self.next_id = next;
            self.revision += 1;
        }
        self.focus = focus;
        Ok(())
    }

    fn import(source: &str) -> Result<Self, ActionError> {
        let preview = crate::ui::suite::markdown::Preview::read(String::new(), source.as_bytes())
            .map_err(invalid)?;
        let headings = &preview.headings;
        let Some(first) = headings.first() else {
            return Err(invalid("No Markdown headings found."));
        };
        let single = headings.iter().skip(1).all(|h| h.parent.is_some());
        let offset = if single { ROOT } else { ROOT + 1 };
        let mut tree = Tree::new(if single { &first.title } else { DEFAULT_TOPIC });
        for (i, h) in headings.iter().enumerate().skip(usize::from(single)) {
            let parent = h.parent.map_or(ROOT, |p| p as u32 + offset);
            tree.add(i as u32 + offset, parent, Placement::Child, h.title.clone())
                .map_err(invalid)?;
        }
        let next_id = headings.len() as u32 + offset;
        tree.validate(next_id).map_err(invalid)?;
        Ok(Self::create(tree, next_id, None, false))
    }
}

pub(crate) fn execute(session: &mut Session, op: Operation, args: Value) -> ActionResult {
    use Operation::*;
    let flow = &mut session.flow;
    if args["expected_flow_revision"]
        .as_u64()
        .is_some_and(|r| r != flow.revision)
    {
        return Err(ActionError::new(
            "flow_conflict",
            "The map changed. Refresh before editing.",
        ));
    }
    match op {
        FlowState => return Ok(flow.state(true)),
        FlowNew | FlowOpen | FlowImport => {
            if flow.dirty() && args["discard"] != true {
                return Err(ActionError::new(
                    "flow_unsaved",
                    "Save or explicitly discard the current map first.",
                ));
            }
            let mut replacement = match op {
                FlowOpen => storage::open(Path::new(args["path"].as_str().unwrap()))?,
                FlowImport => Flow::import(args["markdown"].as_str().unwrap())?,
                _ => Flow::create(
                    Tree::new(args["text"].as_str().unwrap_or(DEFAULT_TOPIC)),
                    ROOT + 1,
                    None,
                    args.get("text").is_none(),
                ),
            };
            replacement.revision = flow.revision + 1;
            replacement.generation = flow.generation + 1;
            *flow = replacement;
        }
        FlowExport => return export::write(flow, &args),
        FlowSave => {
            let path = args["path"]
                .as_str()
                .map(Path::new)
                .or_else(|| flow.path())
                .ok_or_else(|| invalid("Choose a .micoflow file first."))?;
            let saved = storage::save(flow, path, args["overwrite"] == true)?;
            flow.file = Some(saved);
            flow.saved = Some(flow.digest);
            flow.revision += 1;
        }
        FlowUndo | FlowRedo => flow.travel(op == FlowUndo)?,
        _ => flow.edit(op, &args)?,
    }
    Ok(flow.state(false))
}

fn position(args: &Value) -> Result<Position, ActionError> {
    let coordinate = |key: &str| {
        args[key]
            .as_i64()
            .and_then(|v| i32::try_from(v).ok())
            .filter(|v| (-COORD_LIMIT..=COORD_LIMIT).contains(v))
            .ok_or_else(|| invalid("Use whole map units between -131072 and 131072."))
    };
    Ok(Position {
        x: coordinate("x")?,
        y: coordinate("y")?,
    })
}

fn link(args: &Value) -> Link {
    Link {
        from: args["id"].as_u64().unwrap_or_default() as u32,
        to: args["target"].as_u64().unwrap_or_default() as u32,
        label: args["label"].as_str().unwrap_or_default().into(),
        color: args["color"].as_str().map(str::to_owned),
    }
}

pub(crate) fn validate_literal(op: Operation, args: &Value) -> Result<(), ActionError> {
    for key in ["id", "target", "expected_flow_revision"] {
        if args.get(key).is_some_and(|v| v.as_u64().is_none()) {
            return Err(ActionError::new(
                "invalid_arguments",
                format!("{key} needs an unsigned integer."),
            ));
        }
    }
    match op {
        Operation::FlowNodesStyle | Operation::FlowNodesTranslate | Operation::FlowNodesArrange => {
            batch::Batch::parse(op, args)?;
        }
        Operation::FlowPosition => {
            position(args)?;
        }
        Operation::FlowStyle => serde_json::from_value::<Style>(args["style"].clone())?
            .validate()
            .map_err(invalid)?,
        Operation::FlowLinkAdd | Operation::FlowLinkEdit => {
            link(args).validate().map_err(invalid)?
        }
        _ => {}
    }
    if let Some(text) = args["text"].as_str() {
        check_text(text).map_err(invalid)?;
    }
    if let Some(path) = args["path"].as_str() {
        if op == Operation::FlowExport {
            export::format(Path::new(path), args)?;
        } else {
            storage::check_path(Path::new(path))?;
        }
    }
    Ok(())
}

pub(crate) fn schema(op: Operation) -> Value {
    use Operation::*;
    let id = json!({"type":"integer","minimum":1,"maximum":u32::MAX - 1});
    let text = json!({"type":"string","minLength":1,"maxLength":MAX_CHARS});
    let placement = json!({"type":"string","enum":["child","before","after"],"default":"child"});
    let path = json!({"type":"string","minLength":1,"maxLength":32768,"description":"Path to a .micoflow file"});
    let color = json!({"type":"string","minLength":7,"maxLength":7,"description":"#RRGGBB"});
    let unit = json!({"type":"integer","minimum":-COORD_LIMIT,"maximum":COORD_LIMIT});
    let style = json!({"type":"object","additionalProperties":false,
          "description":"Replace the topic style. An empty object restores defaults.",
          "properties":{"fill":color,"stroke":color,"text":color,"bold":{"type":"boolean"},
             "shape":{"type":"string","enum":["rounded","rectangle","pill"]},
             "size":{"type":"string","enum":["small","normal","large"]}}});
    let (mut props, required) = match op {
        FlowNodesStyle | FlowNodesTranslate | FlowNodesArrange => batch::schema(op, &id, style),
        FlowExport => (export::schema(), vec!["path"]),
        FlowLayout => (
            json!({"layout":{"type":"string","enum":["balanced","right","free"]},
            "reset":{"type":"boolean","default":false,"description":"Forget saved free positions before arranging"}}),
            vec!["layout"],
        ),
        FlowStyle => (json!({"id":id,"style":style}), vec!["id", "style"]),
        FlowPosition => (
            json!({"id":id,"x":unit,"y":unit,"branch":{"type":"boolean","default":false}}),
            vec!["id", "x", "y"],
        ),
        FlowLinkAdd | FlowLinkEdit => (
            json!({"id":id,"target":id,"label":{"type":"string","maxLength":MAX_LABEL},"color":color}),
            vec!["id", "target"],
        ),
        FlowLinkRemove => (json!({"id":id,"target":id}), vec!["id", "target"]),
        FlowNew => (json!({"text":text}), vec![]),
        FlowOpen => (json!({"path":path}), vec!["path"]),
        FlowImport => (
            json!({"markdown":{"type":"string","minLength":1,"maxLength":1048576}}),
            vec!["markdown"],
        ),
        FlowSave => (
            json!({"path":path,"overwrite":{"type":"boolean","default":false}}),
            vec![],
        ),
        FlowAdd => (
            json!({"target":id,"placement":placement,"text":text}),
            vec!["target", "text"],
        ),
        FlowRename => (json!({"id":id,"text":text}), vec!["id", "text"]),
        FlowMove => (
            json!({"id":id,"target":id,"placement":placement}),
            vec!["id", "target"],
        ),
        FlowDelete => (json!({"id":id}), vec!["id"]),
        FlowCollapse => (
            json!({"id":id,"collapsed":{"type":"boolean"}}),
            vec!["id", "collapsed"],
        ),
        FlowState | FlowUndo | FlowRedo => (json!({}), vec![]),
        _ => unreachable!(),
    };
    if matches!(op, FlowNew | FlowOpen | FlowImport) {
        props["discard"] = json!({"type":"boolean","default":false});
    }
    if op != FlowState {
        props["expected_flow_revision"] = json!({"type":"integer","minimum":0});
    }
    json!({"type":"object","properties":props,"required":required,"additionalProperties":false})
}
