//! The sidebar of views and subscribed channels.

use super::{
    AccountState, Action, CornerRadius, Cow, Frame, Icon, Margin, SidebarButton, State, Stroke,
    View, results, tr, video_tabs, widgets,
};

/// How long the pointer rests on the collapsed rail before it unfolds.
const SIDEBAR_HOVER_DELAY: f64 = 0.05;
/// The widths the open sidebar's edge can be dragged between.
const SIDEBAR_WIDTHS: std::ops::RangeInclusive<f32> = 180.0..=480.0;

/// The sidebar: the views, the video tabs, then the channels subscribed
/// to, as rows of a mark and a label. Collapsed (`b`), the same rows fold
/// to a rail of bigger marks, each named on hover; every row and heading
/// follows one fold value, so folding and unfolding animate continuously.
pub(super) fn sidebar(ui: &mut egui::Ui, state: &State, actions: &mut Vec<Action>) {
    // The watch page and narrow windows start folded to the rail; from the
    // toggle's first press the saved choice rules every page (#25).
    let automatic_rail =
        youtfast_app::sidebar_uses_automatic_rail(state, ui.ctx().content_rect().width());
    let collapsed = state.settings.sidebar_collapsed || (!state.sidebar_toggled && automatic_rail);
    let palette = &state.palette;
    let spec = state.applied_interface_style.spec();
    let ctx = ui.ctx().clone();
    // The open width: the one being dragged to, else the saved one, else
    // the style's.
    let width_id = egui::Id::unique("sidebar-width");
    let open_width = ctx
        .data(|data| data.get_temp::<f32>(width_id))
        .or(state.settings.sidebar_width.map(f32::from))
        .unwrap_or(spec.sidebar_open)
        .clamp(*SIDEBAR_WIDTHS.start(), *SIDEBAR_WIDTHS.end());
    let width = if spec.sidebar_animate {
        let collapsed_t = ui.ctx().animate_bool_with_easing(
            egui::Id::unique("sidebar-collapsed-t"),
            collapsed,
            egui::emath::easing::cubic_out,
        );
        egui::lerp(open_width..=spec.sidebar_rail, collapsed_t)
    } else if collapsed {
        spec.sidebar_rail
    } else {
        open_width
    };
    // Collapsed, the rail unfolds over the page once the pointer has rested
    // on it for SIDEBAR_HOVER_DELAY, and folds back when the pointer leaves.
    // The panel keeps reserving the rail's width, so the page (and a playing
    // video) never reflows.
    let hover_id = egui::Id::unique("sidebar-hover");
    let unfold = {
        let shown: egui::Rect = ctx
            .data(|data| data.get_temp(hover_id))
            .unwrap_or(egui::Rect::NOTHING);
        let pointer_in = ctx
            .pointer_hover_pos()
            .is_some_and(|pos| shown.contains(pos));
        let since_id = hover_id.with("since");
        if collapsed && pointer_in {
            let now = ctx.input(|input| input.time);
            let since = ctx.data_mut(|data| *data.get_temp_mut_or(since_id, now));
            let wait = SIDEBAR_HOVER_DELAY - (now - since);
            if wait > 0.0 {
                ctx.request_repaint_after_secs(wait as f32);
            }
            wait <= 0.0
        } else {
            ctx.data_mut(|data| data.remove::<f64>(since_id));
            false
        }
    };
    let unfold_t =
        ctx.animate_bool_with_easing(hover_id.with("t"), unfold, egui::emath::easing::cubic_out);
    let overlay = unfold_t > 0.0;
    let drawn = egui::lerp(width..=open_width.max(width), unfold_t);
    // How far the drawn sidebar is unfolded, which every row follows.
    let open =
        ((drawn - spec.sidebar_rail) / (open_width - spec.sidebar_rail)).clamp(0.0, 1.0);
    let inset = spec.sidebar_inset;
    let outer_frame = if inset > 0 {
        Frame::new().fill(palette.window).inner_margin(Margin {
            left: inset,
            right: 0,
            top: inset,
            bottom: inset,
        })
    } else {
        Frame::new()
            .fill(palette.panel)
            // No side margin: the rows inset their own fill, and the
            // scrollbar floats at the panel's edge.
            .inner_margin(Margin::symmetric(0, 8))
    };
    // The scroll offset the rail and the overlay share: each draws in its own
    // scroll area, and the one shown takes it over when they swap.
    let scroll_id = hover_id.with("scroll");
    let swapped = ctx.data_mut(|data| {
        let was = data.get_temp_mut_or(hover_id.with("overlay"), overlay);
        std::mem::replace(was, overlay) != overlay
    });
    let mut draw_body = |ui: &mut egui::Ui| {
        let mut draw_items = |ui: &mut egui::Ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            // The rail's content width is what the drawn sidebar's is, less
            // the width it has unfolded by.
            let fold = widgets::Fold {
                open,
                rail: ui.available_width() - (drawn - spec.sidebar_rail),
                edge: ui.ctx().content_rect().left(),
            };
            widgets::sidebar_strip(ui, palette, fold, None);
            for (index, (icon, view, label, count)) in sidebar_items(state).into_iter().enumerate()
            {
                let selected = state.view == view
                    || (view == View::Playlists && state.view == View::Playlist)
                    || (view == View::Subscriptions && state.view == View::Channel);
                if view == View::Account && index > 0 {
                    ui.add_space(12.0);
                }
                let mark = widgets::Mark::Icon(icon);
                let row = widgets::sidebar_row(
                    ui,
                    palette,
                    fold,
                    mark,
                    &label,
                    count,
                    selected,
                    0.0,
                    egui::Sense::click(),
                );
                if row.clicked() {
                    actions.push(Action::Navigate(view));
                }
            }
            video_tabs::sidebar_section(ui, state, fold, actions);
            sidebar_channels(ui, state, fold, actions);
            widgets::sidebar_strip(ui, palette, fold, Some(ui.min_rect()));
        };
        // One scroll area for the whole sidebar: views, tabs and channels.
        let mut draw_contents = |ui: &mut egui::Ui| {
            // The scrollbar floats over the rows instead of taking a gutter
            // from a column this narrow.
            ui.spacing_mut().scroll.floating_allocated_width = 0.0;
            let mut scroll = egui::ScrollArea::vertical()
                .id_salt("sidebar-scroll")
                .auto_shrink([false, false]);
            if swapped && let Some(offset) = ctx.data(|data| data.get_temp::<f32>(scroll_id)) {
                scroll = scroll.vertical_scroll_offset(offset);
            }
            let output = scroll.show(ui, |ui| draw_items(ui));
            ctx.data_mut(|data| data.insert_temp(scroll_id, output.state.clamped_offset().y));
        };
        if inset > 0 {
            let card = Frame::new()
                .fill(palette.panel)
                .stroke(Stroke::new(1.0, widgets::hairline_color(palette)))
                .corner_radius(CornerRadius::same(spec.sidebar_radius))
                .inner_margin(Margin::symmetric(0, 10))
                .show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    draw_contents(ui);
                });
            widgets::paint_specular_top(ui, palette, card.response.rect, spec.sidebar_radius);
        } else {
            draw_contents(ui);
        }
    };
    let panel_response = egui::Panel::left("sidebar")
        .exact_size(width + f32::from(inset))
        .resizable(false)
        .show_separator_line(false)
        .frame(outer_frame)
        .show(ui, |ui| {
            if !overlay {
                draw_body(ui);
            }
        });
    let panel = panel_response.response.rect;
    // Where the pointer keeps the sidebar unfolded next frame.
    let shown = if overlay {
        let size = egui::vec2(drawn + f32::from(inset), panel.height());
        // No fade-in: the overlay takes over from the panel's rows in the same
        // frame, and fading it in would blink them out for a moment.
        let area = egui::Area::new(hover_id.with("area"))
            .order(egui::Order::Middle)
            .fade_in(false)
            .fixed_pos(panel.min)
            .show(&ctx, |ui| {
                outer_frame
                    .shadow(ctx.global_style().visuals.popup_shadow)
                    .show(ui, |ui| {
                        let inner = size - outer_frame.inner_margin.sum();
                        ui.set_width(inner.x);
                        ui.set_height(inner.y);
                        draw_body(ui);
                    });
            });
        area.response.rect
    } else {
        panel
    };
    ctx.data_mut(|data| data.insert_temp(hover_id, shown));
    // The open sidebar's right edge resizes it; the width is saved when let
    // go, and the hover-unfolded rail opens to it too.
    if !collapsed {
        let edge = egui::Rect::from_x_y_ranges(
            panel.right() - 3.0..=panel.right() + 3.0,
            panel.y_range(),
        );
        let handle = ui
            .interact(edge, width_id.with("edge"), egui::Sense::drag())
            .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
        if handle.dragged() {
            ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            if let Some(pointer) = ctx.pointer_interact_pos() {
                let dragged = (pointer.x - panel.left() - f32::from(inset))
                    .clamp(*SIDEBAR_WIDTHS.start(), *SIDEBAR_WIDTHS.end());
                ctx.data_mut(|data| data.insert_temp(width_id, dragged));
            }
        }
        if handle.drag_stopped()
            && let Some(dragged) = ctx.data_mut(|data| data.remove_temp::<f32>(width_id))
        {
            actions.push(Action::SetSidebarWidth(dragged.round() as u16));
        }
    }
    if inset == 0 && spec.hairline_dividers {
        let rect = panel_response.response.rect;
        ui.painter().vline(
            rect.right() - 0.5,
            rect.top()..=rect.bottom(),
            Stroke::new(1.0, widgets::hairline_color(palette)),
        );
    }
}

/// The buttons the sidebar draws, in the order the user chose (the number
/// keys' order too): hidden ones are left out, and Liked videos needs a
/// signed-in account whatever the setting says. The stored list is already
/// sanitized (on load, by default and by `SetSidebar`).
pub(super) fn sidebar_buttons(state: &State) -> impl Iterator<Item = SidebarButton> + '_ {
    state
        .settings
        .sidebar
        .iter()
        .filter(|entry| entry.visible)
        .map(|entry| entry.button)
        .filter(|button| match button {
            SidebarButton::Liked => state.signed_in(),
            SidebarButton::Downloads => state.settings.downloads.enabled,
            _ => true,
        })
}

/// The views of [`sidebar_buttons`], for the number keys.
pub(super) fn sidebar_views(state: &State) -> Vec<View> {
    sidebar_buttons(state)
        .filter_map(|button| match button {
            SidebarButton::Home => Some(View::Home),
            SidebarButton::Subscriptions => Some(View::Subscriptions),
            SidebarButton::History => Some(View::History),
            SidebarButton::WatchLater => Some(View::WatchLater),
            SidebarButton::Downloads => Some(View::Downloads),
            SidebarButton::Liked => Some(View::Liked),
            SidebarButton::Playlists => Some(View::Playlists),
            SidebarButton::Notifications => Some(View::Notifications),
            SidebarButton::Account => Some(View::Account),
            SidebarButton::Settings => Some(View::Settings),
            SidebarButton::Unknown => None,
        })
        .collect()
}

/// The sidebar's views: icon, view, label and a count to show.
pub(super) fn sidebar_items(state: &State) -> Vec<(Icon, View, Cow<'_, str>, Option<usize>)> {
    let locale = state.settings.language;
    sidebar_buttons(state)
        .filter_map(|button| {
            let item = |icon, view, label: &'static str, count| {
                Some((icon, view, tr(locale, label), count))
            };
            match button {
                SidebarButton::Home => item(Icon::Home, View::Home, "Home", None),
                SidebarButton::Subscriptions => item(
                    Icon::Subscriptions,
                    View::Subscriptions,
                    "Subscriptions",
                    None,
                ),
                SidebarButton::History => item(Icon::History, View::History, "History", None),
                SidebarButton::WatchLater => {
                    item(Icon::Clock, View::WatchLater, "Watch later", None)
                }
                SidebarButton::Downloads => {
                    let active = state.active_downloads_count();
                    let badge = (active > 0).then_some(active);
                    item(Icon::Download, View::Downloads, "Downloads", badge)
                }
                SidebarButton::Liked => item(Icon::ThumbsUp, View::Liked, "Liked videos", None),
                SidebarButton::Playlists => {
                    item(Icon::Playlists, View::Playlists, "Playlists", None)
                }
                SidebarButton::Notifications => item(
                    Icon::Bell,
                    View::Notifications,
                    "Notifications",
                    Some(state.alerts.len()),
                ),
                SidebarButton::Account => {
                    let name = state.active_account().map_or_else(
                        || match &state.account {
                            AccountState::SigningIn => tr(locale, "Signing in"),
                            _ => tr(locale, "Sign in"),
                        },
                        |account| Cow::Borrowed(account.name.as_str()),
                    );
                    Some((Icon::User, View::Account, name, None))
                }
                SidebarButton::Settings => {
                    let update_badge = matches!(
                        state.update,
                        youtfast_desktop::updater::UpdateState::Available(_)
                    )
                    .then_some(1);
                    item(Icon::Settings, View::Settings, "Settings", update_badge)
                }
                SidebarButton::Unknown => None,
            }
        })
        .collect()
}

/// YouTube's sidebar lists the channels subscribed to under the views:
/// the account's when signed in and loaded, this device's otherwise.
pub(super) fn sidebar_channels(
    ui: &mut egui::Ui,
    state: &State,
    fold: widgets::Fold,
    actions: &mut Vec<Action>,
) {
    let locale = state.settings.language;

    let channels = match state.account_subscriptions.items() {
        channels if state.signed_in() && !channels.is_empty() => channels,
        _ => state.library.subscriptions(),
    };
    if channels.is_empty() {
        return;
    }
    let open = match &state.page {
        Some(youtfast_app::Page::Channel(channel)) if state.view == View::Channel => {
            Some(channel.id.as_str())
        }
        _ => None,
    };
    widgets::sidebar_heading(ui, &state.palette, fold, &tr(locale, "Subscriptions"));
    // Rows outside the sidebar's scroll viewport are skipped.
    results::virtual_rows(ui, fold.row_height(), channels.len(), None, |ui, index| {
        let channel = &channels[index];
        let selected = open == Some(channel.id.as_str());
        let mark = widgets::Mark::Avatar(channel.avatar.as_deref(), &channel.name);
        let response = widgets::sidebar_row(
            ui,
            &state.palette,
            fold,
            mark,
            &channel.name,
            None,
            selected,
            0.0,
            egui::Sense::click(),
        );
        if response.clicked() {
            actions.push(Action::OpenChannel(channel.clone()));
        }
    });
}
