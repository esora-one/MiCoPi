use super::*;

impl Harness {
    fn choose(&mut self, text: &str, modifiers: Modifiers) {
        let p = self.position(text);
        self.modifiers = modifiers;
        self.click(p);
        self.modifiers = Modifiers::NONE;
    }

    fn start_box(&mut self, from: Pos2, to: Pos2, modifiers: Modifiers) {
        self.modifiers = modifiers;
        self.frame(vec![Event::PointerMoved(from), press(from, true)]);
        self.frame(vec![Event::PointerMoved(from.lerp(to, 0.3))]);
        self.frame(vec![Event::PointerMoved(to)]);
        assert!(self.view.marquee.is_some());
    }

    fn release(&mut self, pos: Pos2) {
        self.frame(vec![press(pos, false)]);
        self.modifiers = Modifiers::NONE;
        self.frame(vec![]);
    }

    fn selection_is(&self, expected: &[u32]) {
        assert_eq!(self.view.selection, expected.iter().copied().collect());
        if !expected.is_empty() {
            assert!(self.view.selection.contains(&self.view.selected));
        }
    }
}

#[test]
fn ctrl_shift_selection_is_transient_and_filters_folded_or_replaced_topics() {
    let mut h = Harness::new();
    h.import("# Book\n## Day\n### Sunrise\n## Night");
    let before = h.session.flow().revision();
    h.choose("Day", Modifiers::NONE);
    h.choose("Night", Modifiers::CTRL);
    h.selection_is(&[2, 4]);
    h.choose("Sunrise", Modifiers::SHIFT);
    h.selection_is(&[2, 3, 4]);
    h.choose("Night", Modifiers::CTRL);
    h.selection_is(&[2, 3]);
    h.key(Key::Delete);
    h.key(Key::F2);
    h.key(Key::Tab);
    assert!(!h.view.has_draft());
    h.shortcut(Key::A, Modifiers::COMMAND);
    h.selection_is(&[1, 2, 3, 4]);
    assert_eq!(h.session.flow().revision(), before);
    h.session
        .apply(Request::new(
            "flow.node.collapse",
            json!({"id":2,"collapsed":true}),
        ))
        .unwrap();
    h.frame(vec![]);
    h.selection_is(&[1, 2, 4]);
    h.key(Key::Escape);
    h.selection_is(&[]);
    h.shortcut(Key::A, Modifiers::COMMAND);
    h.selection_is(&[1, 2, 4]);
    h.view
        .execute(&mut h.session, "flow.new", json!({"discard":true}));
    h.frame(vec![]);
    h.selection_is(&[1]);
    h.key(Key::F2);
    h.shortcut(Key::A, Modifiers::COMMAND);
    assert!(h.view.has_draft());
    h.selection_is(&[1]);
}

#[test]
fn marquee_previews_and_combines_in_either_direction_without_changing_map() {
    let mut h = Harness::new();
    h.import("# Book\n## Aster\n## Birch\n## Cedar\n## Dogwood");
    h.control("Right tree");
    let before = h.session.flow().revision();
    let a = h.position("Aster");
    let b = h.position("Birch");
    let c = h.position("Cedar");
    let pad = vec2(34., 38.);
    let start = a - pad;
    let end = b + pad;
    h.start_box(start, end, Modifiers::NONE);
    assert_eq!(*h.view.highlighted(), BTreeSet::from([2, 3]));
    h.selection_is(&[ROOT]);
    h.release(end);
    h.selection_is(&[2, 3]);
    h.start_box(c + pad, b - pad, Modifiers::SHIFT);
    h.release(b - pad);
    h.selection_is(&[2, 3, 4]);
    h.start_box(start, end, Modifiers::CTRL);
    h.release(end);
    h.selection_is(&[4]);
    h.start_box(start, end, Modifiers::NONE);
    h.key(Key::Escape);
    h.release(end);
    h.selection_is(&[4]);
    h.start_box(start, end, Modifiers::NONE);
    h.release(pos2(-8., -10.));
    h.selection_is(&[4]);
    assert_eq!(h.session.flow().revision(), before);
    h.start_box(start, end, Modifiers::NONE);
    h.session
        .apply(Request::new(
            "flow.node.rename",
            json!({"id":4,"text":"Changed"}),
        ))
        .unwrap();
    h.release(end);
    h.selection_is(&[4]);
    assert!(h.view.error.is_some());
    assert!(h.view.marquee.is_none());
}

#[test]
fn mixed_values_change_only_clicked_fields_even_when_the_focus_already_matches() {
    let mut h = Harness::new();
    h.import("# Script\n## Act I\n## Act II\n## Act III");
    for (id, shape, fill, size, bold) in [
        (2, "rectangle", "#111122", "small", false),
        (3, "pill", "#FADAAA", "large", true),
    ] {
        h.session
            .apply(Request::new(
                "flow.node.style",
                json!({"id":id,"style":{"shape":shape,"fill":fill,"size":size,"bold":bold}}),
            ))
            .unwrap();
    }
    h.choose("Act I", Modifiers::NONE);
    h.choose("Act II", Modifiers::CTRL);
    h.control("Style");
    h.selection_is(&[2, 3]);
    let rev = h.session.flow().revision();
    let before = h.session.flow().tree().clone();
    h.position(&crate::i18n::text("Mixed"));
    h.control("Pill");
    assert_eq!(h.session.flow().revision(), rev + 1);
    let node = |h: &Harness, id| h.session.flow().tree().node(id).unwrap().style.clone();
    assert_eq!(node(&h, 2).shape, crate::engine::flow::Shape::Pill);
    assert_eq!(node(&h, 2).size, crate::engine::flow::Size::Small);
    assert_eq!(node(&h, 3).size, crate::engine::flow::Size::Large);
    h.shortcut(Key::Z, Modifiers::COMMAND);
    assert_eq!(h.session.flow().tree(), &before);
    h.selection_is(&[2, 3]);
    h.control("Bold");
    assert_eq!(node(&h, 2).bold, Some(true));
    assert_eq!(node(&h, 3).bold, Some(true));
    let mixed = h
        .frame(vec![])
        .shapes
        .iter()
        .filter_map(|s| locate(&s.shape, &crate::i18n::text("Mixed")))
        .find(|p| p.x > h.size.x - 130.)
        .expect("mixed color field");
    h.click(mixed);
    h.frame(vec![Event::Text("#ff7788".into())]);
    assert!(h.view.inspector.dirty());
    h.shortcut(Key::S, Modifiers::COMMAND);
    assert!(matches!(h.request.take(), Some(FileCommand::SaveAs)));
    for id in [2, 3] {
        assert_eq!(node(&h, id).fill.as_deref(), Some("#FF7788"));
        assert_eq!(node(&h, id).shape, before.node(id).unwrap().style.shape);
        assert_eq!(node(&h, id).size, before.node(id).unwrap().style.size);
    }
    h.shortcut(Key::Z, Modifiers::COMMAND);
    assert_eq!(node(&h, 2).fill.as_deref(), Some("#111122"));
    assert_eq!(node(&h, 3).fill.as_deref(), Some("#FADAAA"));
    h.control("Reset style");
    for id in [2, 3] {
        assert_eq!(node(&h, id), Default::default());
    }
    for id in [ROOT, 4] {
        assert_eq!(h.session.flow().tree().node(id), before.node(id));
    }
}

#[test]
fn dragging_selected_topics_translates_exact_members_and_never_reparents() {
    let mut h = Harness::new();
    h.import("# Plan\n## Coast\n### Boat\n## Forest");
    h.control("Free");
    h.choose("Coast", Modifiers::NONE);
    h.choose("Forest", Modifiers::CTRL);
    let before = h.session.flow().tree().clone();
    let rev = h.session.flow().revision();
    let start = h.position("Coast");
    let end = start + vec2(-47., 86.);
    let fixed = h.position("Boat");
    let second = h.position("Forest");
    h.frame(vec![Event::PointerMoved(start), press(start, true)]);
    h.frame(vec![Event::PointerMoved(start.lerp(end, 0.3))]);
    h.frame(vec![Event::PointerMoved(end)]);
    let delta = h.position("Coast") - start;
    assert!((h.position("Forest") - second - delta).length() < 2.);
    assert!(h.position("Boat").distance(fixed) < 2.);
    assert_eq!(h.session.flow().tree(), &before);
    h.release(end);
    h.selection_is(&[2, 4]);
    assert_eq!(h.session.flow().revision(), rev + 1);
    assert_eq!(h.session.flow().tree().node(3), before.node(3));
    let moved = h.session.flow().tree().clone();
    h.shortcut(Key::Z, Modifiers::COMMAND);
    h.selection_is(&[2, 4]);
    assert_eq!(h.session.flow().tree(), &before);
    h.shortcut(Key::Y, Modifiers::COMMAND);
    assert_eq!(h.session.flow().tree(), &moved);
    let start = h.position("Forest");
    let end = start + vec2(65., 70.);
    h.frame(vec![Event::PointerMoved(start), press(start, true)]);
    h.frame(vec![Event::PointerMoved(end)]);
    h.key(Key::Escape);
    h.release(end);
    assert_eq!(h.session.flow().tree(), &moved);
    h.selection_is(&[2, 4]);
}

#[test]
fn arrange_panel_switches_layout_and_applies_one_edit_per_button() {
    let mut h = Harness::new();
    h.import("# Script\n## Dawn\n## Noon\n## Dusk");
    h.choose("Dawn", Modifiers::NONE);
    h.choose("Noon", Modifiers::CTRL);
    h.choose("Dusk", Modifiers::SHIFT);
    h.control("Arrange");
    let rev = h.session.flow().revision();
    h.control("Tidy row");
    assert_eq!(h.session.flow().revision(), rev);
    h.control("Switch to Free");
    h.selection_is(&[2, 3, 4]);
    let root = h.center(ROOT);
    let r = h.session.flow().revision();
    h.control("Tidy row");
    assert_eq!(h.session.flow().revision(), r + 1);
    let mut points = [h.center(2), h.center(3), h.center(4)];
    points.sort_by_key(|p| p.x);
    assert_eq!(points[0].y, points[1].y);
    assert_eq!(points[0].y, points[2].y);
    assert_eq!(points[2].x - points[1].x, layout::STEP_X);
    assert_eq!(points[1].x - points[0].x, layout::STEP_X);
    h.control("Left");
    assert_eq!(h.center(2).x, points[0].x);
    assert_eq!(h.center(3).x, points[0].x);
    assert_eq!(h.center(4).x, points[0].x);
    h.shortcut(Key::Z, Modifiers::COMMAND);
    h.selection_is(&[2, 3, 4]);
    let mid = (2..=4).find(|&id| h.center(id).x == points[1].x).unwrap();
    h.session
        .apply(Request::new(
            "flow.node.position",
            json!({"id":mid,"x":points[1].x+40,"y":points[1].y+13}),
        ))
        .unwrap();
    h.control("Horizontal");
    assert_eq!(h.center(mid).x, points[1].x);
    assert_eq!(h.center(mid).y, points[1].y + 13);
    assert_eq!(h.center(ROOT), root);
    h.control("Tidy column");
    assert_eq!(h.center(2).x, h.center(3).x);
    assert_eq!(h.center(2).x, h.center(4).x);
    h.selection_is(&[2, 3, 4]);
}

#[test]
fn snapping_uses_the_preview_offset_on_release_and_alt_temporarily_bypasses_it() {
    let mut h = Harness::new();
    h.import("# Plan\n## First\n## Last");
    h.control("Free");
    h.session
        .apply(Request::new(
            "flow.node.position",
            json!({"id":2,"x":240,"y":-145}),
        ))
        .unwrap();
    h.control("Fit to Window");
    let before = h.center(2);
    let rev = h.session.flow().revision();
    for (i, bypass) in [false, true, true].into_iter().enumerate() {
        if i == 2 {
            h.control("Snap");
            assert!(!h.view.snap);
        }
        let start = h.position("First");
        let target = pos2(start.x + 42., h.position("Last").y + 4.);
        h.frame(vec![Event::PointerMoved(start), press(start, true)]);
        h.frame(vec![Event::PointerMoved(start.lerp(target, 0.5))]);
        if i == 1 {
            h.modifiers = Modifiers::ALT;
        }
        h.frame(vec![Event::PointerMoved(target)]);
        assert_eq!(h.view.guides.is_empty(), bypass);
        let at = h.position("First");
        assert_eq!(h.center(2), before);
        h.release(target);
        assert!(h.view.guides.is_empty());
        assert!(at.distance(h.position("First")) < 1.6);
        assert_eq!(h.center(2).y == h.center(3).y, !bypass);
        assert_eq!(h.session.flow().revision(), rev + 2 * i as u64 + 1);
        h.shortcut(Key::Z, Modifiers::COMMAND);
        assert_eq!(h.center(2), before);
    }
}

#[test]
fn space_and_middle_pan_over_selected_topics_without_starting_a_move_or_marquee() {
    let mut h = Harness::new();
    h.import("# Plan\n## First\n## Last");
    h.control("Free");
    h.shortcut(Key::A, Modifiers::COMMAND);
    let before = h.session.flow().revision();
    for button in [PointerButton::Primary, PointerButton::Middle] {
        let start = h.position("First");
        let end = start + vec2(-52., 36.);
        let pointer = |pos, pressed| Event::PointerButton {
            pos,
            pressed,
            button,
            modifiers: Modifiers::NONE,
        };
        let space = |pressed| Event::Key {
            key: Key::Space,
            physical_key: Some(Key::Space),
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        if button == PointerButton::Primary {
            h.frame(vec![space(true)]);
        }
        h.frame(vec![Event::PointerMoved(start), pointer(start, true)]);
        h.frame(vec![Event::PointerMoved(start.lerp(end, 0.4))]);
        h.frame(vec![Event::PointerMoved(end)]);
        assert!(h.view.drag.is_none() && h.view.marquee.is_none());
        h.frame(vec![pointer(end, false)]);
        if button == PointerButton::Primary {
            h.frame(vec![space(false)]);
        }
        assert!(h.position("First").distance(end) < 2.);
        h.selection_is(&[1, 2, 3]);
        assert_eq!(h.session.flow().revision(), before);
    }
}

#[test]
fn explicit_zoom_can_inspect_a_wide_selection_after_tidy() {
    let mut h = Harness::new();
    h.import("# Script\n## Dawn\n## Morning\n## Noon\n## Afternoon\n## Night");
    h.shortcut(Key::A, Modifiers::COMMAND);
    h.control("Free");
    h.control("Arrange");
    h.control("Tidy row");
    h.frame(vec![]);
    let fit = h.view.zoom.unwrap();
    let rev = h.session.flow().revision();
    h.control("+");
    h.frame(vec![]);
    assert!(h.view.zoom.unwrap() > fit);
    h.selection_is(&[1, 2, 3, 4, 5, 6]);
    assert_eq!(h.session.flow().revision(), rev);
}

#[test]
fn an_external_fold_cannot_retarget_pending_group_color_or_position() {
    for color in [true, false] {
        let mut h = Harness::new();
        h.import("# Board\n## Scene\n### Prop\n## Actor");
        h.control("Free");
        h.choose("Actor", Modifiers::NONE);
        h.choose("Prop", Modifiers::CTRL);
        h.selection_is(&[3, 4]);
        let start = h.position("Prop");
        let end = start + vec2(51., 74.);
        if color {
            h.control("Style");
            let field = h.position("#RRGGBB");
            h.click(field);
            h.frame(vec![Event::Text("#ff7700".into())]);
            assert!(h.view.inspector.dirty());
            h.shortcut(Key::A, Modifiers::COMMAND);
            h.selection_is(&[3, 4]);
        } else {
            h.frame(vec![Event::PointerMoved(start), press(start, true)]);
            h.frame(vec![Event::PointerMoved(end)]);
            assert!(h.view.drag.is_some());
        }
        h.session
            .apply(Request::new(
                "flow.node.collapse",
                json!({"id":2,"collapsed":true}),
            ))
            .unwrap();
        let folded = h.session.flow().tree().clone();
        let revision = h.session.flow().revision();
        h.frame(vec![]);
        h.selection_is(&[4]);
        if color {
            assert!(h.view.has_draft());
            h.shortcut(Key::S, Modifiers::COMMAND);
            assert!(h.request.is_none());
            assert!(!h.view.finish(&mut h.session));
            assert_eq!(h.view.inspector.draft().unwrap(), "#ff7700");
        } else {
            assert!(h.view.drag.is_none());
            h.release(end);
            assert!(h.view.guides.is_empty());
        }
        h.key(Key::Escape);
        h.selection_is(&[4]);
        assert!(!h.view.has_draft());
        assert_eq!(h.session.flow().revision(), revision);
        assert_eq!(h.session.flow().tree(), &folded);
    }
}
