//! Interface and viewport themes.

use eframe::egui::{self, Color32, CornerRadius, Stroke};

pub struct Theme {
    pub name: &'static str,
    pub dark: bool,
    pub panel: Color32,
    pub window: Color32,
    pub field: Color32,
    pub widget: Color32,
    pub hover: Color32,
    pub border: Color32,
    pub text: Color32,
    pub text_dim: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    pub sky_top: Color32,
    pub sky_bottom: Color32,
    pub grid: Color32,
}

/// Blends two colors: `t` = 0 gives `a`, 1 gives `b`.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t.clamp(0.0, 1.0)).round() as u8;
    Color32::from_rgba_premultiplied(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()), f(a.a(), b.a()))
}

/// Font family used for titles and anything that needs more weight.
pub fn semibold() -> egui::FontFamily {
    egui::FontFamily::Name("semibold".into())
}

/// Loads Inter (regular and semibold) ahead of egui's built-in fonts.
pub fn install_fonts(ctx: &egui::Context) {
    use egui::{FontData, FontFamily};
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert("inter".into(), FontData::from_static(include_bytes!("../assets/fonts/Inter-Regular.ttf")).into());
    fonts.font_data.insert("inter-semibold".into(), FontData::from_static(include_bytes!("../assets/fonts/Inter-SemiBold.ttf")).into());
    let fallback = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "inter".into());
    let mut bold = vec!["inter-semibold".to_string()];
    bold.extend(fallback);
    fonts.families.insert(semibold(), bold);
    ctx.set_fonts(fonts);
}

const fn c(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

macro_rules! theme {
    ($name:expr, $dark:expr, $panel:expr, $window:expr, $field:expr, $widget:expr, $hover:expr, $border:expr,
     $text:expr, $dim:expr, $accent:expr, $on:expr, $sky1:expr, $sky2:expr, $grid:expr) => {
        Theme {
            name: $name,
            dark: $dark,
            panel: c($panel),
            window: c($window),
            field: c($field),
            widget: c($widget),
            hover: c($hover),
            border: c($border),
            text: c($text),
            text_dim: c($dim),
            accent: c($accent),
            on_accent: c($on),
            sky_top: c($sky1),
            sky_bottom: c($sky2),
            grid: c($grid),
        }
    };
}

pub const THEMES: &[Theme] = &[
    //     name          dark   panel     window    field     widget    hover     border    text      dim       accent    on acc.   sky top   sky base  grid
    theme!("Graphite", true, 0x1e1f22, 0x25262a, 0x151618, 0x2f3136, 0x3a3d44, 0x34363b, 0xdfe1e5, 0x8b8f98, 0x4c9aff, 0xffffff, 0x2a2d33, 0x1a1b1e, 0x9aa3b2),
    theme!("Midnight", true, 0x12151f, 0x181c29, 0x0c0e16, 0x222839, 0x2d3550, 0x262c3f, 0xd7dcec, 0x7d87a6, 0x7aa2f7, 0x0c0e16, 0x1a2036, 0x0d1019, 0x8291c4),
    theme!("Carbon", true, 0x0a0a0a, 0x121212, 0x000000, 0x1c1c1c, 0x2a2a2a, 0x242424, 0xe6e6e6, 0x808080, 0x2dd4a7, 0x04130f, 0x161616, 0x050505, 0x8a8a8a),
    theme!("Studio", true, 0x2e2e2e, 0x353535, 0x252525, 0x3f3f3f, 0x4b4b4b, 0x222222, 0xdcdcdc, 0x9a9a9a, 0x35a5ff, 0xffffff, 0x3b4a5c, 0x23272e, 0xa9b4c4),
    theme!("Nord", true, 0x2e3440, 0x353c4a, 0x272c36, 0x3b4252, 0x4c566a, 0x434c5e, 0xeceff4, 0x9aa5b9, 0x88c0d0, 0x2e3440, 0x3b4252, 0x272c36, 0xa3b1c9),
    theme!("Dracula", true, 0x282a36, 0x2f3240, 0x1f2029, 0x383b4d, 0x44475a, 0x3b3e50, 0xf8f8f2, 0x9ea4c2, 0xbd93f9, 0x1f2029, 0x343746, 0x1e1f29, 0xa59fd0),
    theme!("Gruvbox", true, 0x282828, 0x32302f, 0x1d2021, 0x3c3836, 0x504945, 0x45403d, 0xebdbb2, 0xa89984, 0xfabd2f, 0x1d2021, 0x3a3634, 0x1d2021, 0xb8a98c),
    theme!("Solarized", true, 0x002b36, 0x06323d, 0x00212b, 0x0a3d4a, 0x124b5a, 0x0e4350, 0xd5dcd6, 0x7f9aa0, 0x2aa198, 0x00212b, 0x073642, 0x001e26, 0x7fa3a8),
    theme!("Light", false, 0xf4f5f7, 0xffffff, 0xffffff, 0xe6e8ec, 0xd8dce3, 0xd3d7de, 0x1f2328, 0x6b7280, 0x2563eb, 0xffffff, 0xdfe6ef, 0xf5f7fa, 0x5d6878),
    theme!("Paper", false, 0xf3efe6, 0xfbf8f1, 0xfffdf8, 0xe6dfd0, 0xd9d0bd, 0xd6cdbb, 0x3b352b, 0x857b6a, 0xc2571a, 0xffffff, 0xe9e2d2, 0xf7f3ea, 0x8a7f6b),
];

pub fn index_of(name: &str) -> usize {
    // Configs saved by older versions used the Portuguese names.
    let name = match name {
        "Grafite" => "Graphite",
        "Meia-noite" => "Midnight",
        "Carbono" => "Carbon",
        "Claro" => "Light",
        "Papel" => "Paper",
        other => other,
    };
    THEMES.iter().position(|t| t.name == name).unwrap_or(0)
}

impl Theme {
    /// Color behind the panels: they sit on it as rounded islands.
    pub fn backdrop(&self) -> Color32 {
        mix(self.panel, Color32::BLACK, if self.dark { 0.34 } else { 0.075 })
    }

    /// Raised surface inside a panel: tiles, cards, inactive buttons.
    pub fn card(&self) -> Color32 {
        self.widget
    }

    /// Name shown in the interface, in the current language.
    pub fn display_name(&self) -> &'static str {
        match self.name {
            "Graphite" => tr!("Graphite", "Grafite"),
            "Midnight" => tr!("Midnight", "Meia-noite"),
            "Carbon" => tr!("Carbon", "Carbono"),
            "Light" => tr!("Light", "Claro"),
            "Paper" => tr!("Paper", "Papel"),
            other => other,
        }
    }
}

pub fn apply(ctx: &egui::Context, t: &Theme) {
    let mut v = if t.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    let r = CornerRadius::same(7);
    let shadow = Color32::from_black_alpha(if t.dark { 130 } else { 46 });
    v.panel_fill = t.panel;
    v.window_fill = t.window;
    v.extreme_bg_color = t.field;
    v.faint_bg_color = t.widget;
    v.code_bg_color = t.field;
    v.window_stroke = Stroke::new(1.0_f32, t.border);
    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = CornerRadius::same(10);
    v.hyperlink_color = t.accent;
    v.selection.bg_fill = mix(t.accent, t.panel, 0.25);
    v.selection.stroke = Stroke::new(1.0_f32, t.on_accent);
    v.window_shadow = egui::Shadow { offset: [0, 10], blur: 32, spread: 0, color: shadow };
    v.popup_shadow = egui::Shadow { offset: [0, 6], blur: 20, spread: 0, color: shadow };
    v.override_text_color = None;
    v.slider_trailing_fill = true;
    v.handle_shape = egui::style::HandleShape::Circle;

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = t.panel;
    w.noninteractive.weak_bg_fill = t.panel;
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, t.border);
    w.noninteractive.fg_stroke = Stroke::new(1.0_f32, t.text);
    w.noninteractive.corner_radius = r;

    w.inactive.bg_fill = t.widget;
    w.inactive.weak_bg_fill = t.widget;
    // in light themes, a thin border keeps buttons and options visible on a white background
    w.inactive.bg_stroke = if t.dark { Stroke::NONE } else { Stroke::new(1.0_f32, t.border) };
    w.inactive.fg_stroke = Stroke::new(1.0_f32, t.text);
    w.inactive.corner_radius = r;

    w.hovered.bg_fill = t.hover;
    w.hovered.weak_bg_fill = t.hover;
    w.hovered.bg_stroke = Stroke::new(1.0_f32, mix(t.accent, t.hover, 0.35));
    w.hovered.fg_stroke = Stroke::new(1.5_f32, t.text);
    w.hovered.corner_radius = r;
    w.hovered.expansion = 0.0;

    w.active.bg_fill = t.accent;
    w.active.weak_bg_fill = t.accent;
    w.active.bg_stroke = Stroke::new(1.0_f32, t.accent);
    w.active.fg_stroke = Stroke::new(1.5_f32, t.on_accent);
    w.active.corner_radius = r;
    w.active.expansion = 0.0;

    w.open.bg_fill = t.hover;
    w.open.weak_bg_fill = t.hover;
    w.open.bg_stroke = Stroke::new(1.0_f32, t.border);
    w.open.fg_stroke = Stroke::new(1.0_f32, t.text);
    w.open.corner_radius = r;

    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(6.0, 5.0);
        s.spacing.button_padding = egui::vec2(9.0, 4.0);
        s.spacing.interact_size.y = 25.0;
        s.spacing.menu_margin = egui::Margin::same(6);
        s.spacing.window_margin = egui::Margin::same(14);
        s.spacing.icon_width = 16.0;
        s.spacing.icon_spacing = 6.0;
        // Thin scroll bars that float over the content and widen under the mouse.
        s.spacing.scroll = egui::style::ScrollStyle::floating();
        s.spacing.scroll.bar_width = 8.0;
        s.spacing.scroll.floating_allocated_width = 0.0;
        s.interaction.selectable_labels = false;
        s.interaction.tooltip_delay = 0.35;
        s.animation_time = 0.11;
        use egui::{FontFamily::Proportional, FontId, TextStyle};
        s.text_styles.insert(TextStyle::Body, FontId::new(13.0, Proportional));
        s.text_styles.insert(TextStyle::Button, FontId::new(13.0, Proportional));
        s.text_styles.insert(TextStyle::Small, FontId::new(11.0, Proportional));
        s.text_styles.insert(TextStyle::Heading, FontId::new(15.0, semibold()));
    });
}
