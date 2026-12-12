//! Tema visual de la interfaz de control.

use egui::{Color32, CornerRadius, FontFamily, FontId, Margin, Stroke, Style, TextStyle, Visuals, style::WidgetVisuals};

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color32,
    pub panel: Color32,
    pub card: Color32,
    pub card_hover: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub accent_text: Color32,
    pub live: Color32,
    pub ok: Color32,
    pub warn: Color32,
}

pub const DARK: Palette = Palette {
    bg: Color32::from_rgb(13, 15, 19),
    panel: Color32::from_rgb(20, 23, 29),
    card: Color32::from_rgb(28, 32, 40),
    card_hover: Color32::from_rgb(37, 42, 53),
    border: Color32::from_rgb(42, 48, 59),
    text: Color32::from_rgb(230, 232, 236),
    muted: Color32::from_rgb(139, 147, 161),
    accent: Color32::from_rgb(79, 140, 255),
    accent_text: Color32::WHITE,
    live: Color32::from_rgb(240, 72, 72),
    ok: Color32::from_rgb(47, 179, 107),
    warn: Color32::from_rgb(240, 180, 60),
};

pub const LIGHT: Palette = Palette {
    bg: Color32::from_rgb(238, 240, 244),
    panel: Color32::from_rgb(248, 249, 251),
    card: Color32::from_rgb(255, 255, 255),
    card_hover: Color32::from_rgb(236, 240, 247),
    border: Color32::from_rgb(214, 219, 227),
    text: Color32::from_rgb(27, 31, 39),
    muted: Color32::from_rgb(105, 113, 128),
    accent: Color32::from_rgb(47, 111, 235),
    accent_text: Color32::WHITE,
    live: Color32::from_rgb(220, 48, 48),
    ok: Color32::from_rgb(30, 150, 85),
    warn: Color32::from_rgb(200, 140, 20),
};

pub fn palette(dark: bool) -> Palette {
    if dark { DARK } else { LIGHT }
}

pub fn apply(ctx: &egui::Context, dark: bool) {
    let p = palette(dark);
    let mut style = Style::default();
    let mut v = if dark { Visuals::dark() } else { Visuals::light() };
    v.panel_fill = p.panel;
    v.window_fill = p.panel;
    v.window_stroke = Stroke::new(1.0, p.border);
    v.window_corner_radius = CornerRadius::same(10);
    v.menu_corner_radius = CornerRadius::same(8);
    v.extreme_bg_color = if dark { Color32::from_rgb(16, 18, 23) } else { Color32::WHITE };
    v.faint_bg_color = p.card;
    v.selection.bg_fill = p.accent.gamma_multiply(0.35);
    v.selection.stroke = Stroke::new(1.0, p.accent);
    v.hyperlink_color = p.accent;
    v.override_text_color = None;
    let r = CornerRadius::same(6);
    let w = |bg: Color32, fg: Color32, stroke: Color32| WidgetVisuals {
        bg_fill: bg,
        weak_bg_fill: bg,
        bg_stroke: Stroke::new(1.0, stroke),
        corner_radius: r,
        fg_stroke: Stroke::new(1.0, fg),
        expansion: 0.0,
    };
    v.widgets.noninteractive = w(p.panel, p.text, p.border);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    v.widgets.inactive = w(p.card, p.text, p.border);
    v.widgets.hovered = w(p.card_hover, p.text, p.muted.gamma_multiply(0.7));
    // En el tema claro, el texto "fuerte" usa el color de `active`: debe ser oscuro.
    v.widgets.active = if dark {
        w(p.accent.gamma_multiply(0.85), p.accent_text, p.accent)
    } else {
        w(p.accent.gamma_multiply(0.25), p.text, p.accent)
    };
    v.widgets.open = w(p.card_hover, p.text, p.accent);
    v.slider_trailing_fill = true;
    style.visuals = v;

    style.spacing.item_spacing = egui::vec2(8.0, 7.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.interact_size.y = 28.0;
    style.spacing.slider_width = 150.0;
    style.spacing.combo_width = 150.0;
    style.spacing.window_margin = Margin::same(12);
    style.spacing.menu_margin = Margin::same(6);
    style.spacing.scroll.bar_width = 8.0;
    style.spacing.scroll.floating = true;

    use FontFamily::{Monospace, Name, Proportional};
    style.text_styles = [
        (TextStyle::Small, FontId::new(12.0, Proportional)),
        (TextStyle::Body, FontId::new(14.5, Proportional)),
        (TextStyle::Button, FontId::new(14.5, Proportional)),
        (TextStyle::Monospace, FontId::new(13.0, Monospace)),
        (TextStyle::Heading, FontId::new(21.0, Name(crate::fonts::UI_HEADING.into()))),
    ]
    .into();
    ctx.set_style_of(if dark { egui::Theme::Dark } else { egui::Theme::Light }, style);
    ctx.set_theme(if dark { egui::Theme::Dark } else { egui::Theme::Light });
}

pub fn heading_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(crate::fonts::UI_HEADING.into()))
}
