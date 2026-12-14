//! Penumbra look: deep obsidian field, hairline borders, bone text, cyan beacon.
use iced::widget::{button, container, text_input};
use iced::{Background, Border, Color, Theme};

pub const OBSIDIAN: Color = Color::from_rgb(0.031, 0.039, 0.063); // #080a10
#[allow(dead_code)]
pub const SURFACE: Color = Color::from_rgb(0.063, 0.075, 0.106); // #10131b
pub const SURFACE_HI: Color = Color::from_rgb(0.094, 0.110, 0.149); // #181c26
pub const HAIRLINE: Color = Color::from_rgb(0.133, 0.157, 0.208); // #222835
pub const BONE: Color = Color::from_rgb(0.953, 0.945, 0.922); // #f3f1eb
pub const MUTED: Color = Color::from_rgb(0.690, 0.725, 0.800); // #b0b9cc
pub const DIM: Color = Color::from_rgb(0.467, 0.510, 0.604); // #77829a
pub const CYAN: Color = Color::from_rgb(0.220, 0.741, 0.973); // #38bdf8
pub const DANGER: Color = Color::from_rgb(0.957, 0.247, 0.369); // #f43f5e
pub const WARN: Color = Color::from_rgb(0.984, 0.749, 0.141); // #fbbf24
pub const OK: Color = Color::from_rgb(0.204, 0.827, 0.600); // #34d399
pub const BORDER_HI: Color = Color { r: 0.910, g: 0.898, b: 0.863, a: 0.28 };

pub fn penumbra() -> Theme {
    Theme::custom(
        "Penumbra".to_string(),
        iced::theme::Palette {
            background: OBSIDIAN,
            text: BONE,
            primary: CYAN,
            success: OK,
            warning: Color::from_rgb(0.96, 0.78, 0.30),
            danger: DANGER,
        },
    )
}

fn border(color: Color, radius: f32) -> Border {
    Border { color, width: 1.0, radius: radius.into() }
}

pub const EDGE: Color = Color { r: 1.0, g: 1.0, b: 1.0, a: 0.105 };
pub const INDIGO: Color = Color::from_rgb(0.388, 0.400, 0.945); // #6366f1

fn vgrad(top: Color, bottom: Color) -> Background {
    Background::Gradient(iced::Gradient::Linear(iced::gradient::Linear::new(iced::Radians(std::f32::consts::PI)).add_stop(0.0, top).add_stop(1.0, bottom)))
}

/// Diagonal accent gradient (cyan to indigo) used by primary actions.
pub fn accent_bg() -> Background {
    Background::Gradient(iced::Gradient::Linear(
        iced::gradient::Linear::new(iced::Radians(std::f32::consts::FRAC_PI_4 * 3.0)).add_stop(0.0, CYAN).add_stop(1.0, INDIGO),
    ))
}

/// A raised glass card: deep gradient with a soft edge.
pub fn panel(_: &Theme) -> container::Style {
    container::Style {
        background: Some(vgrad(Color::from_rgba(0.075, 0.094, 0.149, 0.96), Color::from_rgba(0.047, 0.063, 0.102, 0.98))),
        border: border(EDGE, 14.0),
        ..Default::default()
    }
}

/// A smaller inner tile inside a card.
pub fn tile(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color { r: 1.0, g: 1.0, b: 1.0, a: 0.045 })),
        border: border(EDGE, 10.0),
        ..Default::default()
    }
}

pub fn chip(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color { r: 1.0, g: 1.0, b: 1.0, a: 0.06 })),
        border: border(EDGE, 999.0),
        ..Default::default()
    }
}

pub fn chip_accent(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.22, 0.74, 0.97, 0.16))),
        border: border(Color::from_rgba(0.22, 0.74, 0.97, 0.55), 999.0),
        ..Default::default()
    }
}

pub fn bar(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.047, 0.063, 0.102, 0.9))),
        border: border(EDGE, 12.0),
        ..Default::default()
    }
}

pub fn toast(ok: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| {
        let c = if ok { Color::from_rgb(0.20, 0.83, 0.60) } else { DANGER };
        container::Style {
            background: Some(Background::Color(Color::from_rgb(0.055, 0.075, 0.12))),
            border: Border { color: c, width: 1.0, radius: 10.0.into() },
            shadow: iced::Shadow { color: Color::from_rgba(0.0, 0.0, 0.0, 0.5), offset: iced::Vector::new(0.0, 6.0), blur_radius: 18.0 },
            ..Default::default()
        }
    }
}

pub fn scrim(_: &Theme) -> container::Style {
    container::Style { background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.62))), ..Default::default() }
}

pub fn dot(c: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style { background: Some(Background::Color(c)), border: Border { radius: 999.0.into(), ..Default::default() }, ..Default::default() }
}

/// Banner behind an instance card: a dusk gradient picked from the instance id.
#[allow(dead_code)]
pub fn banner_bg(seed: &str) -> impl Fn(&Theme) -> container::Style {
    let h = seed.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
    let (a, b) = match h % 4 {
        0 => (Color::from_rgb(0.13, 0.09, 0.27), Color::from_rgb(0.86, 0.36, 0.33)), // dusk
        1 => (Color::from_rgb(0.17, 0.11, 0.07), Color::from_rgb(0.85, 0.62, 0.30)), // desert
        2 => (Color::from_rgb(0.05, 0.13, 0.25), Color::from_rgb(0.28, 0.62, 0.78)), // ocean
        _ => (Color::from_rgb(0.07, 0.17, 0.14), Color::from_rgb(0.40, 0.72, 0.45)), // meadow
    };
    let dim = |c: Color, k: f32| Color::from_rgb(c.r * k, c.g * k, c.b * k);
    let (a, b) = (dim(a, 0.8), dim(b, 0.5));
    move |_| container::Style { background: Some(vgrad(a, b)), border: border(EDGE, 10.0), ..Default::default() }
}

pub fn rail(_: &Theme) -> container::Style {
    container::Style {
        background: Some(vgrad(Color::from_rgba(0.075, 0.094, 0.149, 0.96), Color::from_rgba(0.047, 0.063, 0.102, 0.98))),
        border: border(EDGE, 18.0),
        ..Default::default()
    }
}

/// A dock button: icon over a small label. Active = accent gradient.
pub fn dock_btn(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, s| {
        let mut st = button::Style { background: None, text_color: MUTED, border: border(Color::TRANSPARENT, 12.0), ..Default::default() };
        if active {
            st.background = Some(accent_bg());
            st.text_color = Color::WHITE;
            st.shadow = iced::Shadow { color: Color::from_rgba(0.22, 0.74, 0.97, 0.35), offset: iced::Vector::new(0.0, 2.0), blur_radius: 14.0 };
        } else if matches!(s, button::Status::Hovered | button::Status::Pressed) {
            st.background = Some(Background::Color(Color { r: 1.0, g: 1.0, b: 1.0, a: 0.07 }));
            st.text_color = BONE;
        }
        st
    }
}

pub fn pill_btn(_: &Theme, s: button::Status) -> button::Style {
    let hover = matches!(s, button::Status::Hovered | button::Status::Pressed);
    button::Style {
        background: Some(Background::Color(Color { r: 1.0, g: 1.0, b: 1.0, a: if hover { 0.10 } else { 0.05 } })),
        text_color: if hover { BONE } else { MUTED },
        border: border(EDGE, 10.0),
        ..Default::default()
    }
}

pub fn banner(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.95, 0.35, 0.40, 0.14))),
        border: border(Color::from_rgba(0.95, 0.35, 0.40, 0.5), 8.0),
        ..Default::default()
    }
}

pub fn info(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::from_rgba(0.22, 0.74, 0.97, 0.12))),
        border: border(Color::from_rgba(0.22, 0.74, 0.97, 0.45), 8.0),
        ..Default::default()
    }
}

fn btn(bg: Color, fg: Color, line: Color, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => Color { r: (bg.r + 0.05).min(1.0), g: (bg.g + 0.05).min(1.0), b: (bg.b + 0.06).min(1.0), a: bg.a },
        button::Status::Pressed => Color { r: bg.r * 0.9, g: bg.g * 0.9, b: bg.b * 0.9, a: bg.a },
        button::Status::Disabled => Color { a: bg.a * 0.45, ..bg },
        _ => bg,
    };
    let fg = if matches!(status, button::Status::Disabled) { Color { a: 0.5, ..fg } } else { fg };
    button::Style { background: Some(Background::Color(bg)), text_color: fg, border: border(line, 8.0), ..Default::default() }
}

pub fn primary(_: &Theme, s: button::Status) -> button::Style {
    let mut st = btn(CYAN, Color::WHITE, Color::TRANSPARENT, s);
    st.background = Some(accent_bg());
    if matches!(s, button::Status::Hovered) {
        st.shadow = iced::Shadow { color: Color::from_rgba(0.22, 0.74, 0.97, 0.45), offset: iced::Vector::new(0.0, 0.0), blur_radius: 16.0 };
    }
    if matches!(s, button::Status::Disabled) {
        st.text_color = Color { a: 0.55, ..Color::WHITE };
    }
    st
}
pub fn secondary(_: &Theme, s: button::Status) -> button::Style {
    btn(SURFACE_HI, BONE, HAIRLINE, s)
}
pub fn danger(_: &Theme, s: button::Status) -> button::Style {
    btn(Color::from_rgba(0.95, 0.35, 0.40, 0.18), DANGER, Color::from_rgba(0.95, 0.35, 0.40, 0.55), s)
}
/// Left-rail / list row.
pub fn row_btn(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, s| {
        if active {
            btn(Color::from_rgba(0.22, 0.74, 0.97, 0.14), CYAN, Color::from_rgba(0.22, 0.74, 0.97, 0.5), s)
        } else {
            btn(Color::TRANSPARENT, BONE, Color::TRANSPARENT, s)
        }
    }
}

pub fn input(theme: &Theme, status: text_input::Status) -> text_input::Style {
    let mut st = text_input::default(theme, status);
    st.background = Background::Color(OBSIDIAN);
    st.border = border(
        if matches!(status, text_input::Status::Focused { .. }) { CYAN } else { HAIRLINE },
        8.0,
    );
    st.value = BONE;
    st.placeholder = MUTED;
    st
}

pub fn bold() -> iced::Font {
    iced::Font { weight: iced::font::Weight::Bold, ..iced::Font::DEFAULT }
}

/// Dark-to-clear wash laid over a hero image so text stays readable.
#[allow(dead_code)]
pub fn hero_wash(_: &Theme) -> container::Style {
    let g = iced::gradient::Linear::new(iced::Radians(std::f32::consts::FRAC_PI_2))
        .add_stop(0.0, Color::from_rgba(0.03, 0.04, 0.07, 0.94))
        .add_stop(0.55, Color::from_rgba(0.03, 0.04, 0.07, 0.72))
        .add_stop(1.0, Color::from_rgba(0.03, 0.04, 0.07, 0.40));
    container::Style { background: Some(Background::Gradient(iced::Gradient::Linear(g))), border: border(EDGE, 16.0), ..Default::default() }
}

#[allow(dead_code)]
pub fn label_caps(_: &Theme) -> container::Style {
    container::Style::default()
}

// ---- Play page (ported 1:1 from app.css)
pub fn hero_frame(_: &Theme) -> container::Style {
    container::Style {
        background: Some(vgrad(Color::from_rgba(0.075, 0.094, 0.149, 0.94), Color::from_rgba(0.047, 0.063, 0.102, 0.97))),
        border: border(BORDER_HI, 18.0),
        ..Default::default()
    }
}

/// linear-gradient(100deg, .92 -> .54 @56% -> .84)
pub fn scrim_h(_: &Theme) -> container::Style {
    let g = iced::gradient::Linear::new(iced::Radians(std::f32::consts::FRAC_PI_2))
        .add_stop(0.0, Color::from_rgba(0.031, 0.039, 0.063, 0.92))
        .add_stop(0.56, Color::from_rgba(0.039, 0.055, 0.094, 0.54))
        .add_stop(1.0, Color::from_rgba(0.031, 0.039, 0.063, 0.84));
    container::Style { background: Some(Background::Gradient(iced::Gradient::Linear(g))), ..Default::default() }
}

/// linear-gradient(180deg, white .04 -> clear @28% -> .78)
pub fn scrim_v(_: &Theme) -> container::Style {
    let g = iced::gradient::Linear::new(iced::Radians(std::f32::consts::PI))
        .add_stop(0.0, Color::from_rgba(1.0, 1.0, 1.0, 0.04))
        .add_stop(0.28, Color::TRANSPARENT)
        .add_stop(1.0, Color::from_rgba(0.031, 0.039, 0.063, 0.78));
    container::Style { background: Some(Background::Gradient(iced::Gradient::Linear(g))), ..Default::default() }
}

pub fn pill_live(_: &Theme) -> container::Style {
    container::Style { background: Some(Background::Color(OK)), border: border(Color::TRANSPARENT, 999.0), ..Default::default() }
}

pub fn launch_cta(stop: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, s| {
        let hover = matches!(s, button::Status::Hovered);
        button::Style {
            background: Some(if stop { Background::Color(DANGER) } else { accent_bg() }),
            text_color: Color::WHITE,
            border: border(Color { r: 0.910, g: 0.898, b: 0.863, a: if hover { 0.6 } else { 0.34 } }, 12.0),
            ..Default::default()
        }
    }
}

pub fn dock_pill(_: &Theme, s: button::Status) -> button::Style {
    let hover = matches!(s, button::Status::Hovered | button::Status::Pressed);
    let off = matches!(s, button::Status::Disabled);
    button::Style {
        background: Some(Background::Color(if hover { Color::from_rgba(0.075, 0.094, 0.149, 0.92) } else { Color::from_rgba(0.039, 0.051, 0.086, 0.72) })),
        text_color: if hover { BONE } else if off { Color { a: 0.45, ..MUTED } } else { MUTED },
        border: border(if hover { BORDER_HI } else { EDGE }, 8.0),
        ..Default::default()
    }
}

/// Small bordered button on the panel2 fill (Change Skin / Reset).
pub fn mini_btn(_: &Theme, s: button::Status) -> button::Style {
    let hover = matches!(s, button::Status::Hovered | button::Status::Pressed);
    button::Style {
        background: Some(Background::Color(Color { r: 1.0, g: 1.0, b: 1.0, a: 0.055 })),
        text_color: if hover { BONE } else { MUTED },
        border: border(if hover { CYAN } else { EDGE }, 6.0),
        ..Default::default()
    }
}

/// Section-header button ("Manage All").
pub fn sec_btn(_: &Theme, s: button::Status) -> button::Style {
    let hover = matches!(s, button::Status::Hovered | button::Status::Pressed);
    button::Style {
        background: Some(vgrad(Color::from_rgba(0.075, 0.094, 0.149, 0.94), Color::from_rgba(0.047, 0.063, 0.102, 0.97))),
        text_color: BONE,
        border: border(if hover { CYAN } else { EDGE }, 7.0),
        ..Default::default()
    }
}

pub fn avatar_card(_: &Theme) -> container::Style {
    container::Style { background: Some(Background::Color(Color::from_rgba(0.043, 0.055, 0.094, 0.88))), border: border(EDGE, 14.0), ..Default::default() }
}

pub fn stat_tile(_: &Theme) -> container::Style {
    container::Style { background: Some(Background::Color(Color { r: 1.0, g: 1.0, b: 1.0, a: 0.055 })), border: border(EDGE, 8.0), ..Default::default() }
}

pub fn tag_chip(_: &Theme) -> container::Style {
    container::Style { background: Some(Background::Color(Color::from_rgba(0.055, 0.075, 0.125, 0.86))), border: border(EDGE, 6.0), ..Default::default() }
}

pub fn kind_badge(_: &Theme) -> container::Style {
    container::Style { background: Some(Background::Color(Color::from_rgba(0.22, 0.74, 0.97, 0.18))), border: border(Color::TRANSPARENT, 4.0), ..Default::default() }
}

pub fn live_badge(_: &Theme) -> container::Style {
    container::Style { background: Some(Background::Color(OK)), border: border(Color::TRANSPARENT, 6.0), ..Default::default() }
}

pub fn prof_play(_: &Theme, s: button::Status) -> button::Style {
    let hover = matches!(s, button::Status::Hovered);
    button::Style { background: Some(Background::Color(if hover { Color::from_rgb(0.33, 0.78, 0.98) } else { CYAN })), text_color: Color::WHITE, border: border(Color::TRANSPARENT, 9.0), ..Default::default() }
}

pub fn card_border(sel: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, s| {
        let hover = matches!(s, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: None,
            text_color: BONE,
            border: border(if sel { CYAN } else if hover { BORDER_HI } else { EDGE }, 14.0),
            ..Default::default()
        }
    }
}

pub fn add_card(_: &Theme, s: button::Status) -> button::Style {
    let hover = matches!(s, button::Status::Hovered | button::Status::Pressed);
    button::Style {
        background: None,
        text_color: if hover { CYAN } else { MUTED },
        border: Border { color: if hover { CYAN } else { BORDER_HI }, width: 1.5, radius: 12.0.into() },
        ..Default::default()
    }
}

pub fn hairline(_: &Theme) -> container::Style {
    container::Style { background: Some(Background::Color(EDGE)), ..Default::default() }
}

pub fn pick(theme: &Theme, status: iced::widget::pick_list::Status) -> iced::widget::pick_list::Style {
    let mut st = iced::widget::pick_list::default(theme, status);
    st.background = Background::Color(Color::from_rgb(0.055, 0.075, 0.125)); // --panel-solid #0e1320
    st.text_color = BONE;
    st.placeholder_color = MUTED;
    st.handle_color = MUTED;
    st.border = border(if matches!(status, iced::widget::pick_list::Status::Hovered | iced::widget::pick_list::Status::Opened { .. }) { BORDER_HI } else { EDGE }, 10.0);
    st
}

/// Flat panel-coloured veil that stands in for CSS `opacity` on a background image.
pub fn dim(a: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style { background: Some(Background::Color(Color::from_rgba(0.055, 0.075, 0.125, a))), ..Default::default() }
}

// ---- Instances page (ported from app.css: .btn .gchip .view-btn .pill .tile .details .console)
fn white(a: f32) -> Color {
    Color { r: 1.0, g: 1.0, b: 1.0, a }
}

/// `.btn`
pub fn plain_btn(_: &Theme, s: button::Status) -> button::Style {
    let hover = matches!(s, button::Status::Hovered | button::Status::Pressed);
    let off = matches!(s, button::Status::Disabled);
    let k = if off { 0.45 } else { 1.0 };
    let (a, b) = if hover { (0.20, 0.09) } else { (0.13, 0.05) };
    button::Style {
        background: Some(vgrad(white(a * k), white(b * k))),
        text_color: Color { a: k, ..BONE },
        border: border(if hover { BORDER_HI } else { EDGE }, 10.0),
        ..Default::default()
    }
}

/// `.btn.ghost`
pub fn ghost_btn(_: &Theme, s: button::Status) -> button::Style {
    let hover = matches!(s, button::Status::Hovered | button::Status::Pressed);
    button::Style {
        background: if hover { Some(Background::Color(white(0.055))) } else { None },
        text_color: if hover { BONE } else { MUTED },
        border: border(if hover { EDGE } else { Color::TRANSPARENT }, 10.0),
        ..Default::default()
    }
}

/// `.btn.primary` / `.btn.danger` with the real 10px radius
pub fn btn_primary(_: &Theme, s: button::Status) -> button::Style {
    let hover = matches!(s, button::Status::Hovered | button::Status::Pressed);
    let off = matches!(s, button::Status::Disabled);
    button::Style {
        background: Some(accent_bg()),
        text_color: Color { a: if off { 0.45 } else { 1.0 }, ..Color::WHITE },
        border: border(Color { r: 0.910, g: 0.898, b: 0.863, a: if hover { 0.56 } else { 0.32 } }, 10.0),
        ..Default::default()
    }
}

pub fn btn_danger(_: &Theme, s: button::Status) -> button::Style {
    let off = matches!(s, button::Status::Disabled);
    button::Style {
        background: Some(Background::Color(Color { a: if off { 0.45 } else { 1.0 }, ..DANGER })),
        text_color: Color { a: if off { 0.45 } else { 1.0 }, ..Color::WHITE },
        border: border(DANGER, 10.0),
        ..Default::default()
    }
}

/// `.gchip`
pub fn gchip(on: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, s| {
        let hover = matches!(s, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(if on { Background::Color(Color::from_rgba(0.22 * 0.16 + 0.055 * 0.84, 0.74 * 0.16 + 0.075 * 0.84, 0.97 * 0.16 + 0.125 * 0.84, 1.0)) } else { vgrad(Color::from_rgba(0.075, 0.094, 0.149, 0.94), Color::from_rgba(0.047, 0.063, 0.102, 0.97)) }),
            text_color: if on || hover { BONE } else { MUTED },
            border: border(if on { Color { r: 0.910, g: 0.898, b: 0.863, a: 0.36 } } else if hover { BORDER_HI } else { EDGE }, 10.0),
            ..Default::default()
        }
    }
}

/// `.view-btn`
pub fn view_btn(on: bool, left: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, s| {
        let hover = matches!(s, button::Status::Hovered | button::Status::Pressed);
        let r = 10.0;
        button::Style {
            background: Some(Background::Color(if on { white(0.11) } else { Color::from_rgba(0.06, 0.08, 0.13, 0.95) })),
            text_color: if on || hover { BONE } else { MUTED },
            border: Border {
                color: EDGE,
                width: 1.0,
                radius: if left { iced::border::Radius { top_left: r, bottom_left: r, top_right: 0.0, bottom_right: 0.0 } } else { iced::border::Radius { top_left: 0.0, bottom_left: 0.0, top_right: r, bottom_right: r } },
            },
            ..Default::default()
        }
    }
}

/// `.pill` (+ .warn / .error when on)
pub fn pill(kind: &'static str, on: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, s| {
        let hover = matches!(s, button::Status::Hovered | button::Status::Pressed);
        let (txt, bd) = match (on, kind) {
            (true, "warn") => (WARN, WARN),
            (true, "error") => (DANGER, DANGER),
            (true, _) => (BONE, Color { r: 0.910, g: 0.898, b: 0.863, a: 0.36 }),
            _ => (if hover { BONE } else { MUTED }, if hover { BORDER_HI } else { EDGE }),
        };
        button::Style {
            background: Some(Background::Color(if on && kind == "info" { Color::from_rgba(0.22 * 0.18 + 0.047 * 0.82, 0.74 * 0.18 + 0.063 * 0.82, 0.97 * 0.18 + 0.102 * 0.82, 0.95) } else if hover { white(0.11) } else { white(0.055) })),
            text_color: txt,
            border: border(bd, 999.0),
            ..Default::default()
        }
    }
}

/// `.ico` colour swatch behind the initials
pub fn ico(c: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style { background: Some(Background::Color(c)), text_color: Some(Color::WHITE), border: border(Color::TRANSPARENT, 10.0), ..Default::default() }
}

/// First `#rrggbb` in a CSS-ish string, else the default green.
pub fn css_color(s: &str) -> Color {
    s.find('#')
        .and_then(|i| s.get(i + 1..i + 7))
        .and_then(|h| u32::from_str_radix(h, 16).ok())
        .map(|v| Color::from_rgb(((v >> 16) & 255) as f32 / 255.0, ((v >> 8) & 255) as f32 / 255.0, (v & 255) as f32 / 255.0))
        .unwrap_or(Color::from_rgb(0.18, 0.42, 0.27))
}

/// `.tile-group`
pub fn group_tag(_: &Theme) -> container::Style {
    container::Style { background: Some(Background::Color(Color::from_rgba(0.024, 0.039, 0.078, 0.68))), text_color: Some(Color::WHITE), border: border(white(0.14), 6.0), ..Default::default() }
}

/// green running dot (`.dot`)
pub fn run_dot(_: &Theme) -> container::Style {
    container::Style { background: Some(Background::Color(OK)), border: Border { color: Color::from_rgb(0.055, 0.075, 0.125), width: 2.0, radius: 99.0.into() }, ..Default::default() }
}

/// `.instance-summary`, `.srv-mini-card`, `.status`, `.console .head`
pub fn box2(_: &Theme) -> container::Style {
    container::Style { background: Some(Background::Color(white(0.055))), border: border(EDGE, 10.0), ..Default::default() }
}

pub fn confirm_box(_: &Theme) -> container::Style {
    container::Style { background: Some(Background::Color(Color::from_rgba(0.957 * 0.12 + 0.07, 0.247 * 0.12 + 0.08, 0.369 * 0.12 + 0.11, 1.0))), border: border(Color::from_rgba(0.957, 0.247, 0.369, 0.45), 10.0), ..Default::default() }
}

pub fn diag_bad(_: &Theme) -> container::Style {
    container::Style { background: Some(Background::Color(Color::from_rgba(0.957 * 0.14 + 0.07, 0.247 * 0.14 + 0.08, 0.369 * 0.14 + 0.11, 1.0))), text_color: Some(Color::from_rgb(0.996, 0.792, 0.792)), ..Default::default() }
}

pub fn console_head(_: &Theme) -> container::Style {
    container::Style { background: Some(Background::Color(Color::from_rgb(0.09, 0.105, 0.145))), ..Default::default() }
}

pub fn srv_badge(online: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(if online { Color::from_rgb(0.204 * 0.22 + 0.055 * 0.78, 0.827 * 0.22 + 0.075 * 0.78, 0.6 * 0.22 + 0.125 * 0.78) } else { white(0.055) })),
        border: border(Color::TRANSPARENT, 10.0),
        ..Default::default()
    }
}

pub fn vline(_: &Theme) -> container::Style {
    container::Style { background: Some(Background::Color(EDGE)), ..Default::default() }
}

pub fn console_box(_: &Theme) -> container::Style {
    container::Style {
        background: Some(vgrad(Color::from_rgba(0.075, 0.094, 0.149, 0.94), Color::from_rgba(0.047, 0.063, 0.102, 0.97))),
        border: border(EDGE, 14.0),
        ..Default::default()
    }
}

pub fn search_input(theme: &Theme, status: iced::widget::text_input::Status) -> iced::widget::text_input::Style {
    let mut s = input(theme, status);
    s.background = Background::Color(Color::from_rgba(0.024, 0.031, 0.055, 0.78));
    s
}

/// `.tier` card of the FPS Booster: accent border + tint when selected.
pub fn tier(on: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, s| {
        let hover = matches!(s, button::Status::Hovered | button::Status::Pressed);
        let (bg, bc) = if on {
            (Color::from_rgba(0.22, 0.74, 0.97, 0.13), CYAN)
        } else if hover {
            (white(0.11), BORDER_HI)
        } else {
            (white(0.055), EDGE)
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: BONE,
            border: Border { color: bc, width: 1.0, radius: 10.0.into() },
            ..Default::default()
        }
    }
}

/// `.ram-slider`: accent filled rail and a white handle.
pub fn slider(_: &Theme, _: iced::widget::slider::Status) -> iced::widget::slider::Style {
    iced::widget::slider::Style {
        rail: iced::widget::slider::Rail { backgrounds: (Background::Color(CYAN), Background::Color(white(0.1))), width: 4.0, border: Border { radius: 2.0.into(), ..Default::default() } },
        handle: iced::widget::slider::Handle { shape: iced::widget::slider::HandleShape::Circle { radius: 9.0 }, background: Background::Color(Color::WHITE), border_width: 0.0, border_color: Color::TRANSPARENT },
    }
}

/// `.ram-gb-box`
pub fn gb_box(_: &Theme) -> container::Style {
    container::Style { background: Some(Background::Color(Color::from_rgb(0.055, 0.075, 0.125))), border: border(EDGE, 10.0), ..Default::default() }
}

/// `.fps-diag`: accent-tinted info strip.
pub fn diag_info(_: &Theme) -> container::Style {
    container::Style { background: Some(Background::Color(Color::from_rgba(0.22, 0.74, 0.97, 0.09))), border: border(Color::from_rgba(0.22, 0.74, 0.97, 0.35), 10.0), ..Default::default() }
}
