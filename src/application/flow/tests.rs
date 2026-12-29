use super::*;
mod batch;
use crate::{application::Action, plugins::Registry};

fn session() -> Session {
    let registry = Registry::bundled();
    assert!(
        registry.states.contains_key("workbench.flow"),
        "{:?}",
        registry.diagnostics
    );
    Session::new(registry).unwrap()
}
fn call(s: &mut Session, id: &str, args: Value) -> Value {
    let paint = s.revision;
    let reply = s.apply(Action::new(id, args)).unwrap();
    assert_eq!(reply["revision"], paint);
    assert_eq!(s.revision, paint);
    reply["result"].clone()
}
fn state(s: &mut Session) -> Value {
    call(s, "flow.state", json!({}))
}
fn reject(s: &mut Session, id: &str, args: Value) -> String {
    let before = state(s);
    let error = s.apply(Action::new(id, args)).unwrap_err();
    assert_eq!(before, state(s));
    error.code
}
fn add(s: &mut Session, target: u32, text: &str) -> u32 {
    call(s, "flow.node.add", json!({"target":target,"text":text}))["node_id"]
        .as_u64()
        .unwrap() as u32
}
fn path(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target/test-output/flow")
        .join(format!(
            "{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

#[test]
fn flow_branch_edits_are_ordered_and_undo_as_one_without_paint_effects() {
    let mut s = session();
    let paint = s.state();
    let journal = s.journal.as_ref().map(|j| j.entries.len());
    let a = add(&mut s, ROOT, "Sketch");
    let child = add(&mut s, a, "街並み🌙");
    let b = add(&mut s, ROOT, "Ink");
    let c = add(&mut s, b, "Pens");
    call(
        &mut s,
        "flow.node.collapse",
        json!({"id":b,"collapsed":true}),
    );
    let before = state(&mut s);
    let moved = call(&mut s, "flow.node.move", json!({"id":a,"target":b}));
    assert_eq!(moved["flow_revision"], 6);
    let after = state(&mut s);
    let nodes = after["nodes"].as_array().unwrap();
    assert_eq!(
        nodes
            .iter()
            .map(|n| n["id"].as_u64().unwrap() as u32)
            .collect::<Vec<_>>(),
        [ROOT, b, c, a, child]
    );
    assert_eq!(nodes[1]["collapsed"], false);
    assert_eq!(nodes[3]["parent"], b);
    assert_eq!(nodes[4]["parent"], a);
    call(&mut s, "flow.undo", json!({}));
    assert_eq!(state(&mut s)["nodes"], before["nodes"]);
    call(&mut s, "flow.redo", json!({}));
    assert_eq!(state(&mut s)["nodes"], after["nodes"]);
    call(
        &mut s,
        "flow.node.move",
        json!({"id":a,"target":c,"placement":"before"}),
    );
    assert_eq!(s.flow().tree().nodes()[3].id, child);
    call(
        &mut s,
        "flow.node.move",
        json!({"id":a,"target":b,"placement":"after"}),
    );
    assert_eq!(s.flow().tree().node(a).unwrap().parent, Some(ROOT));
    let removed = call(&mut s, "flow.node.delete", json!({"id":a}));
    assert_eq!(removed["node_count"], 3);
    assert!(s.flow().tree().node(child).is_none());
    call(&mut s, "flow.undo", json!({}));
    assert_eq!(s.flow().tree().node(child).unwrap().text, "街並み🌙");
    assert_eq!(s.state(), paint);
    assert_eq!(s.journal.as_ref().map(|j| j.entries.len()), journal);
}

#[test]
fn flow_rejects_cycles_root_moves_invalid_edits_and_stale_clients() {
    let mut s = session();
    let a = add(&mut s, ROOT, "α");
    let b = add(&mut s, a, "β");
    for (id, args) in [
        (
            "flow.node.add",
            json!({"target":1,"placement":"after","text":"x"}),
        ),
        ("flow.node.add", json!({"target":b,"text":"x","extra":0})),
        (
            "flow.node.move",
            json!({"id":a,"target":b,"placement":"before"}),
        ),
        ("flow.node.move", json!({"id":ROOT,"target":a})),
        ("flow.node.move", json!({"id":a,"target":a})),
        (
            "flow.node.move",
            json!({"id":b,"target":a,"placement":"left"}),
        ),
        ("flow.node.delete", json!({"id":ROOT})),
        ("flow.node.collapse", json!({"id":b,"collapsed":true})),
        ("flow.node.rename", json!({"id":a,"text":"  "})),
        ("flow.node.rename", json!({"id":a,"text":"a\nb"})),
        (
            "flow.node.rename",
            json!({"id":b,"text":"あ".repeat(MAX_CHARS+1)}),
        ),
        ("flow.node.rename", json!({"id":99,"text":"x"})),
        ("flow.node.rename", json!({"id":2.0,"text":"x"})),
        ("flow.undo", json!({"expected_flow_revision":0.0})),
        ("flow.save", json!({})),
        ("flow.open", json!({"path":"x.md","discard":true})),
    ] {
        reject(&mut s, id, args);
    }
    assert_eq!(
        reject(
            &mut s,
            "flow.node.rename",
            json!({"id":a,"text":"x","expected_flow_revision":1})
        ),
        "flow_conflict"
    );
    assert_eq!(reject(&mut s, "flow.new", json!({})), "flow_unsaved");
    assert_eq!(
        reject(&mut s, "flow.import", json!({"markdown":"# x"})),
        "flow_unsaved"
    );
    call(
        &mut s,
        "flow.node.rename",
        json!({"id":b,"text":"β","expected_flow_revision":2}),
    );
    assert_eq!(s.flow().revision(), 2);
    call(&mut s, "flow.undo", json!({}));
    assert!(add(&mut s, a, "γ") > b);
    reject(&mut s, "flow.redo", json!({}));
}

#[test]
fn flow_history_is_bounded_and_verifies_outcomes_before_restore() {
    let mut s = session();
    for i in 0..70 {
        call(
            &mut s,
            "flow.node.rename",
            json!({"id":1,"text":format!("Idea {i}")}),
        );
    }
    assert_eq!(s.flow.undo.0.len(), 64);
    s.flow.undo.0.back_mut().unwrap().bytes[0] ^= 1;
    reject(&mut s, "flow.undo", json!({}));
    assert_eq!(s.flow.undo.0.len(), 64);
    assert!(!s.flow().can_redo());
}

#[test]
fn flow_micoflow_round_trip_tracks_saved_content_and_independent_ids() {
    let mut s = session();
    let file = path("旅程.micoflow");
    let a = add(&mut s, ROOT, "駅🚉");
    add(&mut s, a, "Tickets");
    call(
        &mut s,
        "flow.node.collapse",
        json!({"id":a,"collapsed":true}),
    );
    let saved = call(&mut s, "flow.save", json!({"path":file}));
    assert_eq!(saved["dirty"], false);
    let bytes = std::fs::read(&file).unwrap();
    let data: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(data["version"], 1);
    assert_eq!(data["nodes"], state(&mut s)["nodes"]);
    assert_eq!(data["next_id"], 4);
    call(&mut s, "flow.node.rename", json!({"id":a,"text":"帰り"}));
    assert!(s.flow().dirty());
    call(&mut s, "flow.undo", json!({}));
    assert!(!s.flow().dirty());
    call(&mut s, "flow.redo", json!({}));
    assert_eq!(
        reject(&mut s, "flow.open", json!({"path":file})),
        "flow_unsaved"
    );
    call(&mut s, "flow.open", json!({"path":file,"discard":true}));
    assert_eq!(state(&mut s)["nodes"], data["nodes"]);
    assert!(!s.flow().can_undo() && !s.flow().can_redo());
    assert_eq!(add(&mut s, a, "New"), 4);
    call(&mut s, "flow.save", json!({}));
    assert_ne!(std::fs::read(&file).unwrap(), bytes);
    assert!(!s.flow().dirty());
    call(&mut s, "flow.new", json!({}));
    assert!(!s.flow().dirty());
    assert_eq!(s.flow().path(), None);
    assert_eq!(s.flow().generation(), 2);
    assert_eq!(s.flow().tree().nodes().len(), 1);
}

#[test]
fn flow_open_and_save_failures_keep_document_history_and_disk_intact() {
    let mut s = session();
    let file = path("draft.micoflow");
    add(&mut s, ROOT, "Keep");
    call(&mut s, "flow.save", json!({"path":file}));
    let original = std::fs::read(&file).unwrap();
    let mut data: Value = serde_json::from_slice(&original).unwrap();
    add(&mut s, ROOT, "Unsaved");
    let other = file.with_file_name("other.micoflow");
    for (pointer, value) in [
        ("/format", json!("unknown")),
        ("/version", json!(2)),
        ("/next_id", json!(2)),
        ("/nodes/1/id", json!(1)),
        ("/nodes/1/parent", json!(2)),
        ("/nodes/1/parent", Value::Null),
        ("/nodes/0/text", json!("")),
    ] {
        let mut bad = data.clone();
        *bad.pointer_mut(pointer).unwrap() = value;
        std::fs::write(&other, serde_json::to_vec(&bad).unwrap()).unwrap();
        reject(&mut s, "flow.open", json!({"path":other,"discard":true}));
    }
    data["run"] = json!("unrecognized");
    for bytes in [
        serde_json::to_vec(&data).unwrap(),
        vec![0xff; 100],
        vec![b' '; 1024 * 1024 + 1],
    ] {
        std::fs::write(&other, &bytes).unwrap();
        reject(&mut s, "flow.open", json!({"path":other,"discard":true}));
        reject(&mut s, "flow.save", json!({"path":other}));
        assert_eq!(std::fs::read(&other).unwrap(), bytes);
    }
    std::fs::write(&other, b"MICOPI04").unwrap();
    reject(&mut s, "flow.save", json!({"path":other,"overwrite":true}));
    assert_eq!(std::fs::read(&other).unwrap(), b"MICOPI04");
    reject(
        &mut s,
        "flow.save",
        json!({"path":file.join("missing.micoflow")}),
    );
    assert_eq!(std::fs::read(&file).unwrap(), original);
    std::fs::write(&file, b"External version").unwrap();
    assert_eq!(reject(&mut s, "flow.save", json!({})), "flow_file_changed");
    assert_eq!(std::fs::read(&file).unwrap(), b"External version");
    let copy = file.with_file_name("copy.micoflow");
    call(&mut s, "flow.save", json!({"path":copy}));
    assert_eq!(s.flow().path(), Some(copy.as_path()));
    assert_eq!(
        std::fs::read_dir(file.parent().unwrap()).unwrap().count(),
        3
    );
}

#[test]
fn flow_import_is_inert_and_mutations_reject_paint_transactions() {
    let mut s = session();
    let paint = s.state();
    call(
        &mut s,
        "flow.import",
        json!({"markdown":"# Main\n## 日本語\n```\n# Ignored\n```\n#### [ink](local)"}),
    );
    assert!(s.flow().dirty());
    assert_eq!(s.flow().tree().nodes().len(), 3);
    assert_eq!(s.flow().tree().nodes()[2].parent, Some(2));
    assert_eq!(s.flow().tree().nodes()[2].text, "[ink](local)");
    reject(
        &mut s,
        "flow.import",
        json!({"markdown":"ordinary text","discard":true}),
    );
    call(
        &mut s,
        "flow.import",
        json!({"markdown":"# A\n# B","discard":true}),
    );
    assert_eq!(s.flow().tree().nodes()[2].parent, Some(ROOT));
    let before = state(&mut s);
    let result=s.apply(Action::new("pipeline.run",json!({"atomic":true,"steps":[{"id":"add","action":"flow.node.add","args":{"target":1,"text":"No"}}]})));
    assert!(result.is_err() || result.unwrap()["result"]["ok"] == false);
    assert_eq!(state(&mut s), before);
    assert_eq!(s.state(), paint);
    assert!(s.validate_atomic_action("flow.state", 0).is_ok());
    for name in s
        .registry
        .actions
        .keys()
        .filter(|n| n.starts_with("flow.") && *n != "flow.state")
    {
        assert_eq!(
            s.validate_atomic_action(name, 0).unwrap_err().code,
            "non_atomic_action"
        );
    }
}

#[test]
fn flow_limits_reject_deep_moves_and_out_of_order_files_without_partial_edits() {
    let mut s = session();
    let mut target = ROOT;
    for _ in 0..crate::engine::flow::MAX_DEPTH {
        target = add(&mut s, target, "Level");
    }
    let top = add(&mut s, ROOT, "Other");
    reject(
        &mut s,
        "flow.node.add",
        json!({"target":target,"text":"Too deep"}),
    );
    reject(&mut s, "flow.node.move", json!({"id":top,"target":target}));
    let mut broken = s.flow.tree.clone();
    broken.nodes.swap(2, 3);
    assert!(broken.validate(100).is_err());
    let mut wide = Tree::new("Root");
    for id in 2..=1024 {
        wide.add(id, ROOT, Placement::Child, "A".into()).unwrap();
    }
    assert!(wide.validate(1025).is_ok());
    wide.add(1025, ROOT, Placement::Child, "B".into()).unwrap();
    assert!(wide.validate(1026).is_err());
}

#[test]
fn flow_import_events_omit_note_bodies_and_single_errors_keep_their_message() {
    let mut s = session();
    let source = "# 灯り\n\nPrivate paragraph\n\n## Scene";
    call(&mut s, "flow.import", json!({"markdown":source}));
    let failed = s
        .apply(Action::new(
            "flow.import",
            json!({"markdown":"Private rejected source","discard":true}),
        ))
        .unwrap_err();
    assert_eq!(failed.message, "No Markdown headings found.");
    let events = call(&mut s, "events.list", json!({}));
    let imports = events["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["action"] == "flow.import")
        .collect::<Vec<_>>();
    assert_eq!(imports.len(), 2);
    assert_eq!(
        imports[0]["args"],
        json!({"markdown_bytes":source.len(),"discard":false})
    );
    assert_eq!(
        imports[1]["args"],
        json!({"markdown_bytes":"Private rejected source".len(),"discard":true})
    );
    assert!(!events.to_string().contains("Private"));
    assert_eq!(s.flow().tree().nodes()[1].text, "Scene");
    let missing = path("missing.micoflow");
    let error = s
        .apply(Action::new(
            "flow.open",
            json!({"path":missing,"discard":true}),
        ))
        .unwrap_err();
    assert_eq!(error.message, "Flow file not found.");
    assert_eq!(s.flow().tree().nodes()[0].text, "灯り");
}

#[test]
fn designs_links_and_free_centers_are_one_validated_document() {
    let mut s = session();
    let a = add(&mut s, ROOT, "Sketch");
    let b = add(&mut s, a, "Scene");
    let c = add(&mut s, ROOT, "線画");
    let plain = path("plain.micoflow");
    call(&mut s, "flow.save", json!({"path":plain}));
    call(&mut s, "flow.open", json!({"path":plain}));
    let style = json!({"shape":"pill","size":"large","fill":"#F9DDA9","stroke":"#23456a","text":"#123456","bold":true});
    let changed = call(&mut s, "flow.node.style", json!({"id":b,"style":style}));
    let again = call(&mut s, "flow.node.style", json!({"id":b,"style":style}));
    assert_eq!(changed, again);
    call(
        &mut s,
        "flow.link.add",
        json!({"id":b,"target":c,"label":"参照","color":"#056672"}),
    );
    call(&mut s, "flow.link.add", json!({"id":c,"target":b}));
    call(
        &mut s,
        "flow.link.edit",
        json!({"id":c,"target":b,"label":"review"}),
    );
    call(&mut s, "flow.layout", json!({"layout":"free"}));
    call(
        &mut s,
        "flow.node.position",
        json!({"id":b,"x":-321,"y":456}),
    );
    let rich = state(&mut s);
    assert_eq!(rich["nodes"][2]["style"], style);
    assert_eq!(rich["nodes"][2]["position"], json!({"x":-321,"y":456}));
    assert_eq!(rich["links"][1]["label"], "review");
    let file = path("設計.micoflow");
    call(&mut s, "flow.save", json!({"path":file}));
    let doc: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(doc["version"], 2);
    call(&mut s, "flow.new", json!({}));
    call(&mut s, "flow.open", json!({"path":file}));
    let reopened = state(&mut s);
    for key in ["nodes", "links", "layout", "link_count"] {
        assert_eq!(reopened[key], rich[key]);
    }
    assert_eq!(
        call(&mut s, "flow.node.delete", json!({"id":a}))["link_count"],
        0
    );
    call(&mut s, "flow.undo", json!({}));
    let restored = state(&mut s);
    assert_eq!(restored["links"], rich["links"]);
    assert_eq!(restored["nodes"], rich["nodes"]);
    assert_eq!(restored["dirty"], false);
    call(&mut s, "flow.redo", json!({}));
    assert_eq!(state(&mut s)["links"], json!([]));
    call(&mut s, "flow.undo", json!({}));
    call(&mut s, "flow.link.remove", json!({"id":b,"target":c}));
    call(&mut s, "flow.node.style", json!({"id":b,"style":{}}));
    let after = state(&mut s);
    assert_eq!(after["links"], json!([{"from":c,"to":b,"label":"review"}]));
    assert!(after["nodes"][2].get("style").is_none());
    for (pointer, value) in [
        ("/version", json!(1)),
        ("/layout", json!("floating")),
        ("/links/0/to", json!(999)),
        ("/links/0/color", json!("url(#a)")),
        ("/links/0/label", json!("x".repeat(81))),
        ("/nodes/2/position", Value::Null),
        ("/nodes/2/position/x", json!(131073)),
        ("/nodes/2/style/shape", json!("unknown")),
        ("/nodes/2/style/text", json!("#ffno00")),
    ] {
        let mut bad = doc.clone();
        *bad.pointer_mut(pointer).unwrap() = value;
        let other = path("invalid.micoflow");
        std::fs::write(&other, serde_json::to_vec(&bad).unwrap()).unwrap();
        reject(&mut s, "flow.open", json!({"path":other,"discard":true}));
    }
}

#[test]
fn free_layout_preserves_folds_centers_and_explicit_subtree_offsets() {
    use crate::engine::flow::layout;
    let mut s = session();
    let a = add(&mut s, ROOT, "East");
    let b = add(&mut s, a, "Hidden");
    add(&mut s, ROOT, "West");
    call(
        &mut s,
        "flow.node.collapse",
        json!({"id":a,"collapsed":true}),
    );
    let auto = layout::visible(s.flow.tree());
    call(&mut s, "flow.layout", json!({"layout":"free"}));
    for t in auto {
        assert_eq!(s.flow.tree().node(t.id).unwrap().position, Some(t.center));
    }
    let at = |s: &Session, id| s.flow.tree().node(id).unwrap().position.unwrap();
    let old = at(&s, b);
    let start = at(&s, a);
    call(
        &mut s,
        "flow.node.position",
        json!({"id":a,"x":start.x+19,"y":start.y-41,"branch":true}),
    );
    assert_eq!(
        at(&s, b),
        Position {
            x: old.x + 19,
            y: old.y - 41
        }
    );
    let added = add(&mut s, a, "New");
    assert_ne!(at(&s, added), at(&s, b));
    call(&mut s, "flow.layout", json!({"layout":"right"}));
    let another = add(&mut s, a, "Another");
    call(&mut s, "flow.layout", json!({"layout":"free"}));
    assert_ne!(at(&s, added), at(&s, another));
    assert_eq!(
        at(&s, b),
        Position {
            x: old.x + 19,
            y: old.y - 41
        }
    );
    call(
        &mut s,
        "flow.layout",
        json!({"layout":"balanced","reset":true}),
    );
    assert!(s.flow.tree().nodes().iter().all(|n| n.position.is_none()));
    call(&mut s, "flow.undo", json!({}));
    assert_eq!(
        at(&s, b),
        Position {
            x: old.x + 19,
            y: old.y - 41
        }
    );
    call(
        &mut s,
        "flow.node.position",
        json!({"id":b,"x":131072,"y":123}),
    );
    reject(
        &mut s,
        "flow.node.position",
        json!({"id":1,"x":5,"y":0,"branch":true}),
    );
    assert_eq!(at(&s, b).x, 131072);
}

#[test]
fn invalid_designs_and_links_roll_back_and_preserve_redo() {
    let mut s = session();
    add(&mut s, ROOT, "Ideas");
    call(&mut s, "flow.link.add", json!({"id":1,"target":2}));
    call(
        &mut s,
        "flow.node.rename",
        json!({"id":2,"text":"Version B"}),
    );
    call(&mut s, "flow.undo", json!({}));
    for (op, args) in [
        (
            "flow.layout",
            json!({"layout":"free","expected_flow_revision":0}),
        ),
        (
            "flow.node.style",
            json!({"id":2,"style":{"fill":"#xxxxxx"}}),
        ),
        ("flow.node.style", json!({"id":2,"style":{"text":"#abc"}})),
        ("flow.node.style", json!({"id":2,"style":{"extra":0}})),
        ("flow.node.style", json!({"id":2,"style":{"shape":"image"}})),
        ("flow.node.position", json!({"id":1,"x":1,"y":10})),
        ("flow.link.add", json!({"id":1,"target":2})),
        ("flow.link.add", json!({"id":1,"target":1})),
        ("flow.link.add", json!({"id":1,"target":79})),
        (
            "flow.link.edit",
            json!({"id":1,"target":2,"label":"two\nlines"}),
        ),
        ("flow.link.remove", json!({"id":2,"target":1})),
    ] {
        reject(&mut s, op, args);
    }
    call(&mut s, "flow.redo", json!({}));
    call(&mut s, "flow.layout", json!({"layout":"free"}));
    for x in [json!(-131073), json!(0.5), json!(1.0), json!(i32::MAX)] {
        reject(&mut s, "flow.node.position", json!({"id":1,"x":x,"y":0}));
    }
}

#[test]
fn export_visible_map_escapes_text_and_keeps_history_and_source() {
    let mut s = session();
    call(
        &mut s,
        "flow.new",
        json!({"text":"<script> & \"夜\" 'story'"}),
    );
    let a = add(&mut s, ROOT, "Sketch");
    let b = add(&mut s, a, "Hidden <item>");
    let c = add(&mut s, ROOT, "帰り道");
    call(
        &mut s,
        "flow.node.style",
        json!({"id":a,"style":{"shape":"pill","size":"large","fill":"#113388","stroke":"#55AABB","bold":true}}),
    );
    call(
        &mut s,
        "flow.link.add",
        json!({"id":a,"target":c,"label":"A & B","color":"#12AB34"}),
    );
    call(
        &mut s,
        "flow.link.add",
        json!({"id":c,"target":b,"label":"not visible"}),
    );
    let map = path("source.micoflow");
    call(&mut s, "flow.save", json!({"path":map}));
    let stored = std::fs::read(&map).unwrap();
    call(
        &mut s,
        "flow.node.collapse",
        json!({"id":a,"collapsed":true}),
    );
    let before = state(&mut s);
    let png = path("diagram.PNG");
    let svg = path("diagram.svg");
    let vector = call(
        &mut s,
        "flow.export",
        json!({"path":svg,"format":"svg","transparent":true}),
    );
    let image = call(
        &mut s,
        "flow.export",
        json!({"path":png,"scale":2,"transparent":true}),
    );
    for (r, file) in [(&image, &png), (&vector, &svg)] {
        let bytes = std::fs::read(file).unwrap();
        assert_eq!(r["node_count"], 3);
        assert_eq!(r["link_count"], 1);
        assert_eq!(r["bytes"], bytes.len());
        assert_eq!(r["sha256"], format!("{:x}", Sha256::digest(&bytes)));
        assert_eq!(r["flow_revision"], before["flow_revision"]);
    }
    let xml = std::fs::read_to_string(&svg).unwrap();
    for token in [
        "&lt;script&gt; &amp; &quot;夜&quot; &apos;story&apos;",
        "A &amp; B",
        "#113388",
        "#55AABB",
        "stroke-dasharray",
        "#12AB34",
        "帰り道",
        "<polygon",
        "<text",
    ] {
        assert!(xml.contains(token), "{token}");
    }
    for token in ["<script>", "Hidden", "not visible", "<image", "href="] {
        assert!(!xml.contains(token), "{token}");
    }
    let img = image::open(&png).unwrap().to_rgba8();
    assert_eq!(img.width(), vector["width"].as_u64().unwrap() as u32 * 2);
    assert_eq!(img.height(), vector["height"].as_u64().unwrap() as u32 * 2);
    assert_eq!(img.get_pixel(0, 0)[3], 0);
    assert!(img.pixels().any(|p| p.0 == [17, 51, 136, 255]));
    assert!(img.pixels().any(|p| p.0 == [18, 171, 52, 255]));
    assert_eq!(state(&mut s), before);
    assert_eq!(std::fs::read(map).unwrap(), stored);
    call(&mut s, "flow.undo", json!({}));
    assert!(!s.flow.dirty());
    let export = call(
        &mut s,
        "flow.export",
        json!({"path":svg,"overwrite":true,"theme":"graphite"}),
    );
    assert_eq!(export["link_count"], 2);
    assert_eq!(export["node_count"], 4);
    assert!(s.flow.can_redo());
    assert!(std::fs::read_to_string(&svg).unwrap().contains("#131217"));
}

#[test]
fn export_preflights_size_revision_extension_and_atomic_destination() {
    let mut s = session();
    let png = path("test.png");
    let sentinel = b"keep me";
    std::fs::write(&png, sentinel).unwrap();
    for args in [
        json!({"path":png}),
        json!({"path":png,"overwrite":true,"format":"svg"}),
        json!({"path":png,"scale":4.0,"overwrite":true}),
        json!({"path":png,"scale":5,"overwrite":true}),
        json!({"path":png,"expected_flow_revision":100,"overwrite":true}),
        json!({"path":path("no.micoflow")}),
        json!({"path":path("file:stream.svg")}),
    ] {
        reject(&mut s, "flow.export", args);
    }
    assert_eq!(std::fs::read(&png).unwrap(), sentinel);
    let svg = path("test.svg");
    std::fs::write(&svg, b"MICOPI04not svg").unwrap();
    reject(&mut s, "flow.export", json!({"path":svg,"overwrite":true}));
    assert_eq!(std::fs::read(&svg).unwrap(), b"MICOPI04not svg");
    let dir = path("folder.png");
    std::fs::create_dir(&dir).unwrap();
    reject(&mut s, "flow.export", json!({"path":dir,"overwrite":true}));
    #[cfg(unix)]
    {
        let symlink = path("symlink.png");
        std::os::unix::fs::symlink(&png, &symlink).unwrap();
        reject(
            &mut s,
            "flow.export",
            json!({"path":symlink,"overwrite":true}),
        );
    }
    add(&mut s, ROOT, "Outlier");
    call(&mut s, "flow.layout", json!({"layout":"free"}));
    for d in [6000, 131072] {
        call(&mut s, "flow.node.position", json!({"id":2,"x":d,"y":d}));
        assert_eq!(
            reject(&mut s, "flow.export", json!({"path":png,"overwrite":true})),
            "flow_export_size"
        );
        assert_eq!(std::fs::read(&png).unwrap(), sentinel);
    }
    let out = call(&mut s, "flow.export", json!({"path":path("wide.svg")}));
    assert!(out["width"].as_u64().unwrap() > 131072);
}

#[test]
fn reciprocal_links_route_clear_of_topics_and_other_labels() {
    use crate::engine::flow::{diagram, layout};
    let mut s = session();
    call(
        &mut s,
        "flow.import",
        json!({"markdown":include_str!("../../desktop/suite/lanterns.md")}),
    );
    let before = state(&mut s)["nodes"].clone();
    for (from, to, label) in [
        (3, 6, "Rei arrives"),
        (9, 4, "Delivers"),
        (2, 5, "Meets"),
        (5, 2, "Acts in"),
    ] {
        call(
            &mut s,
            "flow.link.add",
            json!({"id":from,"target":to,"label":label}),
        );
    }
    let tree = s.flow.tree();
    let topics = layout::visible(tree);
    let rects = diagram::rects(&topics);
    let links = diagram::connections(tree, &topics, &rects);
    assert_eq!(links.len(), 4);
    for (i, link) in links.iter().enumerate() {
        let text = link.label.unwrap();
        assert!(rects.iter().all(|r| !text.intersects(*r)));
        assert!(links[..i]
            .iter()
            .all(|l| !text.intersects(l.label.unwrap())));
        assert_eq!(link.arrow[0], link.curve[3]);
        assert!(link.bounds().contains(text.center()));
    }
    assert_eq!(state(&mut s)["nodes"], before);
}
