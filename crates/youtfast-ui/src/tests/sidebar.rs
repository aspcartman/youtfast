use super::*;

#[test]
fn the_default_sidebar_keeps_its_original_buttons_and_order() {
    let mut state = State::default();
    assert_eq!(
        views(&state),
        [
            View::Home,
            View::Subscriptions,
            View::History,
            View::WatchLater,
            View::Playlists,
            View::Notifications,
            View::Account,
            View::Settings,
        ]
    );
    state.account = youtfast_app::AccountState::SignedIn(1);
    assert_eq!(views(&state).len(), 9);
    assert_eq!(views(&state)[4..6], [View::Liked, View::Playlists]);
}

#[test]
fn the_sidebar_hides_and_reorders_buttons_and_keeps_signed_in_ones_gated() {
    let mut state = State::default();
    let mut entries = default_sidebar();
    entries.swap(0, 2);
    entries[1].visible = false;
    entries[4].visible = true;
    state.settings.sidebar = sanitize_sidebar(entries);
    assert_eq!(
        views(&state),
        [
            View::History,
            View::Home,
            View::WatchLater,
            View::Playlists,
            View::Notifications,
            View::Account,
            View::Settings,
        ]
    );
    // Shown in the setting, but still only for a signed-in account.
    state.account = youtfast_app::AccountState::SignedIn(1);
    assert!(views(&state).contains(&View::Liked));
    assert!(!views(&state).contains(&View::Subscriptions));
}

#[test]
fn account_and_settings_stay_in_a_sidebar_saved_with_them_hidden() {
    let mut state = State::default();
    state.settings.sidebar = sanitize_sidebar(
        default_sidebar()
            .into_iter()
            .map(|e| SidebarEntry {
                visible: false,
                ..e
            })
            .collect(),
    );
    assert_eq!(views(&state), [View::Account, View::Settings]);
}

#[test]
fn the_badges_follow_their_buttons_when_moved() {
    let mut state = State::default();
    let mut entries = default_sidebar();
    entries.reverse();
    state.settings.sidebar = entries;
    let items = sidebar_items(&state);
    assert_eq!(items[0].1, View::Settings);
    assert_eq!(items[0].3, None);
    let notifications = items.iter().find(|i| i.1 == View::Notifications).unwrap();
    assert_eq!(notifications.3, Some(0));
}

#[test]
fn the_watch_page_rail_yields_to_the_toggle() {
    let ctx = egui::Context::default();
    youtfast_appearance::theme::install_fonts(&ctx);
    let mut state = State {
        view: View::Watch,
        watching: Some(Video::from_id("aaaaaaaaaaa".into())),
        settings: youtfast_storage::settings::Settings {
            sidebar_collapsed: true,
            ..Default::default()
        },
        ..State::default()
    };
    let mut actions = Vec::new();

    // Untouched, the watch page folds the sidebar to its rail.
    let mut label = None;
    for frame in 0..3 {
        label = sidebar_label_x(&ctx, &mut state, frame, Vec::new(), &mut actions);
    }
    assert_eq!(label, None, "the watch page starts on the rail");

    // The toggle's first press there opens it (#25).
    assert!(sidebar_label_x(&ctx, &mut state, 3, toggle_press(), &mut actions).is_none());
    let action = actions.pop().expect("the `b` key emits the toggle action");
    assert!(
        state.settings.sidebar_collapsed,
        "the flag waits for the action to apply"
    );
    assert!(youtfast_app::apply_sidebar_action(
        &mut state, action, 1512.0
    ));
    assert!(!state.settings.sidebar_collapsed);
    assert!(state.sidebar_toggled);
    let mut label = None;
    for frame in 4..7 {
        label = sidebar_label_x(&ctx, &mut state, frame, Vec::new(), &mut actions);
    }
    assert!(label.is_some(), "the sidebar opens on the watch page");

    let restart_ctx = egui::Context::default();
    youtfast_appearance::theme::install_fonts(&restart_ctx);
    let mut restarted = State {
        view: View::Watch,
        settings: state.settings.clone(),
        ..State::default()
    };
    let mut restart_actions = Vec::new();
    assert_eq!(
        sidebar_label_x(
            &restart_ctx,
            &mut restarted,
            0,
            Vec::new(),
            &mut restart_actions
        ),
        None,
        "the automatic Watch rail returns on a new run"
    );

    state.view = View::Home;
    assert!(
        sidebar_label_x_at_width(&ctx, &mut state, 7, 800.0, Vec::new(), &mut actions).is_some(),
        "the open choice overrides Home's narrow-window rail"
    );
    state.view = View::Watch;
    assert!(
        sidebar_label_x(&ctx, &mut state, 8, Vec::new(), &mut actions).is_some(),
        "the open choice persists when returning to watch"
    );

    // The next press folds it back; it applies after the frame, so the
    // visuals are read on the frames that follow. The choice then rules
    // every page.
    sidebar_label_x(&ctx, &mut state, 9, toggle_press(), &mut actions);
    let action = actions
        .pop()
        .expect("the second `b` emits the toggle action");
    assert!(youtfast_app::apply_sidebar_action(
        &mut state, action, 1512.0
    ));
    assert!(state.settings.sidebar_collapsed);
    let mut label = Some(0.0);
    for frame in 10..12 {
        label = sidebar_label_x(&ctx, &mut state, frame, Vec::new(), &mut actions);
    }
    assert_eq!(label, None, "the next press folds it back");
    state.view = View::Home;
    assert_eq!(
        sidebar_label_x(&ctx, &mut state, 12, Vec::new(), &mut actions),
        None,
        "the saved fold rules home too"
    );
}

#[test]
fn the_first_toggle_on_wide_home_folds_and_the_next_opens() {
    let ctx = egui::Context::default();
    youtfast_appearance::theme::install_fonts(&ctx);
    let mut state = State::default();
    let mut actions = Vec::new();

    assert!(
        sidebar_label_x(&ctx, &mut state, 0, Vec::new(), &mut actions).is_some(),
        "wide Home starts open"
    );
    sidebar_label_x(&ctx, &mut state, 1, toggle_press(), &mut actions);
    let action = actions.pop().expect("the `b` key emits the toggle action");
    assert!(youtfast_app::apply_sidebar_action(
        &mut state, action, 1512.0
    ));
    assert_eq!(
        sidebar_label_x(&ctx, &mut state, 2, Vec::new(), &mut actions),
        None,
        "the first press folds wide Home"
    );

    sidebar_label_x(&ctx, &mut state, 3, toggle_press(), &mut actions);
    let action = actions
        .pop()
        .expect("the second `b` emits the toggle action");
    assert!(youtfast_app::apply_sidebar_action(
        &mut state, action, 1512.0
    ));
    assert!(
        sidebar_label_x(&ctx, &mut state, 4, Vec::new(), &mut actions).is_some(),
        "the second press opens it again"
    );
}

#[test]
fn first_sidebar_toggle_opens_the_automatic_rail_in_a_narrow_window() {
    let ctx = egui::Context::default();
    youtfast_appearance::theme::install_fonts(&ctx);
    let mut state = State::default();
    let mut actions = Vec::new();

    assert_eq!(
        sidebar_label_x_at_width(&ctx, &mut state, 0, 800.0, Vec::new(), &mut actions),
        None,
        "a narrow window starts on the rail"
    );
    assert!(youtfast_app::apply_sidebar_action(
        &mut state,
        Action::ToggleSidebar,
        800.0
    ));
    assert!(
        sidebar_label_x_at_width(&ctx, &mut state, 1, 800.0, Vec::new(), &mut actions).is_some(),
        "the first toggle opens the rail even while narrow"
    );
}

#[test]
fn the_collapsed_rail_unfolds_over_the_page_after_a_short_hover() {
    let ctx = egui::Context::default();
    let mut state = State::default();
    state.settings.sidebar_collapsed = true;
    let mut actions = Vec::new();
    // One frame at `time` with the pointer at `pointer`: whether the
    // labels are drawn, and the width the sidebar shows.
    let mut frame = |time: f64, pointer: egui::Pos2| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(1512.0, 906.0),
                )),
                time: Some(time),
                events: vec![egui::Event::PointerMoved(pointer)],
                ..Default::default()
            },
            |ui| show(ui, &mut state, None, None, &mut actions),
        );
        output.textures_delta.clear();
        let labels = output.shapes.iter().any(|shape| {
            matches!(&shape.shape, egui::Shape::Text(text)
                if text.galley.text() == "Subscriptions" && text.pos.x < 240.0)
        });
        let shown: egui::Rect = ctx
            .data(|data| data.get_temp(egui::Id::unique("sidebar-hover")))
            .unwrap();
        (labels, shown.width())
    };
    let rail = egui::pos2(30.0, 400.0);
    let (_, rail_width) = frame(0.0, rail);
    assert!(!frame(0.02, rail).0, "no unfolding before the delay");
    assert!(!frame(0.04, rail).0, "no unfolding before the delay");
    frame(0.07, rail);
    let (labels, width) = frame(1.0, rail);
    assert!(labels, "the rested-on rail unfolds");
    assert!(width > rail_width * 2.0, "{width} vs rail {rail_width}");
    let away = egui::pos2(1000.0, 400.0);
    frame(1.1, away);
    let (labels, width) = frame(2.0, away);
    assert!(!labels, "leaving folds it back");
    assert_eq!(width, rail_width);
}

#[test]
fn the_rail_and_the_open_sidebar_have_the_same_rows() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    youtfast_appearance::theme::install_fonts(&ctx);
    let mut state = State::default();
    state.video_tabs.add(Video {
        title: "A tab".into(),
        ..Video::from_id("tab00000000".into())
    });
    state.library.push_subscription(youtfast_core::model::Channel {
        id: "UCchannel".into(),
        name: "A channel".into(),
        avatar: None,
    });
    let mut actions = Vec::new();
    let mut time = 0.0;
    // The sidebar's buttons once it has settled folded or open.
    let mut rows = |collapsed: bool| {
        state.settings.sidebar_collapsed = collapsed;
        let mut labels = Vec::new();
        for _ in 0..20 {
            time += 0.1;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(1512.0, 906.0),
                    )),
                    time: Some(time),
                    ..Default::default()
                },
                |ui| show(ui, &mut state, None, None, &mut actions),
            );
            output.textures_delta.clear();
            let tree = output.platform_output.accesskit_update.expect("tree");
            let sidebar: egui::Rect = ctx
                .data(|data| data.get_temp(egui::Id::unique("sidebar-hover")))
                .expect("the sidebar's rect");
            labels = tree
                .nodes
                .iter()
                .filter(|(_, node)| {
                    node.role() == egui::accesskit::Role::Button
                        && node.bounds().is_some_and(|bounds| {
                            sidebar.contains(egui::pos2(bounds.x0 as f32, bounds.y0 as f32))
                                && bounds.y0 > 60.0
                        })
                })
                .filter_map(|(_, node)| node.label().map(str::to_owned))
                .collect::<Vec<_>>();
            labels.sort();
        }
        labels
    };
    let rail = rows(true);
    let open = rows(false);
    assert!(
        ["A tab", "New tab", "A channel"]
            .iter()
            .all(|label| rail.iter().any(|row| row == label)),
        "{rail:?}"
    );
    let rows_only = |labels: &[String]| {
        labels
            .iter()
            .filter(|label| label.as_str() != "Close tab")
            .cloned()
            .collect::<Vec<_>>()
    };
    assert_eq!(rows_only(&rail), rows_only(&open));
}

#[test]
fn the_current_rows_accent_strip_touches_the_window_edge() {
    let ctx = egui::Context::default();
    youtfast_appearance::theme::install_fonts(&ctx);
    let mut state = State {
        view: View::History,
        ..Default::default()
    };
    let accent = state.palette.accent;
    let mut strips = Vec::new();
    for frame in 1..=10 {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(1512.0, 906.0),
                )),
                time: Some(f64::from(frame) / 10.0),
                ..Default::default()
            },
            |ui| show(ui, &mut state, None, None, &mut Vec::new()),
        );
        output.textures_delta.clear();
        strips = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Rect(rect) if rect.fill == accent && rect.rect.width() == 3.0 => {
                    Some(rect.rect)
                }
                _ => None,
            })
            .collect();
    }
    assert_eq!(strips.len(), 1, "{strips:?}");
    assert_eq!(strips[0].left(), 0.0);
}

#[test]
fn the_accent_strip_glides_to_the_newly_current_row() {
    let ctx = egui::Context::default();
    youtfast_appearance::theme::install_fonts(&ctx);
    let mut state = State {
        view: View::History,
        ..Default::default()
    };
    let accent = state.palette.accent;
    let mut time = 0.0;
    // Draws `frames` at 60 fps and returns the strip's centre.
    let mut run = |state: &mut State, frames: usize| {
        let mut center = None;
        for _ in 0..frames {
            time += 1.0 / 60.0;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(1512.0, 906.0),
                    )),
                    time: Some(time),
                    ..Default::default()
                },
                |ui| show(ui, state, None, None, &mut Vec::new()),
            );
            output.textures_delta.clear();
            center = output.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Rect(rect)
                    if rect.rect.width() == 3.0 && rect.fill.r() == accent.r() =>
                {
                    Some(rect.rect.center().y)
                }
                _ => None,
            });
        }
        center.expect("the strip is drawn")
    };
    let history = run(&mut state, 60);
    state.view = View::Home;
    let moving = run(&mut state, 3);
    let home = run(&mut state, 60);
    assert!(home < history, "Home is above History: {home} vs {history}");
    assert!(
        moving < history - 1.0 && moving > home + 1.0,
        "between the rows a few frames in: {home} < {moving} < {history}"
    );
}

#[test]
fn dragging_the_open_sidebar_edge_saves_its_width() {
    let ctx = egui::Context::default();
    let mut state = State::default();
    let mut actions = Vec::new();
    let mut time = 0.0;
    let mut frame = |events: Vec<egui::Event>, state: &mut State| {
        time += 0.1;
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(1512.0, 906.0),
                )),
                time: Some(time),
                events,
                ..Default::default()
            },
            |ui| show(ui, state, None, None, &mut actions),
        );
        output.textures_delta.clear();
        ctx.data(|data| data.get_temp::<egui::Rect>(egui::Id::unique("sidebar-hover")))
            .expect("the sidebar's rect")
    };
    let panel = frame(Vec::new(), &mut state);
    let edge = egui::pos2(panel.right(), 400.0);
    let to = edge + vec2(100.0, 0.0);
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    for events in [
        vec![egui::Event::PointerMoved(edge), button(edge, true)],
        vec![egui::Event::PointerMoved(edge + vec2(20.0, 0.0))],
        vec![egui::Event::PointerMoved(to)],
    ] {
        frame(events, &mut state);
    }
    let dragging = frame(Vec::new(), &mut state);
    assert!((dragging.width() - panel.width() - 100.0).abs() < 1.0);
    frame(vec![button(to, false)], &mut state);
    let saved = actions.iter().find_map(|action| match action {
        Action::SetSidebarWidth(width) => Some(f32::from(*width)),
        _ => None,
    });
    // The panel started at the style's width and was pulled 100 wider.
    let expected = state.applied_interface_style.spec().sidebar_open + 100.0;
    assert!(
        saved.is_some_and(|width| (width - expected).abs() < 1.0),
        "{saved:?} vs {expected}"
    );
}
