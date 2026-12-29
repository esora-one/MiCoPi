use super::*;
use crate::engine::flow::{layout, Arrangement};

fn map() -> Session {
    let mut s = session();
    call(
        &mut s,
        "flow.import",
        json!({"markdown":"# Plan\n## A\n### Child\n## B\n## C"}),
    );
    call(
        &mut s,
        "flow.link.add",
        json!({"id":2,"target":4,"label":"Keep"}),
    );
    s
}

fn placed() -> Session {
    let mut s = map();
    call(&mut s, "flow.layout", json!({"layout":"free"}));
    for (id, x, y) in [(1, -50, 20), (2, -500, -350), (4, 230, 110), (5, 540, 451)] {
        call(&mut s, "flow.node.position", json!({"id":id,"x":x,"y":y}));
    }
    s
}

fn centers(s: &Session, ids: &[u32]) -> Vec<[i32; 2]> {
    ids.iter()
        .map(|&id| {
            let p = s.flow.tree.node(id).unwrap().position.unwrap();
            [p.x, p.y]
        })
        .collect()
}

#[test]
fn patch_mixed_styles_preserves_other_fields_undo_and_saved_content() {
    let mut s = map();
    let paint = s.state();
    let journal = s.journal.as_ref().map(|j| j.entries.len());
    call(
        &mut s,
        "flow.node.style",
        json!({"id":2,"style":{"fill":"#FFFFFF","shape":"pill","size":"small","bold":true,"text":"#110022"}}),
    );
    call(
        &mut s,
        "flow.node.style",
        json!({"id":4,"style":{"shape":"rectangle","stroke":"#222233","bold":false}}),
    );
    let before = state(&mut s);
    let args = json!({"ids":[4,2],"style":{"fill":"#12AB34"},"clear":["text"]});
    let changed = call(&mut s, "flow.nodes.style", args.clone());
    assert_eq!(
        changed["flow_revision"],
        before["flow_revision"].as_u64().unwrap() + 1
    );
    assert_eq!(changed["node_id"], 4);
    assert_eq!(call(&mut s, "flow.nodes.style", args), changed);
    let after = state(&mut s);
    assert_eq!(
        after["nodes"][1]["style"],
        json!({"fill":"#12AB34","shape":"pill","size":"small","bold":true})
    );
    assert_eq!(
        after["nodes"][3]["style"],
        json!({"fill":"#12AB34","stroke":"#222233","shape":"rectangle","size":"normal","bold":false})
    );
    for i in [0, 2, 4] {
        assert_eq!(after["nodes"][i], before["nodes"][i]);
    }
    assert_eq!(after["links"], before["links"]);
    call(&mut s, "flow.undo", json!({}));
    assert_eq!(state(&mut s)["nodes"], before["nodes"]);
    call(&mut s, "flow.redo", json!({}));
    assert_eq!(state(&mut s)["nodes"], after["nodes"]);
    let file = path("group.micoflow");
    call(&mut s, "flow.save", json!({"path":file}));
    call(
        &mut s,
        "flow.nodes.style",
        json!({"ids":[2,4],"reset":true}),
    );
    assert!(s.flow.dirty());
    for id in [2, 4] {
        assert_eq!(s.flow.tree.node(id).unwrap().style, Style::default());
    }
    call(&mut s, "flow.undo", json!({}));
    assert!(!s.flow.dirty());
    call(&mut s, "flow.open", json!({"path":file}));
    assert_eq!(state(&mut s)["nodes"], after["nodes"]);
    assert_eq!(s.state(), paint);
    assert_eq!(s.journal.as_ref().map(|j| j.entries.len()), journal);
}

#[test]
fn explicit_translation_moves_only_named_topics_and_preserves_redo_on_failure() {
    let mut s = placed();
    let before = s.flow.tree.clone();
    let args = json!({"ids":[2,4],"dx":31,"dy":-39});
    let r = s.flow.revision();
    call(&mut s, "flow.nodes.translate", args);
    assert_eq!(s.flow.revision(), r + 1);
    assert_eq!(centers(&s, &[2, 4]), [[-469, -389], [261, 71]]);
    assert_eq!(s.flow.tree.node(3), before.node(3));
    let moved = s.flow.tree.clone();
    call(&mut s, "flow.undo", json!({}));
    assert_eq!(s.flow.tree, before);
    reject(
        &mut s,
        "flow.nodes.translate",
        json!({"ids":[2,4],"dx":131000,"dy":0}),
    );
    reject(
        &mut s,
        "flow.nodes.translate",
        json!({"ids":[2,4],"dx":1.0,"dy":2}),
    );
    reject(
        &mut s,
        "flow.nodes.translate",
        json!({"ids":[2,2],"dx":10,"dy":0}),
    );
    assert_eq!(
        reject(
            &mut s,
            "flow.nodes.translate",
            json!({"ids":[2,4],"dx":0,"dy":5,"expected_flow_revision":r})
        ),
        "flow_conflict"
    );
    call(
        &mut s,
        "flow.nodes.translate",
        json!({"ids":[2,4],"dx":0,"dy":0}),
    );
    assert!(s.flow.can_redo());
    call(&mut s, "flow.redo", json!({}));
    assert_eq!(s.flow.tree, moved);
}

#[test]
fn batch_admission_rejects_ambiguous_style_hidden_missing_and_stale_sets() {
    let mut s = map();
    for args in [
        json!({"ids":[],"reset":true}),
        json!({"ids":[1,1],"reset":true}),
        json!({"ids":[1.0,2],"reset":true}),
        json!({"ids":[2,99],"reset":true}),
        json!({"ids":[1,2],"style":{"fill":"#xyzxyz"}}),
        json!({"ids":[1,2],"style":{}}),
        json!({"ids":[1,2],"clear":["stroke","stroke"]}),
        json!({"ids":[1,2],"style":{"text":"#123456"},"clear":["text"]}),
        json!({"ids":[1,2],"reset":true,"style":{"bold":true}}),
        json!({"ids":[1,2],"style":{"title":"Bad"}}),
        json!({"ids":[2,4],"style":{"bold":true},"expected_flow_revision":0}),
    ] {
        reject(&mut s, "flow.nodes.style", args);
    }
    reject(
        &mut s,
        "flow.nodes.translate",
        json!({"ids":[2,4],"dx":2,"dy":1}),
    );
    reject(
        &mut s,
        "flow.nodes.arrange",
        json!({"ids":[2,4],"mode":"top"}),
    );
    call(&mut s, "flow.layout", json!({"layout":"free"}));
    call(
        &mut s,
        "flow.node.collapse",
        json!({"id":2,"collapsed":true}),
    );
    reject(
        &mut s,
        "flow.nodes.style",
        json!({"ids":[2,3],"style":{"bold":false}}),
    );
    reject(
        &mut s,
        "flow.nodes.translate",
        json!({"ids":[1,3],"dx":5,"dy":0}),
    );
    for args in [
        json!({"ids":[2,3],"mode":"left"}),
        json!({"ids":[2,2,4],"mode":"left"}),
        json!({"ids":[1,2],"mode":"distribute_horizontal_gaps"}),
        json!({"ids":[1,2],"mode":"top","expected_flow_revision":0}),
        json!({"ids":[2,5],"mode":"diagonal"}),
        json!({"ids":[2],"mode":"right"}),
    ] {
        reject(&mut s, "flow.nodes.arrange", args);
    }
}

#[test]
fn align_and_distribute_respect_real_edges_and_undo_as_one_edit() {
    use Arrangement::*;
    let mut s = placed();
    let ids = [2, 1, 4, 5];
    let original = s.flow.tree.clone();
    let before = centers(&s, &ids);
    let half = |id: u32, a: usize| {
        layout::visible(&original)
            .into_iter()
            .find(|t| t.id == id)
            .unwrap()
            .size()[a]
            * 0.5
    };
    for mode in Arrangement::ALL {
        let r = s.flow.revision();
        let reply = call(
            &mut s,
            "flow.nodes.arrange",
            json!({"ids":[4,2,5,1],"mode":mode}),
        );
        assert_eq!(reply["node_id"], 4);
        assert_eq!(s.flow.revision(), r + 1);
        assert_eq!(s.flow.tree.node(3), original.node(3));
        assert_eq!(s.flow.tree.links(), original.links());
        let positions = centers(&s, &ids);
        let a = usize::from(matches!(
            mode,
            Top | VerticalCenter
                | Bottom
                | DistributeVerticalGaps
                | DistributeVerticalCenters
                | TidyColumn
        ));
        let b = 1 - a;
        if matches!(mode, TidyRow | TidyColumn) {
            assert!(positions.iter().all(|p| p[b] == positions[0][b]));
        } else {
            for (p, q) in positions.iter().zip(&before) {
                assert_eq!(p[b], q[b]);
            }
        }
        if matches!(
            mode,
            Left | HorizontalCenter | Right | Top | VerticalCenter | Bottom
        ) {
            let outer = match mode {
                Left | Top => before[0][a] as f32 - half(2, a),
                Right | Bottom => before[3][a] as f32 + half(5, a),
                _ => (before[0][a] + before[3][a]) as f32 * 0.5,
            };
            for (p, id) in positions.iter().zip(ids) {
                let edge = match mode {
                    Left | Top => p[a] as f32 - half(id, a),
                    Right | Bottom => p[a] as f32 + half(id, a),
                    _ => p[a] as f32,
                };
                assert!(
                    (edge - outer).abs() <= 0.51,
                    "{mode:?} {id} {edge} vs {outer}"
                );
            }
        } else {
            if mode.minimum() == 3 {
                assert_eq!(positions[0], before[0]);
                assert_eq!(positions[3], before[3]);
            }
            let distances: Vec<_> = (0..3)
                .map(|i| {
                    let mut d = (positions[i + 1][a] - positions[i][a]) as f32;
                    if !matches!(
                        mode,
                        DistributeHorizontalCenters | DistributeVerticalCenters
                    ) {
                        d -= half(ids[i], a) + half(ids[i + 1], a);
                    }
                    d
                })
                .collect();
            for gap in &distances {
                assert!(
                    *gap > 0. && (gap - distances[0]).abs() <= 1.05,
                    "{mode:?} {distances:?}"
                );
            }
        }
        let applied = s.flow.tree.clone();
        call(
            &mut s,
            "flow.nodes.arrange",
            json!({"ids":[1,5,2,4],"mode":mode}),
        );
        assert_eq!(s.flow.tree, applied, "{mode:?} must stabilize");
        assert_eq!(s.flow.revision(), r + 1);
        call(&mut s, "flow.undo", json!({}));
        assert_eq!(s.flow.tree, original);
        call(&mut s, "flow.redo", json!({}));
        assert_eq!(s.flow.tree, applied);
        call(&mut s, "flow.undo", json!({}));
    }
}

#[test]
fn tidy_unstacks_ties_near_canvas_edge_and_repeated_layout_is_deterministic() {
    let mut s = placed();
    for id in [1, 2, 4] {
        call(
            &mut s,
            "flow.node.position",
            json!({"id":id,"x":131072,"y":0}),
        );
    }
    reject(
        &mut s,
        "flow.nodes.arrange",
        json!({"ids":[1,2,4],"mode":"distribute_horizontal_gaps"}),
    );
    call(
        &mut s,
        "flow.nodes.arrange",
        json!({"ids":[4,2,1],"mode":"tidy_row"}),
    );
    let points = centers(&s, &[1, 2, 4]);
    assert!(points[0][0] < points[1][0] && points[1][0] < points[2][0]);
    assert_eq!(points[2][0], 131072);
    call(&mut s, "flow.undo", json!({}));
    call(
        &mut s,
        "flow.nodes.arrange",
        json!({"ids":[2,1,4],"mode":"tidy_row"}),
    );
    assert_eq!(points, centers(&s, &[1, 2, 4]));
}

#[test]
fn tight_equal_gaps_require_enough_whole_units_between_each_pair() {
    let mut s = placed();
    for (id, x) in [(2, 0), (3, 152), (4, 364), (5, 575)] {
        call(&mut s, "flow.node.position", json!({"id":id,"x":x,"y":0}));
    }
    let ids = [2, 3, 4, 5];
    let args = json!({"ids":ids,"mode":"distribute_horizontal_gaps"});
    reject(&mut s, "flow.nodes.arrange", args.clone());
    call(&mut s, "flow.node.position", json!({"id":5,"x":576,"y":0}));
    call(&mut s, "flow.nodes.arrange", args);
    assert_eq!(centers(&s, &ids), [[0, 0], [192, 0], [384, 0], [576, 0]]);

    // The wider root needs 205 whole units on both sides, even though
    // rounding the total width once would suggest that 409 is enough.
    let args = json!({"ids":[2,1,4],"mode":"distribute_horizontal_gaps"});
    for (id, x) in [(1, 150), (4, 409)] {
        call(&mut s, "flow.node.position", json!({"id":id,"x":x,"y":0}));
    }
    reject(&mut s, "flow.nodes.arrange", args.clone());
    call(&mut s, "flow.node.position", json!({"id":4,"x":410,"y":0}));
    call(&mut s, "flow.nodes.arrange", args);
    assert_eq!(centers(&s, &[2, 1, 4]), [[0, 0], [205, 0], [410, 0]]);
}
