use super::*;
mod selection_cases;

struct Harness {
    ctx: Context,
    session: Session,
    view: View,
    appearance: Appearance,
    size: Vec2,
    now: f64,
    request: Option<FileCommand>,
    modifiers: Modifiers,
}

fn locate(shape: &Shape, text: &str) -> Option<Pos2> {
    match shape {
        Shape::Text(t) if t.galley.text() == text => Some(t.pos + t.galley.rect.center().to_vec2()),
        Shape::Vec(group) => group.iter().find_map(|s| locate(s, text)),
        _ => None,
    }
}

fn press(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

impl Harness {
    fn new() -> Self {
        let ctx = Context::default();
        let appearance = Appearance::default();
        theme::apply(&ctx, &appearance);
        let mut h = Self {
            ctx,
            session: Session::new(crate::plugins::Registry::bundled()).unwrap(),
            view: View::default(),
            appearance,
            size: vec2(1280., 760.),
            now: 0.,
            request: None,
            modifiers: Modifiers::NONE,
        };
        h.frame(vec![]);
        h
    }

    fn frame(&mut self, events: Vec<Event>) -> FullOutput {
        self.now += 0.04;
        let c = theme::Colors::new(&self.appearance);
        self.ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
                time: Some(self.now),
                focused: true,
                modifiers: self.modifiers,
                events,
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    if let Some(request) =
                        self.view.show(ui, &self.appearance, &c, &mut self.session)
                    {
                        self.request = Some(request);
                    }
                });
            },
        )
    }

    fn shortcut(&mut self, key: Key, modifiers: Modifiers) {
        for pressed in [true, false] {
            self.frame(vec![Event::Key {
                key,
                physical_key: Some(key),
                pressed,
                repeat: false,
                modifiers,
            }]);
        }
    }

    fn key(&mut self, key: Key) {
        self.shortcut(key, Modifiers::NONE);
    }

    fn position(&mut self, label: &str) -> Pos2 {
        self.frame(vec![])
            .shapes
            .iter()
            .find_map(|s| locate(&s.shape, label))
            .expect(label)
    }

    fn click(&mut self, pos: Pos2) {
        self.frame(vec![Event::PointerMoved(pos), press(pos, true)]);
        self.frame(vec![press(pos, false)]);
    }

    fn drag(&mut self, source: &str, target: &str, y: f32) {
        let start = self.position(source);
        let end = self.position(target) + vec2(0., y);
        self.frame(vec![Event::PointerMoved(start), press(start, true)]);
        self.frame(vec![Event::PointerMoved(start.lerp(end, 0.5))]);
        assert!(self.view.drag.is_some(), "drag {source} to {target}");
        self.frame(vec![Event::PointerMoved(end)]);
        self.frame(vec![press(end, false)]);
        assert!(self.view.drag.is_none());
    }

    fn type_topic(&mut self, key: Key, text: &str) {
        self.key(key);
        assert!(self.view.has_draft());
        self.frame(vec![Event::Text(text.into())]);
        self.key(Key::Enter);
        assert!(!self.view.has_draft(), "{:?}", self.view.error);
    }

    fn import(&mut self, markdown: &str) {
        assert!(self.view.execute(
            &mut self.session,
            "flow.import",
            json!({"markdown":markdown})
        ));
        self.frame(vec![]);
    }

    fn order(&self) -> Vec<u32> {
        self.session
            .flow()
            .tree()
            .nodes()
            .iter()
            .map(|n| n.id)
            .collect()
    }
}

#[test]
fn flow_keyboard_creation_edit_cancel_delete_and_history_are_isolated() {
    let mut h = Harness::new();
    let paint = h.session.state();
    h.type_topic(Key::F2, "夜景");
    h.type_topic(Key::Tab, "Buildings");
    h.type_topic(Key::Enter, "Lights");
    assert_eq!(h.order(), [1, 2, 3]);
    assert_eq!(h.session.flow().revision(), 3);
    assert_eq!(h.session.flow().tree().nodes()[0].text, "夜景");
    assert_eq!(h.session.flow().tree().nodes()[2].text, "Lights");
    h.key(Key::Tab);
    h.frame(vec![Event::Text("Temporary".into())]);
    h.key(Key::Escape);
    assert_eq!(h.order(), [1, 2, 3]);
    assert_eq!(h.session.flow().revision(), 3);
    h.shortcut(Key::Z, Modifiers::COMMAND);
    assert_eq!(h.order(), [1, 2]);
    h.shortcut(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT);
    assert_eq!(h.order(), [1, 2, 3]);
    h.key(Key::Delete);
    assert_eq!(h.order(), [1, 2]);
    h.shortcut(Key::Z, Modifiers::COMMAND);
    assert_eq!(h.order(), [1, 2, 3]);
    h.shortcut(Key::S, Modifiers::COMMAND);
    assert!(matches!(h.request.take(), Some(FileCommand::SaveAs)));
    assert_eq!(h.session.state(), paint);
}

#[test]
fn flow_double_click_accepts_unicode_and_stale_edits_keep_the_draft() {
    let mut h = Harness::new();
    let root = h.position("Central topic");
    h.click(root);
    h.click(root);
    assert!(h.view.has_draft());
    h.frame(vec![]);
    h.frame(vec![Event::Text("港の灯り".into())]);
    h.key(Key::Enter);
    assert_eq!(h.session.flow().tree().nodes()[0].text, "港の灯り");
    h.key(Key::F2);
    h.frame(vec![Event::Text("Local".into())]);
    h.session
        .apply(Request::new(
            "flow.node.rename",
            json!({"id":1,"text":"Remote"}),
        ))
        .unwrap();
    h.key(Key::Enter);
    assert_eq!(h.view.draft.as_ref().unwrap().text, "Local");
    assert_eq!(h.session.flow().tree().nodes()[0].text, "Remote");
    h.key(Key::Escape);
    assert!(!h.view.has_draft());
}

#[test]
fn flow_pointer_reparents_reorders_and_rejects_cycles() {
    let mut h = Harness::new();
    h.import("# Map\n## Blue\n### Lake\n## Gold\n### Sand\n## Green");
    h.drag("Blue", "Lake", 0.);
    assert_eq!(h.session.flow().revision(), 1);
    h.drag("Blue", "Gold", 0.);
    assert_eq!(h.order(), [1, 4, 5, 2, 3, 6]);
    assert_eq!(h.session.flow().tree().node(2).unwrap().parent, Some(4));
    assert_eq!(h.session.flow().tree().node(3).unwrap().parent, Some(2));
    h.drag("Blue", "Sand", -16.);
    assert_eq!(h.order(), [1, 4, 2, 3, 5, 6]);
    h.drag("Blue", "Green", 16.);
    assert_eq!(h.order(), [1, 4, 5, 6, 2, 3]);
    h.shortcut(Key::Z, Modifiers::COMMAND);
    assert_eq!(h.order(), [1, 4, 2, 3, 5, 6]);
    h.shortcut(Key::Y, Modifiers::COMMAND);
    assert_eq!(h.order(), [1, 4, 5, 6, 2, 3]);
}

#[test]
fn flow_geometry_folds_fits_and_preserves_a_cursor_anchor() {
    let mut h = Harness::new();
    h.size = vec2(660., 540.);
    h.import("# Board\n## Alpha\n### Panel 1\n### Panel 2\n## Beta\n### Panel 3\n## Gamma");
    let items = layout::arrange(h.session.flow().tree(), true);
    assert!(items.iter().any(|t| t.column < 0) && items.iter().any(|t| t.column > 0));
    for (i, t) in items.iter().enumerate() {
        let peers = items.iter().skip(i + 1).filter(|n| n.column == t.column);
        assert!(peers.into_iter().all(|n| (n.row - t.row).abs() >= 1.));
    }
    let right = layout::arrange(h.session.flow().tree(), false);
    assert!(right.iter().all(|t| t.column >= 0));
    assert_eq!(right[1].row, (right[2].row + right[3].row) * 0.5);
    // Background drag pans with the marquee tool off. The space and middle
    // button overrides have separate coverage with the tool still on.
    h.control("Box select");
    assert!(!h.view.box_tool);
    let alpha = h.position("Alpha");
    h.click(alpha);
    let before = h.session.flow().revision();
    let anchor = h.position("Alpha");
    let initial = h.view.zoom.unwrap();
    h.frame(vec![
        Event::PointerMoved(anchor),
        Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(0., 120.),
            modifiers: Modifiers::NONE,
        },
    ]);
    assert!(h.view.zoom.unwrap() > initial);
    assert!(h.position("Alpha").distance(anchor) < 2.);
    let start = pos2(45., h.size.y - 105.);
    h.frame(vec![Event::PointerMoved(start), press(start, true)]);
    h.frame(vec![Event::PointerMoved(start + vec2(50., 24.))]);
    h.frame(vec![press(start + vec2(50., 24.), false)]);
    assert!(h.view.pan.length() > 15.);
    assert_eq!(h.view.selection, BTreeSet::from([2]));
    assert!(h.position("Alpha").distance(anchor) > 15.);
    let fit = h.position(&crate::i18n::text("Fit to Window"));
    h.click(fit);
    h.frame(vec![]);
    assert!(h.view.pan.length() < 1.);
    assert_eq!(h.session.flow().revision(), before);
    let fold = h.position(&crate::i18n::text("Collapse"));
    h.click(fold);
    assert!(h.session.flow().tree().node(2).unwrap().collapsed);
    assert_eq!(layout::arrange(h.session.flow().tree(), true).len(), 5);
    assert!(!h
        .frame(vec![])
        .shapes
        .iter()
        .any(|s| locate(&s.shape, "Panel 1").is_some()));
    h.key(Key::ArrowRight);
    assert!(!h.session.flow().tree().node(2).unwrap().collapsed);
    h.key(Key::ArrowRight);
    assert_eq!(h.view.selected, 3);
    h.key(Key::ArrowDown);
    assert_eq!(h.view.selected, 4);
    h.key(Key::ArrowLeft);
    assert_eq!(h.view.selected, 2);
}

#[test]
fn flow_save_finishes_input_and_external_edits_require_save_as() {
    let mut h = Harness::new();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/test-output/flow-ui");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!(
        "test-{}-{}.micoflow",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    assert!(h
        .view
        .execute(&mut h.session, "flow.save", json!({"path":path})));
    h.key(Key::Tab);
    h.frame(vec![Event::Text("平安".into())]);
    h.shortcut(Key::S, Modifiers::COMMAND);
    assert!(!h.view.has_draft());
    assert!(!h.session.flow().dirty());
    let file: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(file["nodes"][1]["text"], "平安");
    h.type_topic(Key::F2, "Other");
    std::fs::write(&path, "Changed outside").unwrap();
    h.shortcut(Key::S, Modifiers::COMMAND);
    assert!(h.session.flow().dirty());
    assert!(h.view.error.is_some());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "Changed outside");
    h.shortcut(Key::S, Modifiers::COMMAND | Modifiers::SHIFT);
    assert!(matches!(h.request.take(), Some(FileCommand::SaveAs)));
}

#[test]
fn flow_toolbar_and_node_input_recover_after_invalid_text_and_cancelled_drags() {
    let mut h = Harness::new();
    let add = h.position(&crate::i18n::text("+ Child"));
    h.click(add);
    assert!(h.view.has_draft(), "click {add:?} should start editing");
    h.frame(vec![Event::Text(" ".into())]);
    assert_eq!(
        h.view.draft.as_ref().map(|d| d.text.as_str()),
        Some(" "),
        "state {:?}",
        h.session.flow().tree()
    );
    h.key(Key::Enter);
    assert!(
        h.view.error.is_some() && h.view.has_draft(),
        "error {:?}, draft {:?}, tree {:?}",
        h.view.error,
        h.view.draft.as_ref().map(|d| &d.text),
        h.session.flow().tree()
    );
    assert!(!h.session.flow().dirty());
    h.frame(vec![Event::Text("Blue".into())]);
    h.key(Key::Enter);
    assert_eq!(h.session.flow().tree().nodes()[1].text, "Blue");
    let child = h.position("Blue");
    let empty = pos2(44., 310.);
    h.frame(vec![Event::PointerMoved(child), press(child, true)]);
    h.frame(vec![Event::PointerMoved(empty)]);
    h.frame(vec![press(empty, false)]);
    assert!(h.view.drag.is_none());
    assert_eq!(h.session.flow().revision(), 1);
    h.key(Key::F2);
    h.frame(vec![Event::Text("Edited".into())]);
    h.click(empty);
    assert_eq!(h.session.flow().tree().nodes()[1].text, "Edited");
}

#[test]
fn flow_branch_identity_follows_reordered_topics_and_inherits_a_new_parent() {
    let mut h = Harness::new();
    h.import("# Map\n## Blue\n### Lake\n## Green");
    let ids = |h: &Harness| {
        layout::arrange(h.session.flow().tree(), true)
            .iter()
            .map(|t| (t.id, t.branch))
            .collect::<std::collections::BTreeMap<_, _>>()
    };
    let original = ids(&h);
    h.drag("Green", "Blue", -16.);
    assert_eq!(h.order(), [1, 4, 2, 3]);
    assert_eq!(ids(&h), original);
    h.drag("Blue", "Green", 0.);
    let nested = ids(&h);
    assert_eq!(nested[&2], nested[&4]);
    assert_eq!(nested[&3], nested[&4]);
}

impl Harness {
    fn control(&mut self, label: &str) {
        let at = self.position(&crate::i18n::text(label));
        self.click(at);
        self.frame(vec![]);
    }

    fn center(&self, id: u32) -> Position {
        self.session
            .flow()
            .tree()
            .node(id)
            .unwrap()
            .position
            .unwrap()
    }
}

#[test]
fn free_drag_tracks_pointer_without_changing_tree_or_jumping_on_release() {
    let mut h = Harness::new();
    h.import("# Script\n## Alpha\n### Leaf\n## Beta");
    h.control("Free");
    assert_eq!(h.session.flow().tree().layout(), MapLayout::Free);
    let at = h.center(2);
    let child = h.center(3);
    let beta = h.position("Beta");
    let start = h.position("Alpha");
    let to = start + vec2(-36., 110.);
    let before = h.session.flow().revision();
    h.frame(vec![Event::PointerMoved(start), press(start, true)]);
    h.frame(vec![Event::PointerMoved(start.lerp(to, 0.3))]);
    h.frame(vec![Event::PointerMoved(to)]);
    assert!(h.view.drag.as_ref().is_some_and(|d| d.free.is_some()));
    assert_eq!(h.session.flow().revision(), before);
    assert!(h.position("Alpha").distance(to) < 2.);
    assert_eq!(h.center(2), at);
    h.frame(vec![press(to, false)]);
    assert!(h.position("Alpha").distance(to) < 2.);
    assert!(h.position("Beta").distance(beta) < 2.);
    assert_eq!(h.session.flow().revision(), before + 1);
    assert_eq!(h.center(3), child);
    assert_eq!(h.order(), [1, 2, 3, 4]);
    h.shortcut(Key::Z, Modifiers::COMMAND);
    assert_eq!(h.center(2), at);
    h.shortcut(Key::Y, Modifiers::COMMAND);
    assert!(h.position("Alpha").distance(to) < 2.);
    let old = h.center(2);
    let press_at = h.position("Alpha");
    let end = press_at + vec2(65., 35.);
    h.modifiers = Modifiers::CTRL;
    h.frame(vec![Event::PointerMoved(press_at), press(press_at, true)]);
    h.frame(vec![Event::PointerMoved(end)]);
    h.frame(vec![press(end, false)]);
    h.modifiers = Modifiers::NONE;
    assert_ne!(h.center(2), old);
    assert_eq!(h.center(2).x - old.x, h.center(3).x - child.x);
    assert_eq!(h.center(2).y - old.y, h.center(3).y - child.y);
    h.modifiers = Modifiers::SHIFT;
    h.drag("Alpha", "Beta", 0.);
    h.modifiers = Modifiers::NONE;
    assert_eq!(h.order(), [1, 4, 2, 3]);
    assert_eq!(h.session.flow().tree().node(2).unwrap().parent, Some(4));
}

#[test]
fn free_drag_cancel_and_concurrent_edit_never_publish_the_preview() {
    let mut h = Harness::new();
    h.import("# Link\n## Side");
    h.control("Free");
    let at = h.center(ROOT);
    for changed in [false, true] {
        let start = h.position("Link");
        let end = start + vec2(40., 70.);
        h.frame(vec![Event::PointerMoved(start), press(start, true)]);
        h.frame(vec![Event::PointerMoved(end)]);
        assert!(h.view.drag.is_some());
        if changed {
            h.session
                .apply(Request::new(
                    "flow.node.rename",
                    json!({"id":2,"text":"Changed"}),
                ))
                .unwrap();
        } else {
            h.key(Key::Escape);
        }
        h.frame(vec![press(end, false)]);
        assert!(h.view.drag.is_none());
        assert_eq!(h.center(ROOT), at);
    }
    assert!(h.view.error.is_some());
}

#[test]
fn style_fields_link_creation_label_edit_and_unlink_use_session_history() {
    let mut h = Harness::new();
    h.import("# Root\n## Scene\n## Cast");
    let scene = h.position("Scene");
    h.click(scene);
    h.control("Style");
    h.control("Pill");
    h.control("Large");
    let style = &h.session.flow().tree().node(2).unwrap().style;
    assert_eq!(style.shape, crate::engine::flow::Shape::Pill);
    assert_eq!(style.size, crate::engine::flow::Size::Large);
    let hex = h.position("#RRGGBB");
    let before = h.session.flow().revision();
    h.click(hex);
    h.frame(vec![Event::Text("#392072".into())]);
    h.key(Key::Enter);
    assert_eq!(h.session.flow().revision(), before + 1);
    assert_eq!(
        h.session
            .flow()
            .tree()
            .node(2)
            .unwrap()
            .style
            .fill
            .as_deref(),
        Some("#392072")
    );
    h.control("Connect");
    assert!(h.view.linking.is_some());
    let cast = h.position("Cast");
    h.click(cast);
    let edge = &h.session.flow().tree().links()[0];
    assert_eq!((edge.from, edge.to), (2, 3));
    let field = h.position(&crate::i18n::text("Optional label"));
    h.click(field);
    h.frame(vec![Event::Text("参照".into())]);
    h.key(Key::Enter);
    assert_eq!(h.session.flow().tree().links()[0].label, "参照");
    h.control("Links");
    assert!(h.view.inspector.panel.is_none());
    let label = h.position("参照");
    h.click(label);
    assert!(h.view.inspector.panel == Some(Panel::Links));
    h.control("Remove link");
    assert!(h.session.flow().tree().links().is_empty());
    assert_eq!(h.order(), [1, 2, 3]);
    h.shortcut(Key::Z, Modifiers::COMMAND);
    assert_eq!(h.session.flow().tree().links()[0].label, "参照");
}

#[test]
fn export_panel_reports_real_size_and_requests_native_paths_without_edits() {
    let mut h = Harness::new();
    h.import("# Export\n## Alpha\n## Beta");
    let before = h.session.flow().revision();
    h.shortcut(Key::E, Modifiers::COMMAND);
    let (w, hgt, fits) = h.session.flow().export_dimensions(2);
    assert!(fits);
    h.position(&format!("{w} × {hgt} px"));
    h.control("Export PNG…");
    assert!(matches!(
        h.request.take(),
        Some(FileCommand::Export {
            svg: false,
            scale: 2,
            dark: false,
            transparent: false
        })
    ));
    h.control("SVG");
    h.control("3×");
    h.control("Graphite");
    h.control("Transparent background");
    h.control("Export SVG…");
    assert!(matches!(
        h.request.take(),
        Some(FileCommand::Export {
            svg: true,
            scale: 3,
            dark: true,
            transparent: true
        })
    ));
    assert_eq!(h.session.flow().revision(), before);
}

#[test]
fn pending_inspector_input_saves_before_focus_loss_and_rejects_stale_labels() {
    let mut h = Harness::new();
    h.import("# Board\n## One\n## Two");
    h.control("Style");
    let field = h.position("#RRGGBB");
    h.click(field);
    h.frame(vec![Event::Text("#ff7700".into())]);
    assert!(h.view.has_draft());
    h.shortcut(Key::S, Modifiers::COMMAND);
    assert!(matches!(h.request.take(), Some(FileCommand::SaveAs)));
    assert_eq!(
        h.session
            .flow()
            .tree()
            .node(ROOT)
            .unwrap()
            .style
            .fill
            .as_deref(),
        Some("#FF7700")
    );
    assert!(!h.view.has_draft());
    h.control("Connect");
    let target = h.position("Two");
    h.click(target);
    let label = h.position(&crate::i18n::text("Optional label"));
    h.click(label);
    h.frame(vec![Event::Text("My draft".into())]);
    assert!(h.view.has_draft());
    h.session
        .apply(Request::new(
            "flow.link.edit",
            json!({"id":1,"target":3,"label":"Outside"}),
        ))
        .unwrap();
    h.frame(vec![]);
    assert!(h.view.has_draft());
    assert!(!h.view.finish(&mut h.session));
    assert_eq!(h.session.flow().tree().links()[0].label, "Outside");
    h.key(Key::Escape);
    assert!(!h.view.has_draft());
    assert_eq!(h.session.flow().tree().links()[0].label, "Outside");
}

#[test]
fn narrow_style_inspector_focuses_the_selection_until_fit_and_reuses_geometry() {
    let mut h = Harness::new();
    h.size = vec2(660., 540.);
    h.import("# Art\n## Left\n### Alpha\n## Right\n### Beta");
    h.control("Free");
    let topic = h.position("Alpha");
    h.click(topic);
    let cache = h.view.plot.as_ref().unwrap().clone();
    h.control("Style");
    assert!(h.view.zoom.unwrap() >= 0.89);
    let selected = h.position("Alpha");
    assert!((selected.x - 210.).abs() < 28.);
    h.control("Fit to Window");
    assert!(h.view.zoom.unwrap() < 0.5);
    assert!(std::sync::Arc::ptr_eq(
        &cache,
        h.view.plot.as_ref().unwrap()
    ));
    h.control("Rectangle");
    assert!(!std::sync::Arc::ptr_eq(
        &cache,
        h.view.plot.as_ref().unwrap()
    ));
}
