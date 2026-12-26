//! Pure OLED black (#000000) glassmorphism theme with two independent live-customizable colors:
//! 1. Element / Accent color (`accent()`) — active controls, buttons, dock bar, cursor glow.
//! 2. Glass Glow / Rim color (`glass_glow()`) — faded opposite-corner rim highlights, diagonal glass sheen, and ambient orb rims.
use iced::widget::{button, container, text_input};
use iced::{Background, Border, Color, Element, Length, Theme};
use std::sync::atomic::{AtomicU8, Ordering};

/// Quick accent presets for the element/accent color selector.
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

// Default element accent: crisp Cyan (#38bdf8)
static ACC_R: AtomicU8 = AtomicU8::new(0x38);
static ACC_G: AtomicU8 = AtomicU8::new(0xbd);
static ACC_B: AtomicU8 = AtomicU8::new(0xf8);

// Default glass glow / rim highlight: crisp White (#ffffff)
static GLOW_R: AtomicU8 = AtomicU8::new(0xff);
static GLOW_G: AtomicU8 = AtomicU8::new(0xff);
static GLOW_B: AtomicU8 = AtomicU8::new(0xff);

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

/// Diagonal glassmorphism fill gradient: darkened bottom-left fading smoothly to a lighter lit tone at top-right.
pub fn glass_fill_gradient(depth: u8) -> Background {
    let g = glass_glow();
    let (dark_base, mid_base, light_base, dark_a, light_a, tint_amt) = match depth {
        0 => (0.012, 0.045, 0.095, 0.80, 0.62, 0.10),
        1 => (0.018, 0.062, 0.132, 0.86, 0.66, 0.12),
        _ => (0.028, 0.082, 0.165, 0.90, 0.72, 0.13),
    };
    let dark = Color::from_rgba(dark_base, dark_base, dark_base + 0.004, dark_a);
    let mid = Color::from_rgba(
        mid_base + g.r * (tint_amt * 0.35),
        mid_base + g.g * (tint_amt * 0.35),
        mid_base + g.b * (tint_amt * 0.35),
        (dark_a + light_a) * 0.5,
    );
    let lit = Color::from_rgba(
        (light_base + g.r * tint_amt).min(1.0),
        (light_base + g.g * tint_amt).min(1.0),
        (light_base + g.b * tint_amt).min(1.0),
        light_a,
    );
    let grad = iced::gradient::Linear::new(iced::Radians(std::f32::consts::FRAC_PI_4))
        .add_stop(0.0, dark)
        .add_stop(0.52, mid)
        .add_stop(1.0, lit);
    Background::Gradient(iced::Gradient::Linear(grad))
}

/// 1px opposite-corner faded rim gradient (`bottom-left` and `top-right` bright glow fading cleanly to transparent in the middle).
pub fn glass_rim_bg() -> Background {
    let g = glass_glow();
    let bright = Color { a: 0.72, ..g };
    let soft = Color { a: 0.14, ..g };
    let fade = Color { a: 0.03, ..g };
    let grad = iced::gradient::Linear::new(iced::Radians(std::f32::consts::FRAC_PI_4))
        .add_stop(0.0, bright)
        .add_stop(0.20, soft)
        .add_stop(0.50, fade)
        .add_stop(0.80, soft)
        .add_stop(1.0, bright);
    Background::Gradient(iced::Gradient::Linear(grad))
}

/// Wraps content in a genuine dual-corner glowing glassmorphism frame (razor-sharp 1px faded opposite-corner rim + diagonal dark-to-light fill).
pub fn glass_frame<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    pad: impl Into<iced::Padding>,
    radius: f32,
) -> Element<'a, M> {
    let inner_r = (radius - 1.0).max(1.0);
    let inner = container(content)
        .padding(pad)
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(glass_fill_gradient(1)),
            border: Border { radius: inner_r.into(), ..Default::default() },
            ..Default::default()
        });
    container(inner)
        .padding(1)
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(glass_rim_bg()),
            border: Border { radius: radius.into(), ..Default::default() },
            ..Default::default()
        })
        .into()
}

/// Same as `glass_frame`, filling both width and height (for sidebars and detail panes).
pub fn glass_frame_fill<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    pad: impl Into<iced::Padding>,
    radius: f32,
) -> Element<'a, M> {
    let inner_r = (radius - 1.0).max(1.0);
    let inner = container(content)
        .padding(pad)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(glass_fill_gradient(1)),
            border: Border { radius: inner_r.into(), ..Default::default() },
            ..Default::default()
        });
    container(inner)
        .padding(1)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(glass_rim_bg()),
            border: Border { radius: radius.into(), ..Default::default() },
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

/// Stepped pure-neutral dark surfaces above true OLED black (`#000000`).
/// Each nested layer steps cleanly lighter than its parent with zero blue/white frost.
pub fn glass_level(level: u8, alpha: f32) -> Color {
    let v = match level {
        0 => 0.0,   // #000000 pure black canvas
        1 => 0.043, // #0b0b0b panel / card
        2 => 0.078, // #141414 nested tile / box
        3 => 0.118, // #1e1e1e chip / idle control
        _ => 0.165, // #2a2a2a hover lift
    };
    Color::from_rgba(v, v, v, alpha)
}

pub const PURE_BLACK: Color = Color::BLACK;
pub const BONE: Color = Color::from_rgb(0.95, 0.95, 0.95);
pub const MUTED: Color = Color::from_rgb(0.64, 0.64, 0.66);
pub const DIM: Color = Color::from_rgb(0.42, 0.42, 0.45);
pub const HAIRLINE: Color = Color::from_rgb(0.145, 0.145, 0.155);
pub const CYAN: Color = Color::from_rgb(0.220, 0.741, 0.973);
pub const DANGER: Color = Color::from_rgb(0.957, 0.247, 0.369);
pub const WARN: Color = Color::from_rgb(0.984, 0.749, 0.141);
pub const OK: Color = Color::from_rgb(0.204, 0.827, 0.600);

pub fn penumbra() -> Theme {
    Theme::custom(
        "SM OLED".to_string(),
        iced::theme::Palette {
            background: PURE_BLACK,
            text: BONE,
            primary: accent(),
            success: OK,
            warning: WARN,
            danger: DANGER,
        },
    )
}

fn border(color: Color, radius: f32) -> Border {
    Border { color, width: 1.0, radius: radius.into() }
}

pub fn accent_bg() -> Background {
    Background::Color(accent())
}

/// Layer 1 — diagonal smoky glass panel with crisp subtle rim.
pub fn panel(_: &Theme) -> container::Style {
    container::Style {
        background: Some(glass_fill_gradient(1)),
        border: border(Color { a: 0.18, ..glass_glow() }, 14.0),
        ..Default::default()
    }
}

/// Layer 2 — nested glass tile (distinctly lighter diagonal tone).
pub fn tile(_: &Theme) -> container::Style {
    container::Style {
        background: Some(glass_fill_gradient(2)),
        border: border(Color { a: 0.14, ..glass_glow() }, 10.0),
        ..Default::default()
    }
}

/// Layer 3 — subtle pill/chip (distinctly lighter than tile, borderless).
pub fn chip(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(glass_level(3, 0.95))),
        border: border(Color::TRANSPARENT, 999.0),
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
        background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.78))),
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

/// Diagonal glassmorphism fill for buttons, chips, pills, and inputs.
pub fn glass_ctrl_bg(hover: bool, pressed: bool) -> Background {
    let g = glass_glow();
    let (da, la, base_d, base_l, tint) = if pressed {
        (0.92, 0.80, 0.015, 0.095, 0.12)
    } else if hover {
        (0.84, 0.72, 0.030, 0.165, 0.18)
    } else {
        (0.76, 0.56, 0.018, 0.118, 0.12)
    };
    let dark = Color::from_rgba(base_d, base_d, base_d + 0.005, da);
    let lit = Color::from_rgba(
        (base_l + g.r * tint).min(1.0),
        (base_l + g.g * tint).min(1.0),
        (base_l + g.b * tint).min(1.0),
        la,
    );
    let grad = iced::gradient::Linear::new(iced::Radians(std::f32::consts::FRAC_PI_4))
        .add_stop(0.0, dark)
        .add_stop(1.0, lit);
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

/// Dock button: classy translucent glass hover/active lift; active uses subtle accent glass + indicator bar.
pub fn dock_btn(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, s| {
        let a = accent();
        let hover = matches!(s, button::Status::Hovered);
        let pressed = matches!(s, button::Status::Pressed);
        if active {
            button::Style {
                background: Some(Background::Gradient(iced::Gradient::Linear(
                    iced::gradient::Linear::new(iced::Radians(std::f32::consts::FRAC_PI_4))
                        .add_stop(0.0, Color { a: 0.08, ..a })
                        .add_stop(1.0, Color { a: 0.24, ..a }),
                ))),
                text_color: Color::WHITE,
                border: border(Color { a: 0.36, ..a }, 10.0),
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
        .add_stop(0.0, Color::from_rgba(0.0, 0.0, 0.0, 0.94))
        .add_stop(0.56, Color::from_rgba(0.0, 0.0, 0.0, 0.58))
        .add_stop(1.0, Color::from_rgba(0.0, 0.0, 0.0, 0.88));
    container::Style {
        background: Some(Background::Gradient(iced::Gradient::Linear(g))),
        border: Border { radius: 15.0.into(), ..Default::default() },
        ..Default::default()
    }
}

pub fn scrim_v(_: &Theme) -> container::Style {
    let g = iced::gradient::Linear::new(iced::Radians(std::f32::consts::PI))
        .add_stop(0.0, Color::TRANSPARENT)
        .add_stop(0.45, Color::TRANSPARENT)
        .add_stop(1.0, Color::from_rgba(0.0, 0.0, 0.0, 0.84));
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

pub fn kind_badge(_: &Theme) -> container::Style {
    let a = accent();
    container::Style { background: Some(Background::Color(Color { a: 0.18, ..a })), border: border(Color::TRANSPARENT, 4.0), ..Default::default() }
}

pub fn live_badge(_: &Theme) -> container::Style {
    container::Style { background: Some(Background::Color(OK)), border: border(Color::TRANSPARENT, 6.0), ..Default::default() }
}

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
        background: Some(Background::Color(if hover { glass_level(2, 0.85) } else { glass_level(1, 0.6) })),
        text_color: if hover { a } else { MUTED },
        border: Border { color: if hover { a } else { Color::TRANSPARENT }, width: 1.0, radius: 12.0.into() },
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
    let active = matches!(status, iced::widget::slider::Status::Hovered | iced::widget::slider::Status::Dragged);
    iced::widget::slider::Style {
        rail: iced::widget::slider::Rail { backgrounds: (Background::Color(a), Background::Color(glass_level(3, 1.0))), width: 4.0, border: Border { radius: 2.0.into(), ..Default::default() } },
        handle: iced::widget::slider::Handle {
            shape: iced::widget::slider::HandleShape::Circle { radius: if active { 10.0 } else { 9.0 } },
            background: Background::Color(if active { a } else { Color::WHITE }),
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
        },
    }
}

pub fn gb_box(_: &Theme) -> container::Style {
    container::Style { background: Some(Background::Color(glass_level(3, 0.96))), border: border(Color::TRANSPARENT, 10.0), ..Default::default() }
}

pub fn diag_info(_: &Theme) -> container::Style {
    let a = accent();
    container::Style { background: Some(Background::Color(Color { a: 0.12, ..a })), border: border(Color { a: 0.36, ..a }, 8.0), ..Default::default() }
}
