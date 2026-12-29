//! Pure OLED black (#000000) glassmorphism theme with two independent live-customizable colors:
//! 1. Element / Accent color (`accent()`) — active controls, buttons, dock bar, cursor glow.
//! 2. Glass Glow / Rim color (`glass_glow()`) — faded opposite-corner rim highlights, diagonal glass sheen, and ambient orb rims.
use iced::widget::{button, container, text_input};
use iced::{Background, Border, Color, Element, Length, Theme};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};

/// Locked bold monochrome Black + White crystal glass palette constants (zero blue, zero gray frost).
pub const PURE_WHITE_HEX: &str = "#ffffff";

#[allow(dead_code)]
#[derive(Debug, Clone, Copy)]
pub struct OpticalPreset {
    pub name: &'static str,
    pub accent: &'static str,
    pub glass_glow: &'static str,
    pub ior: f32,
    pub glass_thickness: f32,
    pub dispersion: f32,
    pub corner_tension: f32,
    pub glass_opacity: f32,
    pub rim_alpha: f32,
    pub daylight: bool,
}

#[allow(dead_code)]
pub const OPTICAL_PRESETS: [OpticalPreset; 8] = [
    OpticalPreset {
        name: "Obsidian",
        accent: "#38bdf8",
        glass_glow: "#ffffff",
        ior: 1.45,
        glass_thickness: 24.0,
        dispersion: 0.45,
        corner_tension: 0.35,
        glass_opacity: 0.86,
        rim_alpha: 0.72,
        daylight: false,
    },
    OpticalPreset {
        name: "iOS Bubble",
        accent: "#60a5fa",
        glass_glow: "#bae6fd",
        ior: 1.62,
        glass_thickness: 36.0,
        dispersion: 0.68,
        corner_tension: 0.82,
        glass_opacity: 0.72,
        rim_alpha: 0.88,
        daylight: false,
    },
    OpticalPreset {
        name: "Crystal",
        accent: "#ffffff",
        glass_glow: "#e0f2fe",
        ior: 1.85,
        glass_thickness: 30.0,
        dispersion: 1.05,
        corner_tension: 0.25,
        glass_opacity: 0.66,
        rim_alpha: 0.94,
        daylight: false,
    },
    OpticalPreset {
        name: "Hydro",
        accent: "#22d3ee",
        glass_glow: "#67e8f9",
        ior: 1.33,
        glass_thickness: 32.0,
        dispersion: 0.52,
        corner_tension: 0.60,
        glass_opacity: 0.72,
        rim_alpha: 0.80,
        daylight: false,
    },
    OpticalPreset {
        name: "Burgundy",
        accent: "#fb7185",
        glass_glow: "#fecdd3",
        ior: 1.54,
        glass_thickness: 28.0,
        dispersion: 0.60,
        corner_tension: 0.42,
        glass_opacity: 0.82,
        rim_alpha: 0.76,
        daylight: false,
    },
    OpticalPreset {
        name: "Frosted",
        accent: "#a78bfa",
        glass_glow: "#cbd5e1",
        ior: 1.40,
        glass_thickness: 44.0,
        dispersion: 0.28,
        corner_tension: 0.48,
        glass_opacity: 0.90,
        rim_alpha: 0.60,
        daylight: false,
    },
    OpticalPreset {
        name: "Daylight",
        accent: "#2563eb",
        glass_glow: "#ffffff",
        ior: 1.48,
        glass_thickness: 22.0,
        dispersion: 0.40,
        corner_tension: 0.52,
        glass_opacity: 0.68,
        rim_alpha: 0.86,
        daylight: true,
    },
    OpticalPreset {
        name: "Feather Eco",
        accent: "#34d399",
        glass_glow: "#a7f3d0",
        ior: 1.20,
        glass_thickness: 14.0,
        dispersion: 0.15,
        corner_tension: 0.20,
        glass_opacity: 0.88,
        rim_alpha: 0.48,
        daylight: false,
    },
];

#[allow(dead_code)]
pub fn optical_preset(name: &str) -> OpticalPreset {
    OPTICAL_PRESETS
        .iter()
        .copied()
        .find(|p| p.name.eq_ignore_ascii_case(name.trim()))
        .unwrap_or(OPTICAL_PRESETS[0])
}

/// Quick accent presets for the element/accent color selector.
#[allow(dead_code)]
pub const ACCENT_PRESETS: [(&str, &str); 8] = [
    ("#38bdf8", "Cyan"),
    ("#ffffff", "White"),
    ("#34d399", "Emerald"),
    ("#a78bfa", "Violet"),
    ("#fbbf24", "Amber"),
    ("#fb7185", "Rose"),
    ("#60a5fa", "Blue"),
    ("#f97316", "Orange"),
];

/// Quick presets for the separate opposite-corner glass glow / rim highlight selector.
#[allow(dead_code)]
pub const GLOW_PRESETS: [(&str, &str); 8] = [
    ("#ffffff", "White"),
    ("#bae6fd", "Ice"),
    ("#cbd5e1", "Silver"),
    ("#fecdd3", "Rose"),
    ("#a7f3d0", "Mint"),
    ("#ddd6fe", "Violet"),
    ("#fde68a", "Gold"),
    ("#67e8f9", "Cyan"),
];

// Locked element accent: Pure Crisp White (#ffffff)
static ACC_R: AtomicU8 = AtomicU8::new(0xff);
static ACC_G: AtomicU8 = AtomicU8::new(0xff);
static ACC_B: AtomicU8 = AtomicU8::new(0xff);

// Locked glass glow / rim highlight: Crisp White (#ffffff)
static GLOW_R: AtomicU8 = AtomicU8::new(0xff);
static GLOW_G: AtomicU8 = AtomicU8::new(0xff);
static GLOW_B: AtomicU8 = AtomicU8::new(0xff);

// Live Liquid Glass optical parameters — tuned for thick, pure see-through crystal glass (no frost)
static IOR_X100: AtomicU32 = AtomicU32::new(148);
static THICKNESS_X10: AtomicU32 = AtomicU32::new(320);
static DISPERSION_X100: AtomicU32 = AtomicU32::new(55);
static CORNER_TENSION_X100: AtomicU32 = AtomicU32::new(35);
static GLASS_OPACITY_X100: AtomicU32 = AtomicU32::new(18);
static RIM_ALPHA_X100: AtomicU32 = AtomicU32::new(88);
static IS_DAYLIGHT: AtomicBool = AtomicBool::new(false);
static KNOB_PILL: AtomicBool = AtomicBool::new(true);

#[allow(dead_code)]
pub fn set_preset_meta(name: &str) {
    let p = optical_preset(name);
    IS_DAYLIGHT.store(p.daylight, Ordering::Relaxed);
    GLASS_OPACITY_X100.store((p.glass_opacity * 100.0).round() as u32, Ordering::Relaxed);
    RIM_ALPHA_X100.store((p.rim_alpha * 100.0).round() as u32, Ordering::Relaxed);
}

#[allow(dead_code)]
pub fn set_optics(ior: f32, thickness: f32, dispersion: f32, corner_tension: f32) {
    IOR_X100.store((ior.clamp(1.00, 2.50) * 100.0).round() as u32, Ordering::Relaxed);
    THICKNESS_X10.store((thickness.clamp(8.0, 60.0) * 10.0).round() as u32, Ordering::Relaxed);
    DISPERSION_X100.store((dispersion.clamp(0.0, 1.50) * 100.0).round() as u32, Ordering::Relaxed);
    CORNER_TENSION_X100.store((corner_tension.clamp(0.0, 1.0) * 100.0).round() as u32, Ordering::Relaxed);
}

#[allow(dead_code)]
pub fn set_knob_shape(shape: &str) {
    KNOB_PILL.store(!shape.eq_ignore_ascii_case("Circle Lens"), Ordering::Relaxed);
}

/// Locks the bold, classy Black + Pure White crystal glass theme (zero blue, zero frost).
pub fn apply_settings(_s: &solocraft_core::models::Settings) {
    IS_DAYLIGHT.store(false, Ordering::Relaxed);
    set_accent(PURE_WHITE_HEX);
    set_glass_glow(PURE_WHITE_HEX);
    IOR_X100.store(152, Ordering::Relaxed);
    THICKNESS_X10.store(340, Ordering::Relaxed);
    DISPERSION_X100.store(35, Ordering::Relaxed);
    CORNER_TENSION_X100.store(35, Ordering::Relaxed);
    GLASS_OPACITY_X100.store(8, Ordering::Relaxed);
    RIM_ALPHA_X100.store(92, Ordering::Relaxed);
    KNOB_PILL.store(true, Ordering::Relaxed);
}

pub fn ior() -> f32 {
    IOR_X100.load(Ordering::Relaxed) as f32 / 100.0
}

pub fn glass_thickness() -> f32 {
    THICKNESS_X10.load(Ordering::Relaxed) as f32 / 10.0
}

pub fn dispersion() -> f32 {
    DISPERSION_X100.load(Ordering::Relaxed) as f32 / 100.0
}

pub fn corner_tension() -> f32 {
    CORNER_TENSION_X100.load(Ordering::Relaxed) as f32 / 100.0
}

pub fn is_daylight() -> bool {
    IS_DAYLIGHT.load(Ordering::Relaxed)
}

pub fn glass_opacity() -> f32 {
    GLASS_OPACITY_X100.load(Ordering::Relaxed) as f32 / 100.0
}

pub fn rim_alpha() -> f32 {
    RIM_ALPHA_X100.load(Ordering::Relaxed) as f32 / 100.0
}

pub fn is_pill_knob() -> bool {
    KNOB_PILL.load(Ordering::Relaxed)
}

pub fn backdrop_color() -> Color {
    if is_daylight() {
        Color::from_rgb(0.875, 0.922, 0.976)
    } else {
        PURE_BLACK
    }
}

/// Scales a base corner radius cleanly using live `corner_tension()` (`0.35` = 1.0x baseline).
pub fn radius(base: f32) -> f32 {
    let t = corner_tension().clamp(0.0, 1.0);
    let scale = if t <= 0.35 {
        0.45 + (t / 0.35) * 0.55
    } else {
        1.0 + ((t - 0.35) / 0.65) * 0.85
    };
    (base * scale).clamp(3.0, 28.0)
}

fn mix_color(a: Color, b: Color, t: f32) -> Color {
    let k = t.clamp(0.0, 1.0);
    Color::from_rgba(
        a.r + (b.r - a.r) * k,
        a.g + (b.g - a.g) * k,
        a.b + (b.b - a.b) * k,
        a.a + (b.a - a.a) * k,
    )
}

/// Parses `#RRGGBB` or `RRGGBB`.
pub fn parse_hex(raw: &str) -> Option<[u8; 3]> {
    let s = raw.trim().trim_start_matches('#');
    if s.len() != 6 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let r = u8::from_str_radix(&s[0..2], 16).ok()?;
    let g = u8::from_str_radix(&s[2..4], 16).ok()?;
    let b = u8::from_str_radix(&s[4..6], 16).ok()?;
    Some([r, g, b])
}

/// Applies a live accent color (`#RRGGBB`). Returns true if parsed cleanly.
pub fn set_accent(hex: &str) -> bool {
    if let Some([r, g, b]) = parse_hex(hex) {
        ACC_R.store(r, Ordering::Relaxed);
        ACC_G.store(g, Ordering::Relaxed);
        ACC_B.store(b, Ordering::Relaxed);
        true
    } else {
        false
    }
}

pub fn accent_rgb() -> [u8; 3] {
    [
        ACC_R.load(Ordering::Relaxed),
        ACC_G.load(Ordering::Relaxed),
        ACC_B.load(Ordering::Relaxed),
    ]
}

pub fn accent() -> Color {
    let [r, g, b] = accent_rgb();
    Color::from_rgb8(r, g, b)
}

/// Applies a live glass glow / rim highlight color (`#RRGGBB`). Returns true if parsed cleanly.
pub fn set_glass_glow(hex: &str) -> bool {
    if let Some([r, g, b]) = parse_hex(hex) {
        GLOW_R.store(r, Ordering::Relaxed);
        GLOW_G.store(g, Ordering::Relaxed);
        GLOW_B.store(b, Ordering::Relaxed);
        true
    } else {
        false
    }
}

pub fn glass_glow_rgb() -> [u8; 3] {
    [
        GLOW_R.load(Ordering::Relaxed),
        GLOW_G.load(Ordering::Relaxed),
        GLOW_B.load(Ordering::Relaxed),
    ]
}

pub fn glass_glow() -> Color {
    let [r, g, b] = glass_glow_rgb();
    Color::from_rgb8(r, g, b)
}

/// Pitch-black glossy OLED crystal glass fill (specular top reflection into solid #000000 obsidian, zero bleed-through & zero gray matte).
pub fn glass_fill_gradient(depth: u8) -> Background {
    let (top_white, body_black, bot_black) = match depth {
        0 => (0.040, 0.80, 0.90),
        1 => (0.055, 0.92, 0.96),
        _ => (0.070, 0.96, 0.99),
    };
    let top_glint = Color::from_rgba(1.0, 1.0, 1.0, top_white);
    let jet = Color::from_rgba(0.0, 0.0, 0.0, body_black);
    let deep = Color::from_rgba(0.0, 0.0, 0.0, bot_black);
    let grad = iced::gradient::Linear::new(iced::Radians(std::f32::consts::PI))
        .add_stop(0.0, top_glint)
        .add_stop(0.05, jet)
        .add_stop(1.0, deep);
    Background::Gradient(iced::Gradient::Linear(grad))
}

/// Bold, high-contrast dual-corner pure white crystal rim gradient for thick glass slabs.
pub fn glass_rim_bg() -> Background {
    let bright_bl = Color::from_rgba(1.0, 1.0, 1.0, 0.78);
    let bright_tr = Color::from_rgba(1.0, 1.0, 1.0, 0.96);
    let soft_bl = Color::from_rgba(1.0, 1.0, 1.0, 0.24);
    let soft_tr = Color::from_rgba(1.0, 1.0, 1.0, 0.30);
    let fade = Color::from_rgba(1.0, 1.0, 1.0, 0.08);
    let grad = iced::gradient::Linear::new(iced::Radians(std::f32::consts::FRAC_PI_4))
        .add_stop(0.0, bright_bl)
        .add_stop(0.22, soft_bl)
        .add_stop(0.50, fade)
        .add_stop(0.78, soft_tr)
        .add_stop(1.0, bright_tr);
    Background::Gradient(iced::Gradient::Linear(grad))
}

/// Thick double-bevel pure see-through glass slab (2px specular outer slab edge + 1.5px refraction lip + clear body).
pub fn glass_frame<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    pad: impl Into<iced::Padding>,
    base_radius: f32,
) -> Element<'a, M> {
    let r = radius(base_radius);
    let lip_r = (r - 1.0).max(1.0);
    let inner_r = (r - 2.0).max(1.0);
    let inner = container(content)
        .padding(pad)
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(glass_fill_gradient(1)),
            border: Border {
                color: Color::from_rgba(1.0, 1.0, 1.0, 0.22),
                width: 1.0,
                radius: inner_r.into(),
            },
            ..Default::default()
        });
    let lip = container(inner)
        .padding(1.0)
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.90))),
            border: Border { radius: lip_r.into(), ..Default::default() },
            ..Default::default()
        });
    container(lip)
        .padding(1.25)
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(glass_rim_bg()),
            border: Border { radius: r.into(), ..Default::default() },
            shadow: iced::Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, 0.90),
                offset: iced::Vector::new(0.0, 14.0),
                blur_radius: 34.0,
            },
            ..Default::default()
        })
        .into()
}

/// Same thick pure-glass double-bevel slab filling both width and height.
pub fn glass_frame_fill<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    pad: impl Into<iced::Padding>,
    base_radius: f32,
) -> Element<'a, M> {
    let r = radius(base_radius);
    let lip_r = (r - 1.5).max(1.0);
    let inner_r = (r - 3.0).max(1.0);
    let inner = container(content)
        .padding(pad)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(glass_fill_gradient(1)),
            border: Border {
                color: Color::from_rgba(1.0, 1.0, 1.0, 0.14),
                width: 1.0,
                radius: inner_r.into(),
            },
            ..Default::default()
        });
    let lip = container(inner)
        .padding(1.5)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.88))),
            border: Border { radius: lip_r.into(), ..Default::default() },
            ..Default::default()
        });
    container(lip)
        .padding(2)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(glass_rim_bg()),
            border: Border { radius: r.into(), ..Default::default() },
            shadow: iced::Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, 0.90),
                offset: iced::Vector::new(0.0, 14.0),
                blur_radius: 34.0,
            },
            ..Default::default()
        })
        .into()
}

/// Inverted text color with maximum legibility on top of the solid accent color.
pub fn on_accent() -> Color {
    let [r, g, b] = accent_rgb();
    // Relative perceived luminance (sRGB approximation)
    let lum = 0.299 * (r as f32) + 0.587 * (g as f32) + 0.114 * (b as f32);
    if lum > 130.0 {
        Color::BLACK
    } else {
        Color::WHITE
    }
}

/// Stepped deep OLED jet-black surfaces above `#000000` (zero washed gray matte tint).
pub fn glass_level(level: u8, alpha: f32) -> Color {
    let v = match level {
        0 => 0.0,   // #000000 pure OLED black canvas
        1 => 0.012, // #030303 deep obsidian panel
        2 => 0.024, // #060606 glossy inner surface
        3 => 0.040, // #0a0a0a control pill
        _ => 0.075, // #131313 hover specular lift
    };
    Color::from_rgba(v, v, v, alpha)
}

pub const PURE_BLACK: Color = Color::BLACK;
pub const BONE: Color = Color::WHITE;
pub const MUTED: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.72);
pub const DIM: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.48);
pub const HAIRLINE: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.16);
pub const CYAN: Color = Color::WHITE;
pub const DANGER: Color = Color::from_rgb(0.957, 0.247, 0.369);
pub const WARN: Color = Color::from_rgb(0.984, 0.749, 0.141);
pub const OK: Color = Color::WHITE;

pub fn penumbra() -> Theme {
    Theme::custom(
        "SM OLED".to_string(),
        iced::theme::Palette {
            background: backdrop_color(),
            text: BONE,
            primary: accent(),
            success: OK,
            warning: WARN,
            danger: DANGER,
        },
    )
}

fn border(color: Color, base_radius: f32) -> Border {
    let r = if base_radius > 500.0 { base_radius } else { radius(base_radius) };
    Border { color, width: 1.0, radius: r.into() }
}

pub fn accent_bg() -> Background {
    Background::Color(accent())
}

/// Layer 1 — diagonal smoky glass panel with crisp subtle rim.
pub fn panel(_: &Theme) -> container::Style {
    container::Style {
        background: Some(glass_fill_gradient(1)),
        border: border(Color { a: (0.18 * (rim_alpha() / 0.72)).min(0.45), ..glass_glow() }, 14.0),
        ..Default::default()
    }
}

/// Layer 2 — nested glass tile (distinctly lighter diagonal tone).
pub fn tile(_: &Theme) -> container::Style {
    container::Style {
        background: Some(glass_fill_gradient(2)),
        border: border(Color { a: (0.14 * (rim_alpha() / 0.72)).min(0.38), ..glass_glow() }, 10.0),
        ..Default::default()
    }
}

/// Layer 3 — clear gray/white glass pill/chip (borderless, see-through).
pub fn chip(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.06))),
        border: border(Color::from_rgba(1.0, 1.0, 1.0, 0.16), 999.0),
        ..Default::default()
    }
}

pub fn chip_accent(_: &Theme) -> container::Style {
    let a = accent();
    container::Style {
        background: Some(Background::Color(Color { a: 0.16, ..a })),
        border: border(Color { a: 0.42, ..a }, 999.0),
        ..Default::default()
    }
}

pub fn toast(ok: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let c = if ok { accent() } else { DANGER };
        container::Style {
            background: Some(Background::Color(glass_level(2, 0.98))),
            border: border(Color { a: 0.65, ..c }, 10.0),
            ..Default::default()
        }
    }
}

pub fn scrim(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.88))),
        ..Default::default()
    }
}

pub fn dot(c: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(c)),
        border: Border { radius: 999.0.into(), ..Default::default() },
        ..Default::default()
    }
}

/// Glossy jet-black OLED crystal control surface with sharp white specular sheen on hover.
pub fn glass_ctrl_bg(hover: bool, pressed: bool) -> Background {
    let (top_w, base_b) = if pressed {
        (0.14, 0.90)
    } else if hover {
        (0.11, 0.84)
    } else {
        (0.05, 0.78)
    };
    let glint = Color::from_rgba(1.0, 1.0, 1.0, top_w);
    let black = Color::from_rgba(0.0, 0.0, 0.0, base_b);
    let grad = iced::gradient::Linear::new(iced::Radians(std::f32::consts::PI))
        .add_stop(0.0, glint)
        .add_stop(0.28, black)
        .add_stop(1.0, black);
    Background::Gradient(iced::Gradient::Linear(grad))
}

/// Subtle glass rim highlight tinted by `glass_glow()` (lifts on hover).
fn glass_rim_color(hover: bool, idle_alpha: f32) -> Color {
    let g = glass_glow();
    if hover {
        Color { a: 0.46, ..g }
    } else {
        Color { a: idle_alpha, ..g }
    }
}

/// Dock button: transparent when active (so the spring-animated crystal lens glides behind it),
/// with crisp glass hover/press lift on inactive tabs.
pub fn dock_btn(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, s| {
        let hover = matches!(s, button::Status::Hovered);
        let pressed = matches!(s, button::Status::Pressed);
        if active {
            button::Style {
                background: None,
                text_color: Color::WHITE,
                border: border(Color::TRANSPARENT, 10.0),
                ..Default::default()
            }
        } else if pressed {
            button::Style {
                background: Some(glass_ctrl_bg(false, true)),
                text_color: Color::WHITE,
                border: border(glass_rim_color(true, 0.22), 10.0),
                ..Default::default()
            }
        } else if hover {
            button::Style {
                background: Some(glass_ctrl_bg(true, false)),
                text_color: Color::WHITE,
                border: border(glass_rim_color(true, 0.22), 10.0),
                ..Default::default()
            }
        } else {
            button::Style {
                background: None,
                text_color: MUTED,
                border: border(Color::TRANSPARENT, 10.0),
                ..Default::default()
            }
        }
    }
}

/// Crisp glossy OLED jet-black dock lens with mirror specular white bevel (zero matte haze).
pub fn dock_lens(_: &Theme) -> container::Style {
    let grad = iced::gradient::Linear::new(iced::Radians(std::f32::consts::PI))
        .add_stop(0.0, Color::from_rgba(1.0, 1.0, 1.0, 0.14))
        .add_stop(0.32, Color::from_rgba(0.0, 0.0, 0.0, 0.84))
        .add_stop(1.0, Color::from_rgba(0.0, 0.0, 0.0, 0.94));
    container::Style {
        background: Some(Background::Gradient(iced::Gradient::Linear(grad))),
        border: Border { color: Color::from_rgba(1.0, 1.0, 1.0, 0.82), width: 1.5, radius: radius(10.0).into() },
        shadow: iced::Shadow {
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.22),
            offset: iced::Vector::new(0.0, 2.0),
            blur_radius: 16.0,
        },
        ..Default::default()
    }
}

pub fn pill_btn(_: &Theme, s: button::Status) -> button::Style {
    let hover = matches!(s, button::Status::Hovered);
    let pressed = matches!(s, button::Status::Pressed);
    button::Style {
        background: Some(glass_ctrl_bg(hover, pressed)),
        text_color: if hover || pressed { Color::WHITE } else { MUTED },
        border: border(glass_rim_color(hover, 0.20), 10.0),
        ..Default::default()
    }
}

pub fn banner(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.95, 0.25, 0.37, 0.14))),
        border: border(Color::from_rgba(0.95, 0.25, 0.37, 0.48), 8.0),
        ..Default::default()
    }
}

fn btn(bg: Color, fg: Color, line: Color, status: button::Status) -> button::Style {
    let a = accent();
    let bg = match status {
        button::Status::Hovered if bg.a == 0.0 => glass_level(2, 1.0),
        button::Status::Pressed if bg.a == 0.0 => glass_level(3, 1.0),
        button::Status::Hovered => Color { r: (bg.r + 0.05).min(1.0), g: (bg.g + 0.05).min(1.0), b: (bg.b + 0.05).min(1.0), a: bg.a },
        button::Status::Pressed => Color { r: bg.r * 0.88, g: bg.g * 0.88, b: bg.b * 0.88, a: bg.a },
        button::Status::Disabled => Color { a: bg.a * 0.45, ..bg },
        _ => bg,
    };
    let fg = if matches!(status, button::Status::Disabled) { Color { a: 0.48, ..fg } } else { fg };
    let line = if matches!(status, button::Status::Hovered) && line.a == 0.0 { Color { a: 0.25, ..a } } else { line };
    button::Style { background: Some(Background::Color(bg)), text_color: fg, border: border(line, 8.0), ..Default::default() }
}

/// Solid inverted primary button (accent fill + high-contrast black/white ink).
pub fn primary(_: &Theme, s: button::Status) -> button::Style {
    let a = accent();
    let fg = on_accent();
    let off = matches!(s, button::Status::Disabled);
    let hover = matches!(s, button::Status::Hovered);
    let pressed = matches!(s, button::Status::Pressed);
    button::Style {
        background: Some(Background::Color(if off { Color { a: 0.35, ..a } } else if pressed { Color { a: 0.82, ..a } } else { a })),
        text_color: if off { Color { a: 0.55, ..fg } } else { fg },
        border: border(if hover { Color::WHITE } else { Color::TRANSPARENT }, 8.0),
        shadow: if hover { iced::Shadow { color: Color { a: 0.42, ..a }, offset: iced::Vector::new(0.0, 0.0), blur_radius: 14.0 } } else { iced::Shadow::default() },
        ..Default::default()
    }
}

pub fn secondary(_: &Theme, s: button::Status) -> button::Style {
    let hover = matches!(s, button::Status::Hovered);
    let pressed = matches!(s, button::Status::Pressed);
    let off = matches!(s, button::Status::Disabled);
    button::Style {
        background: Some(glass_ctrl_bg(hover, pressed)),
        text_color: if off { Color { a: 0.45, ..BONE } } else if hover { Color::WHITE } else { BONE },
        border: border(glass_rim_color(hover, 0.20), 8.0),
        ..Default::default()
    }
}

pub fn danger(_: &Theme, s: button::Status) -> button::Style {
    btn(Color::from_rgba(0.957, 0.247, 0.369, 0.16), DANGER, Color::TRANSPARENT, s)
}

pub fn row_btn(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, s| {
        let a = accent();
        let hover = matches!(s, button::Status::Hovered);
        let pressed = matches!(s, button::Status::Pressed);
        if active {
            button::Style {
                background: Some(Background::Color(Color { a: 0.16, ..a })),
                text_color: Color::WHITE,
                border: border(Color { a: 0.40, ..a }, 8.0),
                ..Default::default()
            }
        } else if pressed {
            button::Style {
                background: Some(Background::Color(glass_level(3, 1.0))),
                text_color: Color::WHITE,
                border: border(Color::TRANSPARENT, 8.0),
                ..Default::default()
            }
        } else if hover {
            button::Style {
                background: Some(Background::Color(glass_level(2, 1.0))),
                text_color: Color::WHITE,
                border: border(Color { a: 0.22, ..a }, 8.0),
                ..Default::default()
            }
        } else {
            button::Style {
                background: None,
                text_color: BONE,
                border: border(Color::TRANSPARENT, 8.0),
                ..Default::default()
            }
        }
    }
}

pub fn input(theme: &Theme, status: text_input::Status) -> text_input::Style {
    let a = accent();
    let mut st = text_input::default(theme, status);
    let disabled = matches!(status, text_input::Status::Disabled);
    st.background = if disabled { Background::Color(glass_level(1, 0.5)) } else { glass_ctrl_bg(false, false) };
    st.border = border(
        match status {
            text_input::Status::Focused { .. } => a,
            text_input::Status::Hovered => glass_rim_color(true, 0.22),
            _ => glass_rim_color(false, 0.18),
        },
        8.0,
    );
    st.value = if disabled { Color { a: 0.5, ..BONE } } else { BONE };
    st.placeholder = DIM;
    st
}

pub fn bold() -> iced::Font {
    iced::Font { weight: iced::font::Weight::Bold, ..iced::Font::DEFAULT }
}

// ---- Play page

pub fn scrim_h(_: &Theme) -> container::Style {
    let g = iced::gradient::Linear::new(iced::Radians(std::f32::consts::FRAC_PI_2))
        .add_stop(0.0, Color::from_rgba(0.0, 0.0, 0.0, 0.72))
        .add_stop(0.55, Color::from_rgba(0.0, 0.0, 0.0, 0.24))
        .add_stop(1.0, Color::from_rgba(0.0, 0.0, 0.0, 0.58));
    container::Style {
        background: Some(Background::Gradient(iced::Gradient::Linear(g))),
        border: Border { radius: 15.0.into(), ..Default::default() },
        ..Default::default()
    }
}

pub fn scrim_v(_: &Theme) -> container::Style {
    let g = iced::gradient::Linear::new(iced::Radians(std::f32::consts::PI))
        .add_stop(0.0, Color::TRANSPARENT)
        .add_stop(0.52, Color::TRANSPARENT)
        .add_stop(1.0, Color::from_rgba(0.0, 0.0, 0.0, 0.68));
    container::Style {
        background: Some(Background::Gradient(iced::Gradient::Linear(g))),
        border: Border { radius: 15.0.into(), ..Default::default() },
        ..Default::default()
    }
}

pub fn pill_live(_: &Theme) -> container::Style {
    container::Style { background: Some(Background::Color(OK)), border: border(Color::TRANSPARENT, 999.0), ..Default::default() }
}

pub fn launch_cta(stop: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, s| {
        let a = if stop { DANGER } else { accent() };
        let fg = if stop { Color::WHITE } else { on_accent() };
        let hover = matches!(s, button::Status::Hovered);
        let pressed = matches!(s, button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if pressed { Color { a: 0.84, ..a } } else { a })),
            text_color: fg,
            border: border(if hover { Color::WHITE } else { Color::TRANSPARENT }, 10.0),
            shadow: if hover { iced::Shadow { color: Color { a: 0.45, ..a }, offset: iced::Vector::new(0.0, 0.0), blur_radius: 16.0 } } else { iced::Shadow::default() },
            ..Default::default()
        }
    }
}

pub fn dock_pill(_: &Theme, s: button::Status) -> button::Style {
    let hover = matches!(s, button::Status::Hovered);
    let pressed = matches!(s, button::Status::Pressed);
    let off = matches!(s, button::Status::Disabled);
    button::Style {
        background: Some(glass_ctrl_bg(hover, pressed)),
        text_color: if hover || pressed { Color::WHITE } else if off { Color { a: 0.45, ..MUTED } } else { BONE },
        border: border(glass_rim_color(hover, 0.20), 9.0),
        ..Default::default()
    }
}

pub fn mini_btn(_: &Theme, s: button::Status) -> button::Style {
    let hover = matches!(s, button::Status::Hovered);
    let pressed = matches!(s, button::Status::Pressed);
    button::Style {
        background: Some(glass_ctrl_bg(hover, pressed)),
        text_color: if hover || pressed { Color::WHITE } else { MUTED },
        border: border(glass_rim_color(hover, 0.18), 7.0),
        ..Default::default()
    }
}

pub fn sec_btn(_: &Theme, s: button::Status) -> button::Style {
    let hover = matches!(s, button::Status::Hovered);
    let pressed = matches!(s, button::Status::Pressed);
    button::Style {
        background: Some(glass_ctrl_bg(hover, pressed)),
        text_color: if hover || pressed { Color::WHITE } else { BONE },
        border: border(glass_rim_color(hover, 0.20), 8.0),
        ..Default::default()
    }
}

#[allow(dead_code)]
pub fn stat_tile(_: &Theme) -> container::Style {
    container::Style {
        background: Some(glass_ctrl_bg(false, false)),
        border: border(glass_rim_color(false, 0.16), 9.0),
        ..Default::default()
    }
}

pub fn tag_chip(_: &Theme) -> container::Style {
    container::Style {
        background: Some(glass_ctrl_bg(false, false)),
        border: border(glass_rim_color(false, 0.16), 7.0),
        ..Default::default()
    }
}

#[allow(dead_code)]
pub fn kind_badge(_: &Theme) -> container::Style {
    let a = accent();
    container::Style { background: Some(Background::Color(Color { a: 0.18, ..a })), border: border(Color::TRANSPARENT, 4.0), ..Default::default() }
}

pub fn live_badge(_: &Theme) -> container::Style {
    container::Style { background: Some(Background::Color(OK)), border: border(Color::TRANSPARENT, 6.0), ..Default::default() }
}

#[allow(dead_code)]
pub fn prof_play(_: &Theme, s: button::Status) -> button::Style {
    let a = accent();
    let fg = on_accent();
    let hover = matches!(s, button::Status::Hovered);
    button::Style {
        background: Some(Background::Color(a)),
        text_color: fg,
        border: border(if hover { Color::WHITE } else { Color::TRANSPARENT }, 9.0),
        shadow: if hover { iced::Shadow { color: Color { a: 0.42, ..a }, offset: iced::Vector::new(0.0, 0.0), blur_radius: 12.0 } } else { iced::Shadow::default() },
        ..Default::default()
    }
}

pub fn card_border(sel: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, s| {
        let a = accent();
        let hover = matches!(s, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: None,
            text_color: BONE,
            border: border(if sel { a } else if hover { glass_rim_color(true, 0.20) } else { glass_rim_color(false, 0.20) }, 14.0),
            ..Default::default()
        }
    }
}

pub fn add_card(_: &Theme, s: button::Status) -> button::Style {
    let a = accent();
    let hover = matches!(s, button::Status::Hovered | button::Status::Pressed);
    button::Style {
        background: Some(glass_ctrl_bg(hover, false)),
        text_color: if hover { a } else { MUTED },
        border: Border { color: if hover { a } else { Color::from_rgba(1.0, 1.0, 1.0, 0.16) }, width: 1.5, radius: 14.0.into() },
        ..Default::default()
    }
}

pub fn hairline(_: &Theme) -> container::Style {
    container::Style { background: Some(Background::Color(HAIRLINE)), ..Default::default() }
}

pub fn pick(theme: &Theme, status: iced::widget::pick_list::Status) -> iced::widget::pick_list::Style {
    let hover = matches!(status, iced::widget::pick_list::Status::Hovered | iced::widget::pick_list::Status::Opened { .. });
    let mut st = iced::widget::pick_list::default(theme, status);
    st.background = glass_ctrl_bg(hover, false);
    st.text_color = BONE;
    st.placeholder_color = MUTED;
    st.handle_color = MUTED;
    st.border = border(if hover { accent() } else { glass_rim_color(false, 0.20) }, 9.0);
    st
}

pub fn dim_rounded(a: f32, radius: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, a))),
        border: Border { radius: radius.into(), ..Default::default() },
        ..Default::default()
    }
}

pub fn plain_btn(_: &Theme, s: button::Status) -> button::Style {
    let off = matches!(s, button::Status::Disabled);
    let hover = matches!(s, button::Status::Hovered);
    let pressed = matches!(s, button::Status::Pressed);
    let k = if off { 0.45 } else { 1.0 };
    button::Style {
        background: Some(glass_ctrl_bg(hover, pressed)),
        text_color: Color { a: k, ..if hover { Color::WHITE } else { BONE } },
        border: border(glass_rim_color(hover, 0.20), 9.0),
        ..Default::default()
    }
}

pub fn ghost_btn(_: &Theme, s: button::Status) -> button::Style {
    let off = matches!(s, button::Status::Disabled);
    let hover = matches!(s, button::Status::Hovered);
    let pressed = matches!(s, button::Status::Pressed);
    button::Style {
        background: if pressed { Some(Background::Color(glass_level(3, 1.0))) } else if hover { Some(Background::Color(glass_level(2, 1.0))) } else { None },
        text_color: if off { Color { a: 0.42, ..MUTED } } else if hover || pressed { Color::WHITE } else { MUTED },
        border: border(Color::TRANSPARENT, 8.0),
        ..Default::default()
    }
}

pub fn btn_primary(_: &Theme, s: button::Status) -> button::Style {
    primary(&penumbra(), s)
}

pub fn btn_danger(_: &Theme, s: button::Status) -> button::Style {
    let off = matches!(s, button::Status::Disabled);
    let a = if off { 0.4 } else if matches!(s, button::Status::Pressed) { 0.85 } else { 1.0 };
    button::Style {
        background: Some(Background::Color(Color { a, ..DANGER })),
        text_color: Color { a: if off { 0.5 } else { 1.0 }, ..Color::WHITE },
        border: border(if matches!(s, button::Status::Hovered) { Color::WHITE } else { Color::TRANSPARENT }, 8.0),
        ..Default::default()
    }
}

pub fn gchip(on: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, s| {
        let a = accent();
        let fg_on = on_accent();
        let off = matches!(s, button::Status::Disabled);
        let hover = matches!(s, button::Status::Hovered);
        let pressed = matches!(s, button::Status::Pressed);
        let k = if off { 0.5 } else { 1.0 };
        let bg = if on {
            Background::Color(Color { a: k, ..a })
        } else {
            glass_ctrl_bg(hover, pressed)
        };
        button::Style {
            background: Some(bg),
            text_color: if on { Color { a: k, ..fg_on } } else { Color { a: k, ..if hover || pressed { Color::WHITE } else { MUTED } } },
            border: border(if on { Color::TRANSPARENT } else { glass_rim_color(hover, 0.18) }, 8.0),
            ..Default::default()
        }
    }
}

pub fn view_btn(on: bool, left: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, s| {
        let hover = matches!(s, button::Status::Hovered | button::Status::Pressed);
        let r = 8.0;
        button::Style {
            background: Some(Background::Color(if on { accent() } else if hover { glass_level(3, 1.0) } else { glass_level(2, 0.9) })),
            text_color: if on { on_accent() } else if hover { Color::WHITE } else { MUTED },
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: if left { iced::border::Radius { top_left: r, bottom_left: r, top_right: 0.0, bottom_right: 0.0 } } else { iced::border::Radius { top_left: 0.0, bottom_left: 0.0, top_right: r, bottom_right: r } },
            },
            ..Default::default()
        }
    }
}

pub fn pill(kind: &'static str, on: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, s| {
        let off = matches!(s, button::Status::Disabled);
        let hover = matches!(s, button::Status::Hovered | button::Status::Pressed);
        let k = if off { 0.45 } else { 1.0 };
        let (bg, txt) = match (on, kind) {
            (true, "warn") => (WARN, Color::BLACK),
            (true, "error") => (DANGER, Color::WHITE),
            (true, _) => (accent(), on_accent()),
            _ => (if hover { glass_level(3, 1.0) } else { glass_level(2, 0.9) }, if hover { Color::WHITE } else { MUTED }),
        };
        button::Style {
            background: Some(Background::Color(Color { a: bg.a * k, ..bg })),
            text_color: Color { a: k, ..txt },
            border: border(Color::TRANSPARENT, 999.0),
            ..Default::default()
        }
    }
}

pub fn ico(c: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style { background: Some(Background::Color(c)), text_color: Some(Color::WHITE), border: border(Color::TRANSPARENT, 10.0), ..Default::default() }
}

pub fn css_color(s: &str) -> Color {
    s.find('#')
        .and_then(|i| s.get(i + 1..i + 7))
        .and_then(|h| u32::from_str_radix(h, 16).ok())
        .map(|v| Color::from_rgb(((v >> 16) & 255) as f32 / 255.0, ((v >> 8) & 255) as f32 / 255.0, (v & 255) as f32 / 255.0))
        .unwrap_or(Color::from_rgb(0.18, 0.42, 0.27))
}

pub fn group_tag(_: &Theme) -> container::Style {
    container::Style { background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.72))), text_color: Some(Color::WHITE), border: border(Color::TRANSPARENT, 6.0), ..Default::default() }
}

pub fn run_dot(_: &Theme) -> container::Style {
    container::Style { background: Some(Background::Color(OK)), border: Border { color: PURE_BLACK, width: 2.0, radius: 99.0.into() }, ..Default::default() }
}

pub fn box2(_: &Theme) -> container::Style {
    container::Style { background: Some(glass_fill_gradient(2)), border: border(Color { a: 0.12, ..glass_glow() }, 10.0), ..Default::default() }
}

pub fn confirm_box(_: &Theme) -> container::Style {
    container::Style { background: Some(Background::Color(Color::from_rgba(0.957, 0.247, 0.369, 0.14))), border: border(Color::from_rgba(0.957, 0.247, 0.369, 0.48), 10.0), ..Default::default() }
}

pub fn diag_bad(_: &Theme) -> container::Style {
    container::Style { background: Some(Background::Color(Color::from_rgba(0.957, 0.247, 0.369, 0.16))), text_color: Some(Color::from_rgb(0.996, 0.792, 0.792)), border: border(Color::TRANSPARENT, 8.0), ..Default::default() }
}

pub fn console_head(_: &Theme) -> container::Style {
    container::Style { background: Some(Background::Color(glass_level(2, 0.96))), ..Default::default() }
}

pub fn srv_badge(online: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(if online { Color { a: 0.20, ..OK } } else { glass_level(3, 0.9) })),
        border: border(Color::TRANSPARENT, 10.0),
        ..Default::default()
    }
}

pub fn vline(_: &Theme) -> container::Style {
    container::Style { background: Some(Background::Color(HAIRLINE)), ..Default::default() }
}

pub fn console_box(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(glass_level(1, 0.96))),
        border: border(Color::TRANSPARENT, 12.0),
        ..Default::default()
    }
}

pub fn search_input(theme: &Theme, status: iced::widget::text_input::Status) -> iced::widget::text_input::Style {
    input(theme, status)
}

pub fn tier(on: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, s| {
        let a = accent();
        let hover = matches!(s, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if on { Color { a: 0.18, ..a } } else if hover { glass_level(3, 1.0) } else { glass_level(2, 0.92) })),
            text_color: BONE,
            border: border(if on { a } else if hover { Color { a: 0.35, ..a } } else { Color::TRANSPARENT }, 10.0),
            ..Default::default()
        }
    }
}

pub fn slider(_: &Theme, status: iced::widget::slider::Status) -> iced::widget::slider::Style {
    let a = accent();
    let g = glass_glow();
    let active = matches!(status, iced::widget::slider::Status::Hovered | iced::widget::slider::Status::Dragged);
    let shape = if is_pill_knob() {
        iced::widget::slider::HandleShape::Rectangle {
            width: if active { 22 } else { 18 },
            border_radius: 999.0.into(),
        }
    } else {
        iced::widget::slider::HandleShape::Circle {
            radius: if active { 10.0 } else { 8.5 },
        }
    };
    iced::widget::slider::Style {
        rail: iced::widget::slider::Rail {
            backgrounds: (Background::Color(a), Background::Color(glass_level(3, 1.0))),
            width: 4.5,
            border: Border { radius: 999.0.into(), ..Default::default() },
        },
        handle: iced::widget::slider::Handle {
            shape,
            background: Background::Color(if active { mix_color(Color::WHITE, a, 0.35) } else { Color::WHITE }),
            border_width: 1.5,
            border_color: if active { a } else { Color { a: 0.72, ..g } },
        },
    }
}

pub fn toggler(_: &Theme, status: iced::widget::toggler::Status) -> iced::widget::toggler::Style {
    let a = accent();
    let g = glass_glow();
    let pill = is_pill_knob();
    let (is_toggled, hovered, disabled) = match status {
        iced::widget::toggler::Status::Active { is_toggled } => (is_toggled, false, false),
        iced::widget::toggler::Status::Hovered { is_toggled } => (is_toggled, true, false),
        iced::widget::toggler::Status::Disabled { is_toggled } => (is_toggled, false, true),
    };
    let bg = if disabled {
        glass_level(2, 0.5)
    } else if is_toggled {
        Color { a: if hovered { 0.92 } else { 0.80 }, ..a }
    } else if hovered {
        glass_level(4, 0.95)
    } else {
        glass_level(3, 0.90)
    };
    let fg = if disabled {
        DIM
    } else if is_toggled {
        Color::WHITE
    } else {
        BONE
    };
    iced::widget::toggler::Style {
        background: Background::Color(bg),
        background_border_width: 1.0,
        background_border_color: if is_toggled {
            Color { a: 0.55, ..a }
        } else {
            Color { a: if hovered { 0.38 } else { 0.20 }, ..g }
        },
        foreground: Background::Color(fg),
        foreground_border_width: 1.0,
        foreground_border_color: Color { a: 0.75, ..g },
        text_color: Some(BONE),
        border_radius: if pill { Some(6.0.into()) } else { None },
        padding_ratio: if pill { 0.14 } else { 0.10 },
    }
}

pub fn gb_box(_: &Theme) -> container::Style {
    container::Style { background: Some(Background::Color(glass_level(3, 0.96))), border: border(Color::TRANSPARENT, 10.0), ..Default::default() }
}

pub fn diag_info(_: &Theme) -> container::Style {
    let a = accent();
    container::Style { background: Some(Background::Color(Color { a: 0.12, ..a })), border: border(Color { a: 0.36, ..a }, 8.0), ..Default::default() }
}

pub fn switch_btn(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, s| {
        let a = accent();
        let fg = on_accent();
        let hover = matches!(s, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: if active {
                Some(Background::Color(a))
            } else if hover {
                Some(Background::Color(Color { a: 0.14, ..glass_glow() }))
            } else {
                None
            },
            text_color: if active { fg } else if hover { Color::WHITE } else { MUTED },
            border: Border { radius: 999.0.into(), ..Default::default() },
            shadow: if active {
                iced::Shadow {
                    color: Color { a: 0.36, ..a },
                    offset: iced::Vector::new(0.0, 2.0),
                    blur_radius: 10.0,
                }
            } else {
                iced::Shadow::default()
            },
            ..Default::default()
        }
    }
}

pub fn deck_dot_btn(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, s| {
        let a = accent();
        let hover = matches!(s, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if active {
                a
            } else if hover {
                Color { a: 0.65, ..a }
            } else {
                Color { a: 0.24, ..glass_glow() }
            })),
            text_color: Color::TRANSPARENT,
            border: Border { radius: 999.0.into(), ..Default::default() },
            shadow: if active {
                iced::Shadow {
                    color: Color { a: 0.55, ..a },
                    offset: iced::Vector::ZERO,
                    blur_radius: 10.0,
                }
            } else {
                iced::Shadow::default()
            },
            ..Default::default()
        }
    }
}

pub fn notch_stop_btn(_: &Theme, s: button::Status) -> button::Style {
    let hover = matches!(s, button::Status::Hovered | button::Status::Pressed);
    button::Style {
        background: Some(Background::Color(if hover { DANGER } else { Color::from_rgba(0.957, 0.247, 0.369, 0.22) })),
        text_color: if hover { Color::WHITE } else { Color::from_rgb8(253, 164, 175) },
        border: Border { radius: 999.0.into(), ..Default::default() },
        ..Default::default()
    }
}

pub fn deck_back_face(sel: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let a = accent();
        container::Style {
            background: Some(glass_fill_gradient(2)),
            border: border(if sel { a } else { glass_rim_color(false, 0.24) }, 16.0),
            shadow: iced::Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, 0.50),
                offset: iced::Vector::new(0.0, 14.0),
                blur_radius: 36.0,
            },
            ..Default::default()
        }
    }
}
