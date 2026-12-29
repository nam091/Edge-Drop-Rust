//! Palette, bundled typography and small painting helpers.

use std::sync::Arc;

use egui::epaint::Shadow;
use egui::text::LayoutJob;
use egui::{
    Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Galley, Margin,
    Painter, Pos2, Rect, Stroke, StrokeKind, TextStyle, Ui, Vec2, Visuals,
};

pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    let a32 = a as u32;
    Color32::from_rgba_premultiplied(
        (r as u32 * a32 / 255) as u8,
        (g as u32 * a32 / 255) as u8,
        (b as u32 * a32 / 255) as u8,
        a,
    )
}

pub const BG_PANEL: Color32 = Color32::from_rgb(9, 9, 11);
pub const BG_CARD: Color32 = Color32::from_rgb(20, 20, 21);
pub const BG_CARD_HOVER: Color32 = Color32::from_rgb(29, 29, 31);
pub const BG_CARD_PINNED: Color32 = Color32::from_rgb(24, 23, 28);
pub const BG_ELEVATED: Color32 = Color32::from_rgb(25, 25, 28);
pub const BG_FLYOUT: Color32 = Color32::from_rgb(14, 14, 17);
pub const BG_INPUT: Color32 = Color32::from_rgb(22, 22, 25);
pub const BG_CHIP: Color32 = Color32::from_rgb(32, 32, 36);
pub const TEXT: Color32 = Color32::from_rgb(255, 255, 255);
pub const TEXT_2: Color32 = rgba(255, 255, 255, 200);
pub const TEXT_3: Color32 = rgba(255, 255, 255, 124);
pub const TEXT_4: Color32 = rgba(255, 255, 255, 78);
pub const ACCENT: Color32 = Color32::from_rgb(139, 92, 246);
pub const ACCENT_LIGHT: Color32 = Color32::from_rgb(167, 139, 250);
pub const ACCENT_SOFT: Color32 = rgba(139, 92, 246, 56);
pub const DANGER: Color32 = Color32::from_rgb(255, 107, 107);
pub const DANGER_SOFT: Color32 = rgba(255, 107, 107, 40);
pub const SUCCESS: Color32 = Color32::from_rgb(52, 211, 153);
pub const HAIRLINE: Color32 = rgba(255, 255, 255, 18);
pub const HAIRLINE_STRONG: Color32 = rgba(255, 255, 255, 40);
pub const ACT_SURFACE: Color32 = Color32::from_rgb(38, 38, 42);
pub const ACT_SURFACE_HOVER: Color32 = Color32::from_rgb(54, 54, 60);

pub const FONT_REGULAR: &[u8] = include_bytes!("../assets/fonts/PlusJakartaSans-Regular.ttf");
pub const FONT_MEDIUM: &[u8] = include_bytes!("../assets/fonts/PlusJakartaSans-Medium.ttf");
pub const FONT_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/PlusJakartaSans-SemiBold.ttf");
pub const FONT_BOLD: &[u8] = include_bytes!("../assets/fonts/PlusJakartaSans-Bold.ttf");
pub const FONT_MONO: &[u8] = include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf");
pub const FONT_MONO_MEDIUM: &[u8] = include_bytes!("../assets/fonts/JetBrainsMono-Medium.ttf");

pub fn install_fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let mut add = |name: &str, bytes: &'static [u8]| {
        fonts
            .font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    };
    add("jakarta", FONT_REGULAR);
    add("jakarta-medium", FONT_MEDIUM);
    add("jakarta-semibold", FONT_SEMIBOLD);
    add("jakarta-bold", FONT_BOLD);
    add("jetbrains", FONT_MONO);
    add("jetbrains-medium", FONT_MONO_MEDIUM);

    let existing = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let mut proportional = vec![
        "jakarta".to_owned(),
        "jakarta-medium".to_owned(),
        "jakarta-semibold".to_owned(),
        "jakarta-bold".to_owned(),
    ];
    for name in existing {
        if !proportional.contains(&name) {
            proportional.push(name);
        }
    }
    fonts
        .families
        .insert(FontFamily::Proportional, proportional);

    let existing_mono = fonts
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();
    let mut monospace = vec!["jetbrains".to_owned(), "jetbrains-medium".to_owned()];
    for name in existing_mono {
        if !monospace.contains(&name) {
            monospace.push(name);
        }
    }
    fonts.families.insert(FontFamily::Monospace, monospace);

    let custom = |name: &str| FontFamily::Name(Arc::from(name));
    fonts.families.insert(
        custom("medium"),
        vec!["jakarta-medium".to_owned(), "jakarta".to_owned()],
    );
    fonts.families.insert(
        custom("semibold"),
        vec![
            "jakarta-semibold".to_owned(),
            "jakarta-medium".to_owned(),
            "jakarta".to_owned(),
        ],
    );
    fonts.families.insert(
        custom("bold"),
        vec![
            "jakarta-bold".to_owned(),
            "jakarta-semibold".to_owned(),
            "jakarta".to_owned(),
        ],
    );
    ctx.set_fonts(fonts);
}

#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub scale: f32,
}

impl Default for Theme {
    fn default() -> Self {
        Self { scale: 1.0 }
    }
}

impl Theme {
    pub fn new(scale: f64) -> Self {
        Self {
            scale: scale.clamp(0.75, 1.35) as f32,
        }
    }

    fn scaled(&self, size: f32) -> f32 {
        (size * self.scale * 2.0).round() / 2.0
    }

    pub fn ui(&self, size: f32) -> FontId {
        FontId::new(self.scaled(size), FontFamily::Proportional)
    }

    pub fn med(&self, size: f32) -> FontId {
        FontId::new(self.scaled(size), FontFamily::Name(Arc::from("medium")))
    }

    pub fn semi(&self, size: f32) -> FontId {
        FontId::new(self.scaled(size), FontFamily::Name(Arc::from("semibold")))
    }

    pub fn bold(&self, size: f32) -> FontId {
        FontId::new(self.scaled(size), FontFamily::Name(Arc::from("bold")))
    }

    pub fn mono(&self, size: f32) -> FontId {
        FontId::new(self.scaled(size), FontFamily::Monospace)
    }
}

pub fn apply_style(ctx: &Context, theme: &Theme) {
    ctx.all_styles_mut(|style| {
        let mut visuals = Visuals::dark();
        visuals.panel_fill = Color32::TRANSPARENT;
        visuals.window_fill = BG_FLYOUT;
        visuals.window_stroke = Stroke::new(1.0, HAIRLINE_STRONG);
        visuals.window_corner_radius = CornerRadius::same(16);
        visuals.window_shadow = Shadow {
            offset: [0, 12],
            blur: 36,
            spread: 0,
            color: Color32::from_black_alpha(160),
        };
        visuals.extreme_bg_color = BG_INPUT;
        visuals.faint_bg_color = BG_INPUT;
        visuals.override_text_color = Some(TEXT);
        visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(139, 92, 246, 110);
        visuals.selection.stroke = Stroke::new(1.0, TEXT);
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, HAIRLINE);
        visuals.widgets.inactive.bg_fill = BG_ELEVATED;
        visuals.widgets.inactive.weak_bg_fill = BG_ELEVATED;
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT_2);
        visuals.widgets.hovered.bg_fill = BG_CHIP;
        visuals.widgets.hovered.weak_bg_fill = BG_CHIP;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, HAIRLINE_STRONG);
        visuals.widgets.active.bg_fill = ACCENT_SOFT;
        visuals.widgets.active.weak_bg_fill = ACCENT_SOFT;
        visuals.text_cursor.stroke = Stroke::new(2.0, TEXT);
        style.visuals = visuals;
        style.spacing.item_spacing = Vec2::new(0.0, 0.0);
        style.spacing.window_margin = Margin::same(0);
        style.spacing.button_padding = Vec2::new(0.0, 0.0);
        style.spacing.scroll = egui::style::ScrollStyle::thin();
        style.text_styles.insert(TextStyle::Body, theme.ui(13.5));
        style.text_styles.insert(TextStyle::Button, theme.med(13.0));
        style.text_styles.insert(TextStyle::Small, theme.ui(11.0));
        style
            .text_styles
            .insert(TextStyle::Monospace, theme.mono(12.0));
        style
            .text_styles
            .insert(TextStyle::Heading, theme.semi(18.0));
    });
}

pub fn rrect(_rect: Rect, radius: f32) -> CornerRadius {
    CornerRadius::same(radius.round().clamp(0.0, 255.0) as u8)
}

pub fn fill(painter: &Painter, rect: Rect, radius: f32, color: Color32) {
    painter.rect_filled(rect, rrect(rect, radius), color);
}

pub fn outline(painter: &Painter, rect: Rect, radius: f32, color: Color32, width: f32) {
    painter.rect_stroke(
        rect,
        rrect(rect, radius),
        Stroke::new(width, color),
        StrokeKind::Inside,
    );
}

pub fn layout(
    ui: &Ui,
    text: &str,
    font: FontId,
    color: Color32,
    max_width: f32,
    max_rows: usize,
) -> Arc<Galley> {
    let mut job = LayoutJob::simple(text.to_string(), font, color, max_width.max(1.0));
    job.wrap.max_rows = max_rows;
    job.wrap.overflow_character = Some('…');
    job.wrap.break_anywhere = max_rows == 1;
    ui.painter().layout_job(job)
}

pub fn layout_single(
    ui: &Ui,
    text: &str,
    font: FontId,
    color: Color32,
    max_width: f32,
) -> Arc<Galley> {
    layout(ui, text, font, color, max_width, 1)
}

pub fn galley_at(painter: &Painter, pos: Pos2, galley: Arc<Galley>, color: Color32) -> Rect {
    let size = galley.size();
    painter.galley(pos, galley, color);
    Rect::from_min_size(pos, size)
}

pub fn alpha(color: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), a)
}
