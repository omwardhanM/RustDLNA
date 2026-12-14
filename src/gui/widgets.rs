use crate::gui::theme::Palette;
use eframe::egui::viewport::ResizeDirection;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontId, Margin, PointerButton, Pos2, Rect,
    Response, Sense, Shape, Stroke, StrokeKind, Vec2, ViewportCommand,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppTab {
    Library,
    Settings,
    Activity,
    About,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BadgeTone {
    Success,
    Info,
    Neutral,
    Error,
}

/// Paints CipherUI's subtle 20px micro-dot grid onto the canvas background.
pub fn paint_dot_grid(painter: &egui::Painter, rect: Rect, p: &Palette) {
    let spacing = 20.0;
    let mut start_x = (rect.min.x / spacing).floor() * spacing + 10.0;
    if start_x < rect.min.x {
        start_x += spacing;
    }
    let mut start_y = (rect.min.y / spacing).floor() * spacing + 10.0;
    if start_y < rect.min.y {
        start_y += spacing;
    }
    let mut y = start_y;
    while y <= rect.max.y {
        let mut x = start_x;
        while x <= rect.max.x {
            painter.circle_filled(Pos2::new(x, y), 0.9, p.grid_dot);
            x += spacing;
        }
        y += spacing;
    }
}

/// Elevated surface card with 8px corners, 1px hairline border, top highlight, and 2px bottom rim.
pub fn surface_card<R>(
    ui: &mut egui::Ui,
    p: &Palette,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    let frame = egui::Frame::NONE
        .fill(p.bg_surface)
        .corner_radius(CornerRadius::same(8))
        .stroke(Stroke::new(1.0, p.border_default))
        .inner_margin(Margin::symmetric(14, 12));

    let resp = frame.show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        add_contents(ui)
    });
    paint_bevel_edges(
        ui.painter(),
        resp.response.rect,
        6.0,
        p.border_top_highlight,
        p.border_bottom_rim,
    );
    resp
}

/// Recessed milled well (used for the Activity Log console).
pub fn inset_panel<R>(
    ui: &mut egui::Ui,
    p: &Palette,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    let frame = egui::Frame::NONE
        .fill(p.bg_inset)
        .corner_radius(CornerRadius::same(6))
        .stroke(Stroke::new(1.0, p.border_strong))
        .inner_margin(Margin::symmetric(12, 10));

    let resp = frame.show(ui, add_contents);
    paint_inset_edges(
        ui.painter(),
        resp.response.rect,
        4.0,
        p.border_inset_top,
        p.border_inset_bottom,
    );
    resp
}

#[derive(Clone, Copy)]
enum ButtonStyle {
    Primary,
    Secondary,
    Success,
}

pub fn primary_button(ui: &mut egui::Ui, p: &Palette, text: &str) -> Response {
    chiseled_button(ui, p, text, ButtonStyle::Primary, false)
}

pub fn secondary_button(ui: &mut egui::Ui, p: &Palette, text: &str) -> Response {
    chiseled_button(ui, p, text, ButtonStyle::Secondary, false)
}

pub fn small_secondary_button(ui: &mut egui::Ui, p: &Palette, text: &str) -> Response {
    chiseled_button(ui, p, text, ButtonStyle::Secondary, true)
}

pub fn success_button(ui: &mut egui::Ui, p: &Palette, text: &str) -> Response {
    chiseled_button(ui, p, text, ButtonStyle::Success, false)
}

pub fn small_success_button(ui: &mut egui::Ui, p: &Palette, text: &str) -> Response {
    chiseled_button(ui, p, text, ButtonStyle::Success, true)
}

fn chiseled_button(
    ui: &mut egui::Ui,
    p: &Palette,
    text: &str,
    style: ButtonStyle,
    compact: bool,
) -> Response {
    let font = FontId::proportional(if compact { 12.5 } else { 13.5 });
    let pad_x = if compact { 9.0 } else { 13.0 };
    let height = if compact { 24.0 } else { 30.0 };

    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), font.clone(), Color32::WHITE);
    let desired = Vec2::new(galley.size().x + pad_x * 2.0, height);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());

    let pressed = resp.is_pointer_button_down_on();
    let hovered = resp.hovered();

    let (fill, border, top_hi, bot_rim, fg) = match style {
        ButtonStyle::Primary => {
            let fill = if pressed {
                p.accent_primary_pressed
            } else if hovered {
                p.accent_primary_hover
            } else {
                p.accent_primary
            };
            (
                fill,
                fill,
                p.accent_primary_top,
                p.accent_primary_rim,
                Color32::WHITE,
            )
        }
        ButtonStyle::Success => (
            p.accent_success_glow,
            p.accent_success_border,
            p.border_top_highlight,
            p.accent_success_border,
            p.accent_success,
        ),
        ButtonStyle::Secondary => {
            let fill = if pressed {
                p.bg_surface_active
            } else if hovered {
                p.bg_surface_hover
            } else {
                p.bg_surface
            };
            let border = if hovered {
                p.border_strong
            } else {
                p.border_default
            };
            (
                fill,
                border,
                p.border_top_highlight,
                p.border_bottom_rim,
                p.text_primary,
            )
        }
    };

    let draw_rect = if pressed {
        rect.translate(Vec2::new(0.0, 1.0))
    } else {
        rect
    };

    let painter = ui.painter();
    painter.rect(
        draw_rect,
        CornerRadius::same(4),
        fill,
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );

    if !pressed {
        paint_bevel_edges(painter, draw_rect, 3.0, top_hi, bot_rim);
    }

    painter.text(draw_rect.center(), Align2::CENTER_CENTER, text, font, fg);

    resp
}

/// Milled recessed segmented tab bar (`Library`, `Settings`, `Activity`, `About`).
pub fn segmented_tabs(ui: &mut egui::Ui, p: &Palette, current: &mut AppTab, active_streams: usize) {
    let activity_label = if active_streams > 0 {
        format!("Activity ({active_streams})")
    } else {
        "Activity".to_string()
    };

    let tabs = [
        (AppTab::Library, "Library"),
        (AppTab::Settings, "Settings"),
        (AppTab::Activity, activity_label.as_str()),
        (AppTab::About, "About"),
    ];

    let frame = egui::Frame::NONE
        .fill(p.bg_inset)
        .corner_radius(CornerRadius::same(8))
        .stroke(Stroke::new(1.0, p.border_strong))
        .inner_margin(Margin::same(4));

    let inner = frame.show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (tab, label) in tabs {
                let selected = *current == tab;
                let font = FontId::proportional(13.5);
                let text_color = if selected {
                    p.text_primary
                } else {
                    p.text_muted
                };
                let galley =
                    ui.painter()
                        .layout_no_wrap(label.to_string(), font.clone(), text_color);
                let desired = Vec2::new(galley.size().x + 24.0, 28.0);
                let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());

                if selected {
                    ui.painter().rect(
                        rect,
                        CornerRadius::same(4),
                        p.bg_surface,
                        Stroke::new(1.0, p.border_default),
                        StrokeKind::Inside,
                    );
                    paint_bevel_edges(
                        ui.painter(),
                        rect,
                        3.0,
                        p.border_top_highlight,
                        p.border_bottom_rim,
                    );
                } else if resp.hovered() {
                    ui.painter()
                        .rect_filled(rect, CornerRadius::same(4), p.bg_surface_hover);
                }

                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    label,
                    font,
                    if resp.hovered() && !selected {
                        p.text_primary
                    } else {
                        text_color
                    },
                );

                if resp.clicked() {
                    *current = tab;
                }
            }
        });
    });

    paint_inset_edges(
        ui.painter(),
        inner.response.rect,
        6.0,
        p.border_inset_top,
        p.border_inset_bottom,
    );
}

#[derive(Debug, Clone, Copy)]
enum WindowButtonKind {
    Minimize,
    Maximize { is_maximized: bool },
    Close,
}

/// Custom CipherUI-styled borderless window title bar with drag, double-click maximize,
/// and chiseled Minimize / Maximize / Close buttons.
pub fn window_titlebar(ui: &mut egui::Ui, p: &Palette, top_corner_radius: u8) {
    let ctx = ui.ctx().clone();
    let is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));

    egui::Panel::top("custom_titlebar")
        .exact_size(34.0)
        .frame(
            egui::Frame::NONE
                .fill(p.bg_subtle)
                .corner_radius(CornerRadius {
                    nw: top_corner_radius,
                    ne: top_corner_radius,
                    sw: 0,
                    se: 0,
                })
                .inner_margin(Margin::symmetric(12, 5)),
        )
        .show_separator_line(false)
        .show(ui, |ui| {
            let full_rect = ui.max_rect();
            // Bottom hairline divider
            ui.painter().line_segment(
                [
                    Pos2::new(full_rect.min.x - 12.0, full_rect.max.y + 5.0),
                    Pos2::new(full_rect.max.x + 12.0, full_rect.max.y + 5.0),
                ],
                Stroke::new(1.0, p.border_default),
            );

            ui.horizontal_centered(|ui| {
                // App emblem + title
                let (emblem_rect, _) =
                    ui.allocate_exact_size(Vec2::new(10.0, 10.0), Sense::hover());
                ui.painter()
                    .rect_filled(emblem_rect, CornerRadius::same(2), p.accent_primary);
                ui.label(
                    egui::RichText::new("RustDLNA")
                        .size(13.0)
                        .strong()
                        .color(p.text_primary),
                );

                // Reserve space on the right for 3 buttons (26px * 3 + gaps)
                let controls_w = 26.0 * 3.0 + 14.0;
                let drag_w = (ui.available_width() - controls_w).max(20.0);
                let (_, drag_resp) =
                    ui.allocate_exact_size(Vec2::new(drag_w, 24.0), Sense::click_and_drag());

                if drag_resp.drag_started_by(PointerButton::Primary) {
                    ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                }
                if drag_resp.double_clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_maximized));
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if window_control_btn(ui, p, WindowButtonKind::Close)
                        .on_hover_text("Close")
                        .clicked()
                    {
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                    if window_control_btn(ui, p, WindowButtonKind::Maximize { is_maximized })
                        .on_hover_text(if is_maximized { "Restore" } else { "Maximize" })
                        .clicked()
                    {
                        ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_maximized));
                    }
                    if window_control_btn(ui, p, WindowButtonKind::Minimize)
                        .on_hover_text("Minimize")
                        .clicked()
                    {
                        ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                    }
                });
            });
        });
}

fn window_control_btn(ui: &mut egui::Ui, p: &Palette, kind: WindowButtonKind) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(26.0, 24.0), Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let is_close = matches!(kind, WindowButtonKind::Close);

    let (fill, border, icon_color) = if is_close && (hovered || pressed) {
        (p.accent_error_glow, p.accent_error, p.accent_error)
    } else if pressed {
        (p.bg_surface_active, p.border_strong, p.text_primary)
    } else if hovered {
        (p.bg_surface_hover, p.border_strong, p.text_primary)
    } else {
        (p.bg_surface, p.border_default, p.text_muted)
    };

    let draw_rect = if pressed {
        rect.translate(Vec2::new(0.0, 1.0))
    } else {
        rect
    };

    let painter = ui.painter();
    painter.rect(
        draw_rect,
        CornerRadius::same(4),
        fill,
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    if !pressed && !(is_close && hovered) {
        paint_bevel_edges(
            painter,
            draw_rect,
            3.0,
            p.border_top_highlight,
            p.border_bottom_rim,
        );
    }

    let c = draw_rect.center();
    let stroke = Stroke::new(1.5, icon_color);
    match kind {
        WindowButtonKind::Minimize => {
            painter.line_segment(
                [
                    Pos2::new(c.x - 4.5, c.y + 3.0),
                    Pos2::new(c.x + 4.5, c.y + 3.0),
                ],
                stroke,
            );
        }
        WindowButtonKind::Maximize { is_maximized } => {
            if is_maximized {
                let back =
                    Rect::from_center_size(Pos2::new(c.x + 1.5, c.y - 1.5), Vec2::splat(7.0));
                let front =
                    Rect::from_center_size(Pos2::new(c.x - 1.0, c.y + 1.0), Vec2::splat(7.0));
                painter.rect_stroke(back, CornerRadius::ZERO, stroke, StrokeKind::Inside);
                painter.rect(front, CornerRadius::ZERO, fill, stroke, StrokeKind::Inside);
            } else {
                let box_rect = Rect::from_center_size(c, Vec2::splat(9.0));
                painter.rect_stroke(box_rect, CornerRadius::ZERO, stroke, StrokeKind::Inside);
            }
        }
        WindowButtonKind::Close => {
            painter.line_segment(
                [
                    Pos2::new(c.x - 4.0, c.y - 4.0),
                    Pos2::new(c.x + 4.0, c.y + 4.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + 4.0, c.y - 4.0),
                    Pos2::new(c.x - 4.0, c.y + 4.0),
                ],
                stroke,
            );
        }
    }

    resp
}

/// Enables edge/corner window resizing on frameless (`with_decorations(false)`) windows.
pub fn handle_borderless_resize(ctx: &egui::Context) {
    if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
        return;
    }
    let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else {
        return;
    };
    let rect = ctx.content_rect();
    let edge = 5.0;

    let left = (pos.x - rect.min.x).abs() <= edge;
    let right = (rect.max.x - pos.x).abs() <= edge;
    let top = (pos.y - rect.min.y).abs() <= edge;
    let bottom = (rect.max.y - pos.y).abs() <= edge;

    let dir = match (left, right, top, bottom) {
        (true, false, true, false) => Some((ResizeDirection::NorthWest, CursorIcon::ResizeNwSe)),
        (false, true, true, false) => Some((ResizeDirection::NorthEast, CursorIcon::ResizeNeSw)),
        (true, false, false, true) => Some((ResizeDirection::SouthWest, CursorIcon::ResizeNeSw)),
        (false, true, false, true) => Some((ResizeDirection::SouthEast, CursorIcon::ResizeNwSe)),
        (true, false, false, false) => Some((ResizeDirection::West, CursorIcon::ResizeHorizontal)),
        (false, true, false, false) => Some((ResizeDirection::East, CursorIcon::ResizeHorizontal)),
        (false, false, true, false) => Some((ResizeDirection::North, CursorIcon::ResizeVertical)),
        (false, false, false, true) => Some((ResizeDirection::South, CursorIcon::ResizeVertical)),
        _ => None,
    };

    if let Some((resize_dir, cursor)) = dir {
        ctx.set_cursor_icon(cursor);
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(resize_dir));
        }
    }
}

pub fn status_badge(ui: &mut egui::Ui, p: &Palette, tone: BadgeTone, label: &str, dot: bool) {
    let font = FontId::monospace(11.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), p.text_primary);
    let dot_space = if dot { 12.0 } else { 0.0 };
    let desired = Vec2::new(galley.size().x + 14.0 + dot_space, 20.0);
    let (rect, _) = ui.allocate_exact_size(desired, Sense::hover());

    let (fill, border, fg) = match tone {
        BadgeTone::Success => (
            p.accent_success_glow,
            p.accent_success_border,
            p.accent_success,
        ),
        BadgeTone::Info => (p.accent_info_glow, p.accent_info_border, p.accent_info),
        BadgeTone::Error => (p.accent_error_glow, p.accent_error, p.accent_error),
        BadgeTone::Neutral => (p.bg_surface, p.border_default, p.text_muted),
    };

    ui.painter().rect(
        rect,
        CornerRadius::same(2),
        fill,
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );

    let mut text_x = rect.min.x + 8.0;
    if dot {
        ui.painter()
            .circle_filled(Pos2::new(rect.min.x + 10.0, rect.center().y), 3.0, fg);
        text_x += 10.0;
    }

    ui.painter().text(
        Pos2::new(text_x, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        fg,
    );
}

pub fn static_tag(ui: &mut egui::Ui, p: &Palette, label: &str) {
    let font = FontId::monospace(11.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), p.text_secondary);
    let desired = Vec2::new(galley.size().x + 12.0, 20.0);
    let (rect, _) = ui.allocate_exact_size(desired, Sense::hover());

    ui.painter().rect(
        rect,
        CornerRadius::same(2),
        p.bg_inset,
        Stroke::new(1.0, p.border_strong),
        StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        font,
        p.text_secondary,
    );
}

/// Recessed 38x20px pill switch with raised 14px knob.
pub fn toggle_switch(
    ui: &mut egui::Ui,
    p: &Palette,
    checked: &mut bool,
    enabled: bool,
    label: &str,
) -> Response {
    ui.horizontal(|ui| {
        let track_size = Vec2::new(38.0, 20.0);
        let sense = if enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, resp) = ui.allocate_exact_size(track_size, sense);
        let mut toggled = false;

        if enabled && resp.clicked() {
            *checked = !*checked;
            toggled = true;
        }

        let (track_fill, track_border, knob_fill, knob_border) = if !enabled {
            (p.bg_inset, p.border_default, p.bg_subtle, p.border_default)
        } else if *checked {
            (
                p.accent_primary_glow,
                p.accent_primary,
                p.accent_primary,
                p.accent_primary_rim,
            )
        } else {
            (p.bg_inset, p.border_strong, p.bg_surface, p.border_default)
        };

        ui.painter().rect(
            rect,
            CornerRadius::same(10),
            track_fill,
            Stroke::new(1.0, track_border),
            StrokeKind::Inside,
        );

        let knob_x = if *checked {
            rect.max.x - 10.0
        } else {
            rect.min.x + 10.0
        };
        let knob_center = Pos2::new(knob_x, rect.center().y);
        ui.painter()
            .circle(knob_center, 7.0, knob_fill, Stroke::new(1.0, knob_border));

        let label_color = if enabled {
            p.text_primary
        } else {
            p.text_muted
        };
        let label_resp =
            ui.add(egui::Label::new(egui::RichText::new(label).color(label_color)).sense(sense));
        if enabled && label_resp.clicked() {
            *checked = !*checked;
            toggled = true;
        }

        let mut combined = resp.union(label_resp);
        if toggled {
            combined.mark_changed();
        }
        combined
    })
    .inner
}

pub fn dashed_rect(painter: &egui::Painter, rect: Rect, stroke: Stroke) {
    let tl = rect.left_top();
    let tr = rect.right_top();
    let br = rect.right_bottom();
    let bl = rect.left_bottom();
    let shapes = Shape::dashed_line(&[tl, tr, br, bl, tl], stroke, 6.0, 4.0);
    painter.extend(shapes);
}

fn paint_bevel_edges(
    painter: &egui::Painter,
    rect: Rect,
    inset: f32,
    top_color: Color32,
    bottom_color: Color32,
) {
    if rect.width() <= inset * 2.0 {
        return;
    }
    painter.line_segment(
        [
            Pos2::new(rect.min.x + inset, rect.min.y + 1.5),
            Pos2::new(rect.max.x - inset, rect.min.y + 1.5),
        ],
        Stroke::new(1.0, top_color),
    );
    painter.line_segment(
        [
            Pos2::new(rect.min.x + inset, rect.max.y - 0.5),
            Pos2::new(rect.max.x - inset, rect.max.y - 0.5),
        ],
        Stroke::new(1.5, bottom_color),
    );
}

fn paint_inset_edges(
    painter: &egui::Painter,
    rect: Rect,
    inset: f32,
    top_shadow: Color32,
    bottom_highlight: Color32,
) {
    if rect.width() <= inset * 2.0 {
        return;
    }
    painter.line_segment(
        [
            Pos2::new(rect.min.x + inset, rect.min.y + 1.5),
            Pos2::new(rect.max.x - inset, rect.min.y + 1.5),
        ],
        Stroke::new(1.0, top_shadow),
    );
    painter.line_segment(
        [
            Pos2::new(rect.min.x + inset, rect.max.y - 1.5),
            Pos2::new(rect.max.x - inset, rect.max.y - 1.5),
        ],
        Stroke::new(1.0, bottom_highlight),
    );
}

#[cfg(test)]
mod tests {
    use super::toggle_switch;
    use crate::gui::theme::Palette;
    use eframe::egui;

    #[test]
    fn toggle_switch_marks_changed_on_click() {
        let ctx = egui::Context::default();
        let palette = Palette::paper();
        let mut checked = false;
        let mut switch_center = egui::Pos2::ZERO;

        // Pass 1: measure layout rectangle
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let resp = toggle_switch(ui, &palette, &mut checked, true, "Test toggle");
                switch_center = resp.rect.center();
                assert!(!resp.changed());
            });
        });
        out.textures_delta.clear();

        // Pass 2: press at switch center
        let press = egui::RawInput {
            events: vec![
                egui::Event::PointerMoved(switch_center),
                egui::Event::PointerButton {
                    pos: switch_center,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        };
        let mut out = ctx.run_ui(press, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let resp = toggle_switch(ui, &palette, &mut checked, true, "Test toggle");
                assert!(!resp.changed());
            });
        });
        out.textures_delta.clear();

        // Pass 3: release triggers click -> toggles value and marks changed()
        let release = egui::RawInput {
            events: vec![egui::Event::PointerButton {
                pos: switch_center,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        let mut was_changed = false;
        let mut out = ctx.run_ui(release, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let resp = toggle_switch(ui, &palette, &mut checked, true, "Test toggle");
                was_changed = resp.changed();
            });
        });
        out.textures_delta.clear();

        assert!(checked);
        assert!(was_changed);
    }
}
