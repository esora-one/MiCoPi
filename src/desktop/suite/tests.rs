use super::*;
use crate::desktop::tests::{frame, studio};

fn switch(app: &mut Studio, ctx: &Context, dest: Destination) {
    app.navigate(ctx, dest);
    app.consume_ui_effects(ctx);
    assert_eq!(app.suite.active, dest);
    assert_eq!(app.editor.session.suite_active, Some(dest));
    assert_eq!(
        app.editor.session.suite_result.as_ref().unwrap()["status"],
        "applied"
    );
}

#[test]
fn suite_round_trip_preserves_unsaved_painting_docks_history_and_draft() {
    let mut app = studio();
    let ctx = Context::default();
    app.apply_window_command(
        &ctx,
        &json!({"panel":"brush","operation":"float","x":-550,"y":100,"width":400,"height":450}),
    )
    .unwrap();
    let dock = encode_dock(&app.dock).unwrap();
    let initial = app.editor.session.doc.layers.len();
    assert!(app.editor.core("layer.add", json!({})));
    app.editor.open_transform();
    app.editor.transform.as_mut().unwrap().params.translate_x = 9.;
    let s = &mut app.editor.session;
    assert!(s.doc.dirty);
    let id = s.doc.identity;
    let revision = s.revision;
    let history = s.doc.history_bytes();
    let events = s.replay_journal(false).unwrap().entries.len();
    for dest in [
        Destination::Home,
        Destination::Flow,
        Destination::Note,
        Destination::Paint,
    ] {
        switch(&mut app, &ctx, dest);
        let s = &mut app.editor.session;
        assert_eq!(s.doc.identity, id);
        assert!(s.doc.dirty);
        assert_eq!(s.revision, revision);
        assert_eq!(s.doc.history_bytes(), history);
        assert_eq!(s.replay_journal(false).unwrap().entries.len(), events);
        assert_eq!(encode_dock(&app.dock).unwrap(), dock);
        assert_eq!(
            app.editor.transform.as_ref().unwrap().params.translate_x,
            9.
        );
    }
    app.editor.transform = None;
    assert!(app.editor.core("history.undo", json!({})));
    assert_eq!(app.editor.session.doc.layers.len(), initial);
}

#[test]
fn suite_rechecks_local_contact_and_never_runs_a_rejected_launch() {
    let mut app = studio();
    let ctx = Context::default();
    app.navigate(&ctx, Destination::Home);
    app.editor.pen_active = true;
    app.consume_ui_effects(&ctx);
    assert!(app.editor.pen_active);
    assert_eq!(app.suite.active, Destination::Paint);
    assert_eq!(
        app.editor.session.suite_result.as_ref().unwrap()["status"],
        "failed"
    );
    app.editor.pen_active = false;
    switch(&mut app, &ctx, Destination::Home);
    app.navigate(&ctx, Destination::Paint);
    app.suite.launch_action = Some(Action::New);
    app.editor.input_owned = true;
    app.consume_ui_effects(&ctx);
    assert!(app.suite.launch_action.is_none());
    assert_eq!(app.suite.active, Destination::Home);
    app.editor.input_owned = false;
    switch(&mut app, &ctx, Destination::Paint);
    assert!(app.editor.actions.is_empty());
}

fn locate(shape: &Shape, label: &str) -> Option<Pos2> {
    match shape {
        Shape::Text(t) if t.galley.text() == label => Some(t.pos + t.galley.size() * 0.5),
        Shape::Vec(items) => items.iter().find_map(|s| locate(s, label)),
        _ => None,
    }
}

#[test]
fn suite_home_cards_open_in_all_catalogs_and_keep_paint_shortcuts_inactive() {
    let mut app = studio();
    for lang in crate::i18n::Language::ALL {
        app.editor.settings.ui.language = lang;
        for size in [vec2(960., 680.), vec2(1600., 1000.)] {
            let ctx = Context::default();
            switch(&mut app, &ctx, Destination::Home);
            let output = frame(&mut app, &ctx, size, vec![], 0.);
            let find = |text: &str| {
                output
                    .shapes
                    .iter()
                    .find_map(|s| locate(&s.shape, text))
                    .expect(text)
            };
            let title = crate::i18n::text_in(lang, "Choose a workspace");
            assert!(find(&title).y > app.editor.settings.ui.title_height);
            let pos = find(&crate::i18n::text_in(lang, "Read Markdown notes"));
            assert!(Rect::from_min_size(Pos2::ZERO, size).contains(pos));
            for (time, pressed) in [(1., true), (2., false)] {
                let _ = frame(
                    &mut app,
                    &ctx,
                    size,
                    vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        },
                    ],
                    time,
                );
            }
            let _ = frame(&mut app, &ctx, size, vec![], 3.);
            assert_eq!(app.suite.active, Destination::Note);
            let before = app.editor.session.selected_tool.clone();
            let _ = frame(
                &mut app,
                &ctx,
                size,
                vec![Event::Key {
                    key: Key::E,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }],
                4.,
            );
            assert_eq!(app.editor.session.selected_tool, before);
            assert_eq!(app.editor.canvas, Rect::NOTHING);
            switch(&mut app, &ctx, Destination::Flow);
            let _ = frame(&mut app, &ctx, size, vec![], 5.);
            assert_eq!(app.suite.preview.as_ref().unwrap().name, "Lanterns.md");
        }
    }
    crate::i18n::set_language(crate::i18n::Language::English);
}

#[test]
fn suite_invalid_markdown_retains_the_previous_preview() {
    let mut app = studio();
    app.suite.preview = Some(example());
    let path = app.layout_path.with_file_name("nonexistent-note.md");
    assert!(app.suite.open_preview(&path).is_err());
    assert_eq!(app.suite.preview.unwrap().name, "Lanterns.md");
}
