use eframe::egui::{self, Color32, CornerRadius, FontId, Stroke, TextStyle};

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub dark_mode: bool,

    // Surfaces
    pub bg_app: Color32,
    pub bg_subtle: Color32,
    pub bg_surface: Color32,
    pub bg_surface_hover: Color32,
    pub bg_surface_active: Color32,
    pub bg_inset: Color32,

    // Hairline borders & physical 3D chiseled bevels
    pub border_default: Color32,
    pub border_strong: Color32,
    pub border_top_highlight: Color32,
    pub border_bottom_rim: Color32,
    pub border_inset_top: Color32,
    pub border_inset_bottom: Color32,

    // Typography
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,

    // Signal accents
    pub accent_primary: Color32,
    pub accent_primary_hover: Color32,
    pub accent_primary_pressed: Color32,
    pub accent_primary_top: Color32,
    pub accent_primary_rim: Color32,
    pub accent_primary_glow: Color32,

    pub accent_success: Color32,
    pub accent_success_glow: Color32,
    pub accent_success_border: Color32,

    pub accent_info: Color32,
    pub accent_info_glow: Color32,
    pub accent_info_border: Color32,

    pub accent_error: Color32,
    pub accent_error_glow: Color32,

    // Micro-dot canvas grid
    pub grid_dot: Color32,
}

impl Palette {
    pub fn from_dark_mode(dark_mode: bool) -> Self {
        if dark_mode {
            Self::obsidian()
        } else {
            Self::paper()
        }
    }

    pub fn obsidian() -> Self {
        Self {
            dark_mode: true,
            bg_app: Color32::from_rgb(0x0d, 0x0f, 0x13),
            bg_subtle: Color32::from_rgb(0x13, 0x17, 0x1e),
            bg_surface: Color32::from_rgb(0x17, 0x1b, 0x23),
            bg_surface_hover: Color32::from_rgb(0x1e, 0x23, 0x2e),
            bg_surface_active: Color32::from_rgb(0x25, 0x2b, 0x38),
            bg_inset: Color32::from_rgb(0x0a, 0x0c, 0x10),

            border_default: Color32::from_rgba_unmultiplied(255, 255, 255, 28),
            border_strong: Color32::from_rgba_unmultiplied(255, 255, 255, 46),
            border_top_highlight: Color32::from_rgba_unmultiplied(255, 255, 255, 42),
            border_bottom_rim: Color32::from_rgba_unmultiplied(0, 0, 0, 175),
            border_inset_top: Color32::from_rgba_unmultiplied(0, 0, 0, 190),
            border_inset_bottom: Color32::from_rgba_unmultiplied(255, 255, 255, 20),

            text_primary: Color32::from_rgb(0xf9, 0xfa, 0xfb),
            text_secondary: Color32::from_rgb(0xe5, 0xe7, 0xeb),
            text_muted: Color32::from_rgb(0x9c, 0xa3, 0xaf),

            accent_primary: Color32::from_rgb(0xff, 0x5e, 0x1f),
            accent_primary_hover: Color32::from_rgb(0xff, 0x70, 0x38),
            accent_primary_pressed: Color32::from_rgb(0xd6, 0x3c, 0x01),
            accent_primary_top: Color32::from_rgb(0xff, 0x85, 0x52),
            accent_primary_rim: Color32::from_rgb(0xad, 0x2b, 0x00),
            accent_primary_glow: Color32::from_rgba_unmultiplied(255, 94, 31, 48),

            accent_success: Color32::from_rgb(0x10, 0xb9, 0x81),
            accent_success_glow: Color32::from_rgba_unmultiplied(16, 185, 129, 38),
            accent_success_border: Color32::from_rgba_unmultiplied(16, 185, 129, 95),

            accent_info: Color32::from_rgb(0x38, 0xbd, 0xf8),
            accent_info_glow: Color32::from_rgba_unmultiplied(56, 189, 248, 36),
            accent_info_border: Color32::from_rgba_unmultiplied(56, 189, 248, 90),

            accent_error: Color32::from_rgb(0xef, 0x44, 0x44),
            accent_error_glow: Color32::from_rgba_unmultiplied(239, 68, 68, 36),

            grid_dot: Color32::from_rgba_unmultiplied(255, 255, 255, 10),
        }
    }

    pub fn paper() -> Self {
        Self {
            dark_mode: false,
            bg_app: Color32::from_rgb(0xf7, 0xf5, 0xf2),
            bg_subtle: Color32::from_rgb(0xf0, 0xeb, 0xe3),
            bg_surface: Color32::from_rgb(0xff, 0xff, 0xff),
            bg_surface_hover: Color32::from_rgb(0xfa, 0xf8, 0xf5),
            bg_surface_active: Color32::from_rgb(0xec, 0xe5, 0xdc),
            bg_inset: Color32::from_rgb(0xeb, 0xe4, 0xd8),

            border_default: Color32::from_rgb(0xd8, 0xcf, 0xc2),
            border_strong: Color32::from_rgb(0xc2, 0xb7, 0xa5),
            border_top_highlight: Color32::from_rgb(0xff, 0xff, 0xff),
            border_bottom_rim: Color32::from_rgb(0xbe, 0xb2, 0x9e),
            border_inset_top: Color32::from_rgb(0xb5, 0xa8, 0x94),
            border_inset_bottom: Color32::from_rgb(0xff, 0xff, 0xff),

            text_primary: Color32::from_rgb(0x12, 0x13, 0x16),
            text_secondary: Color32::from_rgb(0x2c, 0x2f, 0x35),
            text_muted: Color32::from_rgb(0x6b, 0x72, 0x80),

            accent_primary: Color32::from_rgb(0xff, 0x5e, 0x1f),
            accent_primary_hover: Color32::from_rgb(0xff, 0x70, 0x38),
            accent_primary_pressed: Color32::from_rgb(0xd6, 0x3c, 0x01),
            accent_primary_top: Color32::from_rgb(0xff, 0x85, 0x52),
            accent_primary_rim: Color32::from_rgb(0xc4, 0x32, 0x00),
            accent_primary_glow: Color32::from_rgba_unmultiplied(255, 94, 31, 30),

            accent_success: Color32::from_rgb(0x05, 0x96, 0x69),
            accent_success_glow: Color32::from_rgba_unmultiplied(5, 150, 105, 28),
            accent_success_border: Color32::from_rgba_unmultiplied(5, 150, 105, 90),

            accent_info: Color32::from_rgb(0x02, 0x84, 0xc7),
            accent_info_glow: Color32::from_rgba_unmultiplied(2, 132, 199, 28),
            accent_info_border: Color32::from_rgba_unmultiplied(2, 132, 199, 85),

            accent_error: Color32::from_rgb(0xdc, 0x26, 0x26),
            accent_error_glow: Color32::from_rgba_unmultiplied(220, 38, 38, 26),

            grid_dot: Color32::from_rgba_unmultiplied(18, 19, 22, 14),
        }
    }
}

pub fn apply_egui_visuals(ctx: &egui::Context, p: &Palette) {
    let mut style = (*ctx.global_style()).clone();

    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.interact_size = egui::vec2(40.0, 24.0);
    style.spacing.scroll.bar_width = 8.0;

    style
        .text_styles
        .insert(TextStyle::Body, FontId::proportional(14.0));
    style
        .text_styles
        .insert(TextStyle::Button, FontId::proportional(13.5));
    style
        .text_styles
        .insert(TextStyle::Heading, FontId::proportional(18.0));
    style
        .text_styles
        .insert(TextStyle::Monospace, FontId::monospace(12.5));
    style
        .text_styles
        .insert(TextStyle::Small, FontId::proportional(12.0));

    let mut v = if p.dark_mode {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };

    v.dark_mode = p.dark_mode;
    v.panel_fill = p.bg_app;
    v.window_fill = p.bg_surface;
    v.faint_bg_color = p.bg_subtle;
    v.extreme_bg_color = p.bg_inset;
    v.text_edit_bg_color = Some(p.bg_surface);
    v.weak_text_color = Some(p.text_muted);
    v.hyperlink_color = p.accent_primary;
    v.error_fg_color = p.accent_error;
    v.warn_fg_color = p.accent_primary;
    v.window_corner_radius = CornerRadius::same(8);
    v.window_stroke = Stroke::new(1.0, p.border_strong);

    v.selection.bg_fill = p.accent_primary_glow;
    v.selection.stroke = Stroke::new(1.0, p.accent_primary);

    let radius_sm = CornerRadius::same(4);
    v.widgets.noninteractive.bg_fill = p.bg_surface;
    v.widgets.noninteractive.weak_bg_fill = p.bg_subtle;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border_default);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text_secondary);
    v.widgets.noninteractive.corner_radius = radius_sm;

    v.widgets.inactive.bg_fill = p.bg_surface;
    v.widgets.inactive.weak_bg_fill = p.bg_subtle;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, p.border_default);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, p.text_primary);
    v.widgets.inactive.corner_radius = radius_sm;

    v.widgets.hovered.bg_fill = p.bg_surface_hover;
    v.widgets.hovered.weak_bg_fill = p.bg_surface_hover;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, p.border_strong);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, p.text_primary);
    v.widgets.hovered.corner_radius = radius_sm;

    v.widgets.active.bg_fill = p.bg_surface_active;
    v.widgets.active.weak_bg_fill = p.bg_surface_active;
    v.widgets.active.bg_stroke = Stroke::new(1.0, p.accent_primary);
    v.widgets.active.fg_stroke = Stroke::new(1.0, p.text_primary);
    v.widgets.active.corner_radius = radius_sm;

    v.widgets.open.bg_fill = p.bg_surface;
    v.widgets.open.weak_bg_fill = p.bg_surface_hover;
    v.widgets.open.bg_stroke = Stroke::new(1.0, p.border_strong);
    v.widgets.open.fg_stroke = Stroke::new(1.0, p.text_primary);
    v.widgets.open.corner_radius = radius_sm;

    style.visuals = v;
    ctx.set_theme(if p.dark_mode {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    });
    ctx.set_global_style(style);
}
