//! Video tabs, listed in the sidebar while browsing as well as watching.
use egui::{CornerRadius, CursorIcon, Rect, Sense, Stroke, pos2, vec2};

use super::*;

/// The sidebar's Tabs section, between the views and the channels: a
/// heading with the new-tab button, then one row per open video. Collapsed,
/// the rail shows a play icon per tab (named on hover) and the plus. Open,
/// a row dragged to another place in the list moves its tab there.
pub(super) fn sidebar_section(
    ui: &mut egui::Ui,
    state: &State,
    collapsed: bool,
    actions: &mut Vec<Action>,
) {
    if state.video_tabs.videos().next().is_none() {
        return;
    }
    let palette = &state.palette;
    let locale = state.settings.language;
    ui.add_space(16.0);
    if !collapsed {
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            ui.label(
                egui::RichText::new(tr(locale, "Tabs").as_ref())
                    .font(theme::semibold(14.0))
                    .color(palette.secondary),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                new_tab_button(ui, locale, actions);
            });
        });
        ui.add_space(4.0);
    }
    // The open rows' rects, and the row being dragged: its index, id and
    // whether it was just let go.
    let mut rows: Vec<Rect> = Vec::new();
    let mut drag: Option<(usize, String, bool)> = None;
    for (index, video) in state.video_tabs.videos().enumerate() {
        ui.push_id(&video.id, |ui| {
            let selected =
                state.view == View::Watch && state.video_tabs.active() == Some(video.id.as_str());
            if collapsed {
                let response = widgets::nav_item(
                    ui,
                    palette,
                    Icon::Play,
                    state.display_title(video),
                    None,
                    selected,
                    true,
                );
                if response.middle_clicked() {
                    actions.push(Action::CloseVideoTab(video.id.clone()));
                } else if response.clicked() {
                    actions.push(Action::SelectVideoTab(video.id.clone()));
                }
            } else {
                let response = video_tab(ui, state, video, selected, actions);
                if response.dragged() || response.drag_stopped() {
                    drag = Some((index, video.id.clone(), response.drag_stopped()));
                }
                rows.push(response.rect);
            }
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
            if to != from {
                actions.push(Action::MoveVideoTab(id, to));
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
    if collapsed {
        let label = tr(locale, "New tab");
        if widgets::nav_item(ui, palette, Icon::Plus, &label, None, false, true).clicked() {
            actions.push(Action::NewVideoTab);
        }
    }
}

fn video_tab(
    ui: &mut egui::Ui,
    state: &State,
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
    let hover = if state.dearrow_replacement_title(video).is_some() && !video.title.is_empty() {
        trf(
            locale,
            "Original title: {title}",
            &[("title", video.title.clone())],
        )
    } else {
        title.to_owned()
    };
    let spec = state.applied_interface_style.spec();
    // A full-width sidebar row, as tall as a channel row.
    let tab_size = vec2(ui.available_width(), 36.0);
    let (rect, response) = ui.allocate_exact_size(tab_size, Sense::click_and_drag());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, true, selected, title)
    });
    let close_rect =
        Rect::from_center_size(pos2(rect.right() - 16.0, rect.center().y), vec2(22.0, 22.0));
    let close_hint = tr(locale, "Close tab");
    let close_response = ui
        .interact(close_rect, ui.scope_id().with("close-tab"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(close_hint.as_ref());
    close_response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, true, close_hint.as_ref())
    });
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let hovered = response.hovered() || close_response.hovered();
    let hover_t = ui.ctx().animate_bool_with_easing(
        response.id.with("tab-hover"),
        hovered,
        egui::emath::easing::cubic_out,
    );
    let selected_t = ui.ctx().animate_bool_with_easing(
        response.id.with("tab-selected"),
        selected,
        egui::emath::easing::cubic_out,
    );
    let radius = CornerRadius::same(spec.ctrl_radius.max(RADIUS));
    let base_fill = if spec.hairline_dividers {
        egui::Color32::TRANSPARENT
    } else {
        palette.surface.gamma_multiply(0.55)
    };
    let hover_fill = widgets::mix(base_fill, palette.surface_hover, hover_t);
    let active_fill = if spec.hairline_dividers {
        palette.surface
    } else {
        palette.surface_active
    };
    let fill = widgets::mix(hover_fill, active_fill, selected_t * 0.92);
    let painter = ui.painter();
    if fill.a() > 0 {
        painter.rect_filled(rect, radius, fill);
    }
    if selected_t > 0.01 {
        let stroke_color = if spec.hairline_dividers {
            widgets::hairline_color(palette)
        } else {
            palette.outline
        };
        painter.rect_stroke(
            rect,
            radius,
            Stroke::new(1.0, stroke_color.gamma_multiply(selected_t)),
            egui::StrokeKind::Inside,
        );
        if spec.hairline_dividers {
            painter.circle_filled(
                pos2(rect.left() + 10.0, rect.center().y),
                3.0 * selected_t,
                palette.accent.gamma_multiply(selected_t),
            );
        } else {
            let indicator = Rect::from_center_size(
                pos2(rect.left() + 8.0, rect.center().y),
                vec2(3.0, 14.0 * selected_t),
            );
            painter.rect_filled(
                indicator,
                CornerRadius::same(2),
                palette.accent.gamma_multiply(selected_t),
            );
        }
    }
    widgets::focus_outline(ui, &response, radius);

    let text_left = rect.left() + if selected_t > 0.01 { 16.0 } else { 12.0 };
    let text_color = widgets::mix(palette.secondary, palette.text, hover_t.max(selected_t));
    let font = if selected {
        theme::semibold(13.0)
    } else {
        theme::medium(13.0)
    };
    let mut job = egui::text::LayoutJob::default();
    job.append(title, 0.0, egui::TextFormat::simple(font, text_color));
    job.wrap.max_width = (close_rect.left() - text_left - 6.0).max(10.0);
    job.wrap.max_rows = 1;
    job.wrap.overflow_character = Some('…');
    let galley = painter.layout_job(job);
    painter.galley(
        pos2(text_left, rect.center().y - galley.size().y / 2.0),
        galley,
        text_color,
    );

    let close_hover = widgets::hover_fade(ui, &close_response);
    if close_hover > 0.0 {
        painter.circle_filled(
            close_rect.center(),
            10.0,
            palette.surface_hover.gamma_multiply(close_hover),
        );
    }
    widgets::focus_outline(ui, &close_response, CornerRadius::same(10));
    let close_tint = widgets::mix(palette.secondary, palette.text, close_hover);
    Icon::Close.image(close_tint, 13.0).paint_at(
        ui,
        Rect::from_center_size(close_rect.center(), vec2(13.0, 13.0)),
    );

    let closed = response.middle_clicked() || close_response.clicked();
    if closed {
        actions.push(Action::CloseVideoTab(id.to_owned()));
    } else if response.clicked() && !close_response.hovered() {
        actions.push(Action::SelectVideoTab(id.to_owned()));
    }
    response.on_hover_text(hover)
}

fn new_tab_button(
    ui: &mut egui::Ui,
    language: youtfast_i18n::Locale,
    actions: &mut Vec<Action>,
) -> egui::Response {
    let response = widgets::icon_button(ui, Icon::Plus, 15.0, tr(language, "New tab").as_ref());
    if response.clicked() {
        actions.push(Action::NewVideoTab);
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clicking_plus_emits_only_the_new_tab_action() {
        let ctx = egui::Context::default();
        let run = |events: Vec<egui::Event>| {
            let mut actions = Vec::new();
            let mut rect = egui::Rect::NOTHING;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(400.0, 100.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    rect = new_tab_button(ui, youtfast_i18n::Locale::default(), &mut actions).rect;
                },
            );
            output.textures_delta.clear();
            (rect, actions)
        };
        let (rect, _) = run(Vec::new());
        let pos = rect.center();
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
        for (id, title) in [
            ("first000000", "First video"),
            ("second00000", "Second video"),
            ("third000000", "Third video"),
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
                |ui| sidebar_section(ui, &state, false, &mut actions),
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
            vec![Action::MoveVideoTab("first000000".into(), 2)]
        );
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
                |ui| sidebar_section(ui, &state, false, &mut actions),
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
