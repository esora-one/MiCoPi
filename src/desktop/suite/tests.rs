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
            // egui treats a one-second press as a long hold, not a click.
            for (time, pressed) in [(1., true), (1.08, false)] {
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
            assert_eq!(app.suite.active, Destination::Note, "{lang:?} {size:?}");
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

fn press(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

fn position(output: &FullOutput, label: &str) -> Pos2 {
    output
        .shapes
        .iter()
        .find_map(|s| locate(&s.shape, label))
        .expect(label)
}

#[test]
fn suite_preview_outline_pan_zoom_and_return_to_source() {
    // Exercise the product views directly with stable widget IDs and real egui input.
    crate::i18n::set_language(crate::i18n::Language::English);
    let ctx = Context::default();
    let a = Appearance::default();
    let c = theme::Colors::new(&a);
    theme::fonts(&ctx);
    theme::apply(&ctx, &a);
    let text = format!(
        "# Act one\n{}## Act two\n{}",
        "One\n".repeat(240),
        "Two\n".repeat(240)
    );
    let source = Preview::read("story.md".into(), text.as_bytes()).unwrap();
    let map = example();
    let mut note = note::View::default();
    let mut flow = flow::View::default();
    let size = vec2(960., 680.);
    let mut render = |dest: Destination, events: Vec<Event>| {
        ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                events,
                focused: true,
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    ui.push_id(dest, |ui| match dest {
                        Destination::Flow => flow.show(ui, &a, &c, &map),
                        Destination::Note => note.show(ui, &a, &c, &source),
                        _ => unreachable!(),
                    });
                });
            },
        )
    };
    let out = render(Destination::Note, vec![]);
    let jump = position(&out, "Act two");
    assert!(!out
        .shapes
        .iter()
        .any(|s| locate(&s.shape, "## Act two").is_some()));
    render(
        Destination::Note,
        vec![Event::PointerMoved(jump), press(jump, true)],
    );
    render(Destination::Note, vec![press(jump, false)]);
    let out = render(Destination::Note, vec![]);
    assert!(position(&out, "## Act two").y < 60.);

    let out = render(Destination::Flow, vec![]);
    let start = position(&out, "Characters");
    render(
        Destination::Flow,
        vec![Event::PointerMoved(start), press(start, true)],
    );
    let end = start + vec2(45., 15.);
    let out = render(Destination::Flow, vec![Event::PointerMoved(end)]);
    let anchor = position(&out, "Characters");
    assert!((anchor - end).length() < 2.);
    let distance = anchor.distance(position(&out, "Rei"));
    render(Destination::Flow, vec![press(end, false)]);
    let out = render(
        Destination::Flow,
        vec![
            Event::PointerMoved(anchor),
            Event::MouseWheel {
                unit: MouseWheelUnit::Point,
                delta: vec2(0., 25.),
                modifiers: Modifiers::NONE,
            },
        ],
    );
    let zoomed = position(&out, "Characters");
    assert!((zoomed - anchor).length() < 2.);
    assert!(zoomed.distance(position(&out, "Rei")) > distance);
    let fit = position(&out, "Fit to Window");
    render(
        Destination::Flow,
        vec![Event::PointerMoved(fit), press(fit, true)],
    );
    let out = render(Destination::Flow, vec![press(fit, false)]);
    assert!((position(&out, "Characters") - start).length() < 2.);
    let out = render(Destination::Note, vec![]);
    assert!(position(&out, "## Act two").y < 60.);
}

#[test]
fn suite_flow_edits_survive_navigation_and_protect_exit_without_a_native_prompt() {
    let mut app = studio();
    let ctx = Context::default();
    let size = vec2(1024., 680.);
    let before = app.editor.session.doc.identity;
    let revision = app.editor.session.revision;
    let history = app.editor.session.doc.history_bytes();
    switch(&mut app, &ctx, Destination::Flow);
    let _ = frame(&mut app, &ctx, size, vec![], 1.);
    let _ = frame(
        &mut app,
        &ctx,
        size,
        vec![Event::Key {
            key: Key::Tab,
            physical_key: Some(Key::Tab),
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
        1.04,
    );
    assert!(app.suite.map.has_draft());
    assert!(app.flow_unsaved());
    let _ = frame(
        &mut app,
        &ctx,
        size,
        vec![Event::Text("Storyboard".into())],
        1.08,
    );
    switch(&mut app, &ctx, Destination::Note);
    assert!(!app.suite.map.has_draft());
    assert_eq!(
        app.editor.session.flow().tree().nodes()[1].text,
        "Storyboard"
    );
    let _ = frame(&mut app, &ctx, size, vec![], 1.16);
    assert_eq!(app.suite.preview.as_ref().unwrap().name, "Lanterns.md");
    for dest in [Destination::Paint, Destination::Home, Destination::Flow] {
        switch(&mut app, &ctx, dest);
        let s = &app.editor.session;
        assert_eq!(s.doc.identity, before);
        assert_eq!(s.doc.history_bytes(), history);
        assert_eq!(s.revision, revision);
        assert!(s.flow().dirty());
        assert!(!app.confirm_discard_flow());
        assert!(app
            .suite
            .window_title("Test", false, s.flow())
            .contains('*'));
    }
    app.editor.actions.push(Action::UiCommand(19999));
    let _ = frame(&mut app, &ctx, size, vec![], 1.24);
    assert!(!app.allow_close);
    assert!(app
        .suite
        .map
        .execute(&mut app.editor.session, "flow.undo", json!({})));
    assert!(!app.flow_unsaved());
    assert!(app.confirm_discard_flow());
}

#[test]
fn suite_flow_import_creates_an_independent_map_and_keeps_note_text_intact() {
    let mut app = studio();
    let ctx = Context::default();
    let size = vec2(960., 680.);
    switch(&mut app, &ctx, Destination::Flow);
    let mut time = 1.;
    let mut click = |app: &mut Studio, label: &str| {
        let out = frame(app, &ctx, size, vec![], time);
        let p = position(&out, &crate::i18n::text(label));
        let _ = frame(
            app,
            &ctx,
            size,
            vec![Event::PointerMoved(p), press(p, true)],
            time + 0.04,
        );
        let _ = frame(app, &ctx, size, vec![press(p, false)], time + 0.08);
        time += 0.24;
    };
    click(&mut app, "Note outline");
    assert!(app.suite.show_outline);
    click(&mut app, "Use as map");
    assert!(!app.suite.show_outline);
    assert_eq!(
        app.editor.session.flow().tree().nodes().len(),
        example().headings.len()
    );
    assert!(app.suite.map.execute(
        &mut app.editor.session,
        "flow.node.rename",
        json!({"id":1,"text":"Changed"})
    ));
    assert_eq!(app.suite.preview.as_ref().unwrap().lines, example().lines);
    click(&mut app, "Note outline");
    click(&mut app, "Use as map");
    assert!(app.suite.show_outline);
    assert_eq!(app.editor.session.flow().tree().nodes()[0].text, "Changed");
    click(&mut app, "Back to map");
    assert!(!app.suite.show_outline);
}

#[test]
fn suite_flow_attached_client_publishes_the_same_map_as_the_desktop_frame() {
    use crate::automation::{
        batch::Backend,
        ipc::{Remote, Server},
    };
    use sha2::{Digest, Sha256};
    use std::{
        sync::mpsc,
        time::{Duration, SystemTime, UNIX_EPOCH},
    };
    let mut app = studio();
    let ctx = Context::default();
    let size = vec2(1100., 720.);
    switch(&mut app, &ctx, Destination::Flow);
    let _ = frame(&mut app, &ctx, size, vec![], 0.);
    let paint = |app: &Studio| {
        let s = &app.editor.session;
        (s.doc.identity, s.revision, s.doc.history_bytes())
    };
    let before = paint(&app);
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target/test-output/flow")
        .join(format!(
            "attach-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    let endpoint = dir.join("session.json");
    let (wake, ready) = mpsc::channel();
    app.action_server = Some(
        Server::start(endpoint.clone(), move || {
            let _ = wake.send(());
        })
        .unwrap(),
    );
    let mut remote = Remote::from_file(&endpoint).unwrap();
    let actions = [
        ("flow.node.add", json!({"target":1,"text":"Lantern"})),
        ("flow.layout", json!({"layout":"free"})),
        ("flow.node.position", json!({"id":2,"x":290,"y":-80})),
        (
            "flow.node.style",
            json!({"id":2,"style":{"shape":"pill","fill":"#A3E5D2"}}),
        ),
        (
            "flow.link.add",
            json!({"id":1,"target":2,"label":"Arrival"}),
        ),
        (
            "flow.nodes.style",
            json!({"ids":[2,1],"style":{"bold":true},"expected_flow_revision":5}),
        ),
        (
            "flow.nodes.translate",
            json!({"ids":[1,2],"dx":-38,"dy":24,"expected_flow_revision":6}),
        ),
        (
            "flow.nodes.arrange",
            json!({"ids":[1,2],"mode":"tidy_row","expected_flow_revision":7}),
        ),
        ("flow.save", json!({"path":dir.join("attached.micoflow")})),
        ("flow.state", json!({})),
        (
            "flow.export",
            json!({"path":dir.join("map.svg"),"expected_flow_revision":9}),
        ),
        (
            "flow.export",
            json!({"path":dir.join("map.png"),"expected_flow_revision":9}),
        ),
        ("flow.state", json!({})),
    ];
    let count = actions.len();
    let client = std::thread::spawn(move || {
        actions
            .into_iter()
            .map(|(id, args)| {
                remote
                    .dispatch(crate::application::Action::new(id, args))
                    .unwrap()["result"]
                    .take()
            })
            .collect::<Vec<_>>()
    });
    // Drive the same UI-thread poll used by the desktop. Block for a queued
    // request instead of relying on window visibility or timing a mouse click.
    for i in 1..=count {
        ready.recv_timeout(Duration::from_secs(15)).unwrap();
        let _ = frame(&mut app, &ctx, size, vec![], i as f64 * 0.05);
    }
    let results = client.join().unwrap();
    let out = frame(&mut app, &ctx, size, vec![], 1.);
    for label in ["Lantern", "Arrival"] {
        assert!(
            out.shapes.iter().any(|s| locate(&s.shape, label).is_some()),
            "{label}"
        );
    }
    let state = &results[9];
    assert_eq!(*state, results[12]);
    assert_eq!(state["dirty"], false);
    assert_eq!(state["layout"], "free");
    let nodes = &state["nodes"];
    assert_eq!(nodes[1]["style"]["shape"], "pill");
    assert_eq!(nodes[1]["style"]["fill"], "#A3E5D2");
    assert_eq!(nodes[0]["style"]["bold"], true);
    assert_eq!(nodes[1]["style"]["bold"], true);
    assert_eq!(nodes[0]["position"]["y"], nodes[1]["position"]["y"]);
    for (i, name) in [(10, "map.svg"), (11, "map.png")] {
        let bytes = std::fs::read(dir.join(name)).unwrap();
        assert_eq!(results[i]["sha256"], format!("{:x}", Sha256::digest(bytes)));
        assert_eq!(results[i]["link_count"], 1);
    }
    assert_eq!(paint(&app), before);
    app.action_server = None;
    assert!(!endpoint.exists());
}
