//! Colours and visuals: "Grafite" (dark) and "Chiaro sistema" (light), following the system theme.

use eframe::egui::{self, Color32, CornerRadius, Stroke, Theme};

#[derive(Clone, Copy)]
pub struct Palette {
    pub background: Color32,
    pub surface: Color32,
    pub text: Color32,
    pub text_secondary: Color32,
    pub accent: Color32,
    pub track: Color32,
    /// Sequential blue ramp for the heatmap, from "low" to "high" for this theme.
    pub ramp: [Color32; 6],
}

const fn hex(rgb: u32) -> Color32 {
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

// Blue steps 650..100 of the reference sequential ramp.
const BLUE: [Color32; 6] = [
    hex(0x104281),
    hex(0x1c5cab),
    hex(0x2a78d6),
    hex(0x5598e7),
    hex(0x86b6ef),
    hex(0xcde2fb),
];

pub const DARK: Palette = Palette {
    background: hex(0x242424),
    surface: hex(0x363636),
    text: hex(0xffffff),
    text_secondary: hex(0xa8a8a8),
    accent: hex(0x3584e4),
    track: hex(0x555555),
    ramp: BLUE, // dark: low recedes into the dark surface
};

pub const LIGHT: Palette = Palette {
    background: hex(0xf5f5f7),
    surface: hex(0xffffff),
    text: hex(0x1d1d1f),
    text_secondary: hex(0x6e6e73),
    accent: hex(0x0a84ff),
    track: hex(0xd1d1d6),
    ramp: [BLUE[5], BLUE[4], BLUE[3], BLUE[2], BLUE[1], BLUE[0]], // light: low recedes into white
};

pub fn palette(ctx: &egui::Context) -> Palette {
    if ctx.global_style().visuals.dark_mode {
        DARK
    } else {
        LIGHT
    }
}

fn visuals(base: egui::Visuals, p: Palette) -> egui::Visuals {
    let mut v = base;
    v.panel_fill = p.background;
    v.window_fill = p.surface;
    v.extreme_bg_color = p.track;
    v.faint_bg_color = p.surface;
    v.override_text_color = Some(p.text);
    v.selection.bg_fill = p.accent;
    v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    v.window_corner_radius = CornerRadius::same(20);
    v.menu_corner_radius = CornerRadius::same(16);
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = CornerRadius::same(12);
    }
    v.widgets.inactive.bg_fill = p.track;
    v.widgets.inactive.weak_bg_fill = p.track;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.track);
    v
}

pub fn install(ctx: &egui::Context) {
    ctx.set_theme(egui::ThemePreference::System);
    ctx.set_visuals_of(Theme::Dark, visuals(egui::Visuals::dark(), DARK));
    ctx.set_visuals_of(Theme::Light, visuals(egui::Visuals::light(), LIGHT));
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 6.0);
        s.spacing.button_padding = egui::vec2(14.0, 6.0);
        s.spacing.interact_size.y = 32.0;
    });
}

/// Colour for a value in 0..=1 on the theme's sequential ramp.
pub fn ramp(p: &Palette, x: f32) -> Color32 {
    let x = x.clamp(0.0, 1.0) * (p.ramp.len() - 1) as f32;
    let i = (x.floor() as usize).min(p.ramp.len() - 2);
    let f = x - i as f32;
    let (a, b) = (p.ramp[i], p.ramp[i + 1]);
    let mix = |u: u8, v: u8| (u as f32 + (v as f32 - u as f32) * f).round() as u8;
    Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}
