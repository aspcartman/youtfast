//! Video tabs, listed in the sidebar while browsing as well as watching,
//! each marked by its video's thumbnail.
use egui::{CornerRadius, CursorIcon, Rect, Sense, Stroke, pos2, vec2};

use super::*;

/// The sidebar's Tabs section, between the views and the channels: a
/// heading, one row per open video, then a row opening a new tab. A row
/// dragged to another place in the list moves its tab there.
pub(super) fn sidebar_section(
    ui: &mut egui::Ui,
    state: &State,
    fold: widgets::Fold,
    actions: &mut Vec<Action>,
) {
    if state.video_tabs.videos().next().is_none() {
        return;
    }
    let palette = &state.palette;
    let locale = state.settings.language;
    widgets::sidebar_heading(ui, palette, fold, &tr(locale, "Tabs"));
    // The rows' rects, and the row being dragged: its index, id and whether
    // it was just let go.
    let mut rows: Vec<Rect> = Vec::new();
    let mut drag: Option<(usize, String, bool)> = None;
    for (index, video) in state.video_tabs.videos().enumerate() {
        ui.push_id(&video.id, |ui| {
            let selected =
                state.view == View::Watch && state.video_tabs.active() == Some(video.id.as_str());
            let response = video_tab(ui, state, fold, video, selected, actions);
            if response.dragged() || response.drag_stopped() {
                drag = Some((index, video.id.clone(), response.drag_stopped()));
            }
            rows.push(response.rect);
        });
    }
    // The drop point is the gap between rows nearest the pointer: a line
    // marks it while dragging, and letting go there moves the tab.
    if let Some((from, id, released)) = drag
        && let Some(pointer) = ui.ctx().pointer_interact_pos()
    {
        let gap = rows.iter().filter(|row| row.center().y < pointer.y).count();
        if released {
            let to = if gap > from { gap - 1 } else { gap };
            // The tab takes the place of the one now at `to`.
            if to != from
                && let Some(target) = state.video_tabs.videos().nth(to)
            {
                actions.push(Action::MoveVideoTab {
                    id,
                    target: target.id.clone(),
                });
            }
        } else {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            if gap != from && gap != from + 1 {
                let y = if gap == 0 {
                    rows[0].top() - 1.0
                } else {
                    rows[gap - 1].bottom() + 1.0
                };
                ui.painter()
                    .hline(rows[0].x_range(), y, Stroke::new(2.0, palette.accent));
            }
        }
    }
    let label = tr(locale, "New tab");
    let mark = widgets::Mark::Icon(Icon::Plus);
    let sense = Sense::click();
    if widgets::sidebar_row(ui, palette, fold, mark, &label, None, false, 0.0, sense).clicked() {
        actions.push(Action::NewVideoTab);
    }
}

/// One tab's row: its video's thumbnail and title, with a close button at its end while
/// the sidebar is open enough to show it; a middle click closes it too.
fn video_tab(
    ui: &mut egui::Ui,
    state: &State,
    fold: widgets::Fold,
    video: &youtfast_core::model::Video,
    selected: bool,
    actions: &mut Vec<Action>,
) -> egui::Response {
    let palette = &state.palette;
    let locale = state.settings.language;
    let id = video.id.as_str();
    let display_title = state.display_title(video);
    let title = if display_title.is_empty() {
        id
    } else {
        display_title
    };
    // The close button only shows, and only takes room from the title,
    // while the row is under the pointer (or the button has the keyboard).
    let row = Rect::from_min_size(
        ui.next_widget_position(),
        vec2(ui.available_width(), fold.row_height()),
    );
    let close_id = ui.scope_id().with("close-tab");
    let hovered =
        ui.rect_contains_pointer(row) || ui.memory(|memory| memory.has_focus(close_id));
    let reveal = ui.ctx().animate_bool_with_easing(
        close_id.with("reveal"),
        hovered,
        egui::emath::easing::cubic_out,
    );
    let mark = widgets::Mark::Thumbnail(widgets::video_thumbnail(ui, state, video));
    let response = widgets::sidebar_row(
        ui,
        palette,
        fold,
        mark,
        title,
        None,
        selected,
        28.0 * fold.open * reveal,
        Sense::click_and_drag(),
    );
    let rect = response.rect;
    // It fades in with the labels too, and only answers once they show.
    let open = ((fold.open - 0.5) * 2.0).clamp(0.0, 1.0);
    let shown = open * reveal;
    let close = (open > 0.0).then(|| {
        let close_rect =
            Rect::from_center_size(
                pos2(rect.right() - widgets::SIDEBAR_INSET - 16.0, rect.center().y),
                vec2(22.0, 22.0),
            );
        let close_hint = tr(locale, "Close tab");
        let close_response = ui
            .interact(close_rect, close_id, Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(close_hint.as_ref());
        close_response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, true, close_hint.as_ref())
        });
        let close_hover = widgets::hover_fade(ui, &close_response);
        if close_hover > 0.0 {
            ui.painter().circle_filled(
                close_rect.center(),
                10.0,
                palette.surface_hover.gamma_multiply(close_hover * shown),
            );
        }
        widgets::focus_outline(ui, &close_response, CornerRadius::same(10));
        let tint = widgets::mix(palette.secondary, palette.text, close_hover);
        Icon::Close.image(tint.gamma_multiply(shown), 13.0).paint_at(
            ui,
            Rect::from_center_size(close_rect.center(), vec2(13.0, 13.0)),
        );
        close_response
    });
    let close_hovered = close.as_ref().is_some_and(egui::Response::hovered);
    if response.middle_clicked() || close.as_ref().is_some_and(egui::Response::clicked) {
        actions.push(Action::CloseVideoTab(id.to_owned()));
    } else if response.clicked() && !close_hovered {
        actions.push(Action::SelectVideoTab(id.to_owned()));
    }
    response.context_menu(|ui| {
        if ui.button(tr(locale, "Copy link").as_ref()).clicked() {
            actions.push(Action::CopyLink(video.url()));
            ui.close();
        }
        if state.video_tabs.videos().nth(1).is_some()
            && ui.button(tr(locale, "Close other tabs").as_ref()).clicked()
        {
            // Close the playing tab last to avoid starting intermediate videos.
            let mut others: Vec<_> = state.video_tabs.videos().filter(|v| v.id != id).collect();
            others.sort_by_key(|v| state.video_tabs.active() == Some(v.id.as_str()));
            actions.extend(
                others
                    .into_iter()
                    .map(|v| Action::CloseVideoTab(v.id.clone())),
            );
            ui.close();
        }
    });
    // Open, the hint names a DeArrow title's original; on the rail the
    // row's own tooltip names the tab.
    if fold.open >= 0.5
        && state.dearrow_replacement_title(video).is_some()
        && !video.title.is_empty()
    {
        response.on_hover_text(trf(
            locale,
            "Original title: {title}",
            &[("title", &video.title)],
        ))
    } else {
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The open sidebar.
    const OPEN: widgets::Fold = widgets::Fold {
        open: 1.0,
        rail: 42.0,
        edge: 0.0,
    };

    #[test]
    fn clicking_new_tab_emits_only_the_new_tab_action() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        youtfast_appearance::theme::install_fonts(&ctx);
        let mut state = State::default();
        state
            .video_tabs
            .add(youtfast_core::model::Video::from_id("first000000".into()));
        let run = |events: Vec<egui::Event>| {
            let mut actions = Vec::new();
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(400.0, 300.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| sidebar_section(ui, &state, OPEN, &mut actions),
            );
            output.textures_delta.clear();
            (output.platform_output.accesskit_update, actions)
        };
        let tree = run(Vec::new()).0.expect("accessibility tree");
        let bounds = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("New tab"))
            .and_then(|(_, node)| node.bounds())
            .expect("new tab row exposed");
        let pos = egui::pos2(
            ((bounds.x0 + bounds.x1) / 2.0) as f32,
            ((bounds.y0 + bounds.y1) / 2.0) as f32,
        );
        let mut actions = Vec::new();
        for pressed in [true, false] {
            actions.extend(
                run(vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ])
                .1,
            );
        }
        assert_eq!(actions, vec![Action::NewVideoTab]);
    }

    #[test]
    fn dragging_a_tab_below_another_moves_it_there() {
        use youtfast_core::model::Video;
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        youtfast_appearance::theme::install_fonts(&ctx);
        let mut state = State::default();
        // Added last to first: each new tab goes on top.
        for (id, title) in [
            ("third000000", "Third video"),
            ("second00000", "Second video"),
            ("first000000", "First video"),
        ] {
            state.video_tabs.add(Video {
                title: title.into(),
                ..Video::from_id(id.into())
            });
        }
        let mut time = 0.0;
        let mut run = |events: Vec<egui::Event>| {
            time += 0.05;
            let mut actions = Vec::new();
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(600.0, 400.0),
                    )),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ui| sidebar_section(ui, &state, OPEN, &mut actions),
            );
            output.textures_delta.clear();
            (output.platform_output.accesskit_update, actions)
        };
        let (tree, _) = run(Vec::new());
        let tree = tree.expect("accessibility tree");
        let center = |label: &str| {
            let bounds = tree
                .nodes
                .iter()
                .find(|(_, node)| node.label() == Some(label))
                .and_then(|(_, node)| node.bounds())
                .expect("tab row exposed");
            egui::pos2(bounds.x0 as f32 + 40.0, ((bounds.y0 + bounds.y1) / 2.0) as f32)
        };
        let (first, third) = (center("First video"), center("Third video"));
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let below_third = third + egui::vec2(0.0, 10.0);
        let mut actions = Vec::new();
        for events in [
            vec![egui::Event::PointerMoved(first), button(first, true)],
            vec![egui::Event::PointerMoved(first + egui::vec2(0.0, 20.0))],
            vec![egui::Event::PointerMoved(below_third)],
            vec![button(below_third, false)],
        ] {
            actions.extend(run(events).1);
        }
        assert_eq!(
            actions,
            vec![Action::MoveVideoTab {
                id: "first000000".into(),
                target: "third000000".into(),
            }]
        );
    }

    #[test]
    fn the_close_button_takes_room_from_the_title_only_while_hovered() {
        use youtfast_core::model::Video;
        let ctx = egui::Context::default();
        youtfast_appearance::theme::install_fonts(&ctx);
        let mut state = State::default();
        state.video_tabs.add(Video {
            // One long word, so the title is cut at a letter, not a space.
            title: format!("Along{}", "o".repeat(80)),
            ..Video::from_id("first000000".into())
        });
        let mut time = 0.0;
        // The title's drawn width after a second with the pointer at `pointer`.
        let mut title_width = |pointer: egui::Pos2| {
            let mut width = 0.0;
            for _ in 0..10 {
                time += 0.1;
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(240.0, 300.0),
                        )),
                        time: Some(time),
                        events: vec![egui::Event::PointerMoved(pointer)],
                        ..Default::default()
                    },
                    |ui| sidebar_section(ui, &state, OPEN, &mut Vec::new()),
                );
                output.textures_delta.clear();
                width = output
                    .shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        egui::Shape::Text(text) if text.galley.text().starts_with("Along") => {
                            Some(text.galley.size().x)
                        }
                        _ => None,
                    })
                    .expect("title drawn");
            }
            width
        };
        let away = title_width(egui::pos2(500.0, 500.0));
        // The tab's row sits under the Tabs heading.
        let over = title_width(egui::pos2(100.0, 60.0));
        assert!(over + 20.0 < away, "hovered {over} vs away {away}");
    }

    #[test]
    fn clicking_tab_selects_and_clicking_close_closes_without_selecting() {
        use youtfast_core::model::Video;
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        youtfast_appearance::theme::install_fonts(&ctx);
        let mut state = State::default();
        let first = Video {
            title: "First video".into(),
            ..Video::from_id("first000000".into())
        };
        let second = Video {
            title: "Second video".into(),
            ..Video::from_id("second00000".into())
        };
        state.video_tabs.open(first.clone());
        state.video_tabs.add(second);

        let run = |events: Vec<egui::Event>| {
            let mut actions = Vec::new();
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(600.0, 200.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| sidebar_section(ui, &state, OPEN, &mut actions),
            );
            output.textures_delta.clear();
            (output.platform_output.accesskit_update, actions)
        };

        let (tree, _) = run(Vec::new());
        let tree = tree.expect("accessibility tree");
        let close_bounds = tree
            .nodes
            .iter()
            .filter(|(_, node)| node.label() == Some("Close tab"))
            .filter_map(|(_, node)| node.bounds())
            .min_by(|a, b| a.x0.total_cmp(&b.x0))
            .expect("close tab button must be exposed");
        let close_pos = egui::pos2(
            ((close_bounds.x0 + close_bounds.x1) / 2.0) as f32,
            ((close_bounds.y0 + close_bounds.y1) / 2.0) as f32,
        );
        let tab_pos = egui::pos2(close_bounds.x0 as f32 - 40.0, close_pos.y);

        let click = |pos: egui::Pos2| {
            let mut emitted = Vec::new();
            for pressed in [true, false] {
                emitted.extend(
                    run(vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ])
                    .1,
                );
            }
            emitted
        };

        assert_eq!(
            click(tab_pos),
            vec![Action::SelectVideoTab(first.id.clone())]
        );
        assert_eq!(click(close_pos), vec![Action::CloseVideoTab(first.id)]);
    }
}
