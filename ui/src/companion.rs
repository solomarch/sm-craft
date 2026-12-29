//! Pure-Rust 3D Articulated Minecraft Companion Engine (Iced 0.14 Mesh::Solid renderer).
//! Supports:
//! - Normalized 64x64 & legacy 64x32 skins (mirrors right limbs -> left limbs automatically, repairs blank limbs, renders overlay armor/hat/jacket/sleeves)
//! - Borderless Hero stage with orbit drag, click-to-wave, cursor tracking, random habits, hover-Ready, and Launch-Cheer
//! - Full-window Live Mode (`Off | On`) with 3D perspective depth layering (`Behind` cards vs `Front` / `Notch` / `Cursor`)
//! - Autonomous interactions synced with real widget bounds: edge climbing, mantling, sitting/kicking legs on Deck cards, card bumping, peeking/waving behind cards, leaping onto the top running `#notch`, cursor pickup/pendulum swing/shake panic/throw physics, hover high-five sparks, click-to-catch ripples, and natural idle auto-return climb back into Hero station.

use crate::theme;
use iced::advanced::graphics::color;
use iced::advanced::graphics::mesh::{self, Indexed, Mesh, SolidVertex2D};
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::{self, Tree};
use iced::advanced::{Clipboard, Shell, Widget};
use iced::{Color, Element, Event, Length, Point, Rectangle, Size, Transformation};
use std::cell::RefCell;
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

const HAKA_PNG: &[u8] = include_bytes!("../assets/haka.png");

const CAM_Z: f32 = 140.0;
const CAM_Y: f32 = 14.0;
const TARGET_Y: f32 = -2.0;
const ROAM_FOV_DEG: f32 = 42.0;
const ROAM_FLOOR_Y: f32 = -34.0;
const CARD_Z: f32 = -46.0;
const ROAM_SCALE: f32 = 0.76;
const CHAR_H: f32 = 32.0 * ROAM_SCALE;
const AUTO_RETURN_IDLE_SECS: f32 = 90.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderLayer {
    Behind,
    Front,
}

#[derive(Debug, Clone)]
pub enum TargetKind {
    Hero,
    HeroStage,
    DeckCard { idx: usize, id: String, active: bool },
    #[allow(dead_code)]
    Notch,
}

#[derive(Debug, Clone)]
pub struct TrackedCard {
    pub idx: usize,
    pub id: String,
    pub active: bool,
    pub rect: Rectangle,
}

#[derive(Debug, Clone, Default)]
pub struct LayoutSnapshot {
    pub window: Size,
    pub hero: Option<Rectangle>,
    pub hero_stage: Option<Rectangle>,
    pub notch: Option<Rectangle>,
    pub cards: Vec<TrackedCard>,
}

/// Normalized 64x64 Minecraft skin texture pixels (straight RGBA, top-to-bottom).
#[derive(Clone)]
pub struct SkinTex {
    px: Arc<Vec<[u8; 4]>>, // 64 * 64
}

impl SkinTex {
    pub fn default_haka() -> Self {
        Self::from_png_bytes(HAKA_PNG).unwrap_or_else(|| SkinTex {
            px: Arc::new(vec![[220, 220, 230, 255]; 64 * 64]),
        })
    }

    pub fn from_png_bytes(bytes: &[u8]) -> Option<Self> {
        let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png).ok()?.to_rgba8();
        let w = img.width();
        let h = img.height();
        if w != 64 || (h != 64 && h != 32) {
            return None;
        }
        let mut buf = vec![[0u8; 4]; 64 * 64];
        for y in 0..h.min(64) {
            for x in 0..64 {
                buf[(y * 64 + x) as usize] = img.get_pixel(x, y).0;
            }
        }
        if h <= 32 {
            let flip_rect = |buf: &mut Vec<[u8; 4]>, sx: usize, sy: usize, sw: usize, sh: usize, dx: usize, dy: usize| {
                for ry in 0..sh {
                    for rx in 0..sw {
                        let p = buf[(sy + ry) * 64 + (sx + rx)];
                        buf[(dy + ry) * 64 + (dx + sw - 1 - rx)] = p;
                    }
                }
            };
            // Mirror Right Leg (0..16, 16..32) -> Left Leg (16..32, 48..64)
            flip_rect(&mut buf, 4, 16, 4, 4, 20, 48);
            flip_rect(&mut buf, 8, 16, 4, 4, 24, 48);
            flip_rect(&mut buf, 0, 20, 4, 12, 24, 52);
            flip_rect(&mut buf, 4, 20, 4, 12, 20, 52);
            flip_rect(&mut buf, 8, 20, 4, 12, 16, 52);
            flip_rect(&mut buf, 12, 20, 4, 12, 28, 52);
            // Mirror Right Arm (40..56, 16..32) -> Left Arm (32..48, 48..64)
            flip_rect(&mut buf, 44, 16, 4, 4, 36, 48);
            flip_rect(&mut buf, 48, 16, 4, 4, 40, 48);
            flip_rect(&mut buf, 40, 20, 4, 12, 40, 52);
            flip_rect(&mut buf, 44, 20, 4, 12, 36, 52);
            flip_rect(&mut buf, 48, 20, 4, 12, 32, 52);
            flip_rect(&mut buf, 52, 20, 4, 12, 44, 52);
        } else {
            let has_alpha_in = |b: &[[u8; 4]], rx: usize, ry: usize, rw: usize, rh: usize| -> bool {
                for yy in ry..ry + rh {
                    for xx in rx..rx + rw {
                        if b[yy * 64 + xx][3] > 10 {
                            return true;
                        }
                    }
                }
                false
            };
            let copy_rect = |b: &mut Vec<[u8; 4]>, sx: usize, sy: usize, sw: usize, sh: usize, dx: usize, dy: usize| {
                for ry in 0..sh {
                    for rx in 0..sw {
                        b[(dy + ry) * 64 + (dx + rx)] = b[(sy + ry) * 64 + (sx + rx)];
                    }
                }
            };
            if !has_alpha_in(&buf, 16, 52, 16, 12) {
                copy_rect(&mut buf, 0, 16, 16, 16, 16, 48);
            }
            if !has_alpha_in(&buf, 32, 52, 16, 12) {
                copy_rect(&mut buf, 40, 16, 16, 16, 32, 48);
            }
        }
        Some(SkinTex { px: Arc::new(buf) })
    }

    #[inline]
    fn sample(&self, u: usize, v: usize) -> [u8; 4] {
        self.px[(v.min(63)) * 64 + u.min(63)]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Habit {
    Idle,
    Wave,
    LookAround,
    Stretch,
    FootTap,
    InspectHand,
    Ready,
    Cheer,
}

const RANDOM_HABITS: [Habit; 6] = [
    Habit::Idle,
    Habit::Wave,
    Habit::LookAround,
    Habit::Stretch,
    Habit::FootTap,
    Habit::InspectHand,
];

#[derive(Debug, Clone, Copy, Default)]
struct RigPose {
    px: f32,
    py: f32,
    pz: f32,
    p_rot_x: f32,
    p_rot_y: f32,
    p_rot_z: f32,
    w_x: f32,
    w_y: f32,
    w_z: f32,
    h_x: f32,
    h_y: f32,
    h_z: f32,
    r_sh_x: f32,
    r_sh_y: f32,
    r_sh_z: f32,
    r_el_x: f32,
    l_sh_x: f32,
    l_sh_y: f32,
    l_sh_z: f32,
    l_el_x: f32,
    r_hip_x: f32,
    r_hip_z: f32,
    r_knee_x: f32,
    l_hip_x: f32,
    l_hip_z: f32,
    l_knee_x: f32,
}

impl RigPose {
    fn empty() -> Self {
        Self { py: 12.0, ..Default::default() }
    }

    fn lerp_towards(&mut self, t: &Self, a: f32) {
        let l = |cur: &mut f32, dst: f32| *cur += (dst - *cur) * a;
        l(&mut self.px, t.px);
        l(&mut self.py, t.py);
        l(&mut self.pz, t.pz);
        l(&mut self.p_rot_x, t.p_rot_x);
        l(&mut self.p_rot_y, t.p_rot_y);
        l(&mut self.p_rot_z, t.p_rot_z);
        l(&mut self.w_x, t.w_x);
        l(&mut self.w_y, t.w_y);
        l(&mut self.w_z, t.w_z);
        l(&mut self.h_x, t.h_x);
        l(&mut self.h_y, t.h_y);
        l(&mut self.h_z, t.h_z);
        l(&mut self.r_sh_x, t.r_sh_x);
        l(&mut self.r_sh_y, t.r_sh_y);
        l(&mut self.r_sh_z, t.r_sh_z);
        l(&mut self.r_el_x, t.r_el_x);
        l(&mut self.l_sh_x, t.l_sh_x);
        l(&mut self.l_sh_y, t.l_sh_y);
        l(&mut self.l_sh_z, t.l_sh_z);
        l(&mut self.l_el_x, t.l_el_x);
        l(&mut self.r_hip_x, t.r_hip_x);
        l(&mut self.r_hip_z, t.r_hip_z);
        l(&mut self.r_knee_x, t.r_knee_x);
        l(&mut self.l_hip_x, t.l_hip_x);
        l(&mut self.l_hip_z, t.l_hip_z);
        l(&mut self.l_knee_x, t.l_knee_x);
    }

    fn auto_ground(mut self) -> Self {
        self.py = leg_len(self.r_hip_x, self.r_knee_x).max(leg_len(self.l_hip_x, self.l_knee_x));
        self
    }
}

fn leg_len(hip_x_deg: f32, knee_x_deg: f32) -> f32 {
    let h = hip_x_deg.to_radians();
    let k = knee_x_deg.to_radians();
    6.0 * h.cos() + 6.0 * (h + k).cos()
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a).max(1e-5)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn shortest_angle(from: f32, to: f32) -> f32 {
    let mut d = (to - from) % TAU;
    if d > PI {
        d -= TAU;
    }
    if d < -PI {
        d += TAU;
    }
    d
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WalkerMode {
    Roam,
    Jog,
    Peek,
    Hop,
    TapCard,
    Catch,
    Climb,
    Mantle,
    SitCard,
    StandCard,
    TestJump,
    JumpPrep,
    LandStand,
    SitNotch,
    ArcJump,
    ReturnJumpGrab,
    Grabbed,
    CursorHang,
    Thrown,
    HighFive,
    Idle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NextAction {
    Idle,
    Peek,
    Hop,
    TapCard,
    Catch,
    Climb,
    ReturnJumpGrab,
}

#[derive(Debug, Clone)]
struct JumpArc {
    from_x: f32,
    from_y: f32,
    from_z: f32,
    to_x: f32,
    to_y: f32,
    to_z: f32,
    arc_h: f32,
    end_mode: WalkerMode,
    end_card_idx: Option<usize>,
    end_notch: bool,
}

#[derive(Debug, Clone)]
struct PendingJump {
    to_x: f32,
    to_y: f32,
    to_z: f32,
    arc_h: f32,
    dur: f32,
    end_mode: WalkerMode,
    end_card_idx: Option<usize>,
    end_notch: bool,
}

#[derive(Debug, Clone)]
struct EffectRing {
    spark: bool,
    x: f32,
    y: f32,
    born: Instant,
    life_secs: f32,
}

#[derive(Clone)]
struct WorldRect {
    left: f32,
    right: f32,
    cx: f32,
    top: f32,
    bot: f32,
}

#[derive(Clone)]
struct HeroWorldTarget {
    station_x: f32,
    station_y: f32,
    rect: WorldRect,
}

struct Walker {
    mode: WalkerMode,
    next_action: NextAction,
    peek_side: f32,
    x: f32,
    y: f32,
    z: f32,
    hop_y: f32,
    yaw: f32,
    speed: f32,
    max_speed: f32,
    stride_phase: f32,
    state_time: f32,
    state_dur: f32,
    target_x: f32,
    target_z: f32,
    has_target: bool,
    layer: RenderLayer,
    focused_card_idx: Option<usize>,
    focused_hero: bool,
    bumped_card: bool,
    climb_start_y: f32,
    mantle_start_x: f32,
    jump: Option<JumpArc>,
    pending_jump: Option<PendingJump>,
}

pub struct CompanionState {
    skin: SkinTex,
    pub live: bool,
    pub launch_hovered: bool,
    orbiting_hero: bool,
    orbit_drag_moved: bool,
    orbit_last_x: f32,
    hero_yaw: f32,
    hero_target_yaw: f32,
    habit: Habit,
    next_habit_at: Instant,
    forced_habit: Option<(Habit, Instant)>,
    hero_pose: RigPose,
    roam_pose: RigPose,
    walker: Walker,
    last_step: Instant,
    last_interact: Instant,
    cursor_wx: f32,
    cursor_wy: f32,
    cursor_active_until: Instant,
    catching_click: bool,
    last_pointer: Point,
    idle_cursor_time: f32,
    is_dragging_char: bool,
    drag_vx: f32,
    drag_vy: f32,
    last_drag_at: Instant,
    last_drag_wx: f32,
    last_drag_wy: f32,
    grab_cursor: Point,
    roll_z: f32,
    roll_vel: f32,
    shake_level: f32,
    throw_vx: f32,
    throw_vy: f32,
    throw_bounced: bool,
    cursor_hang_cooldown: Instant,
    hi_five_cooldown: Instant,
    hi_five_target_y: f32,
    hi_five_side: f32,
    hi_five_sparked: bool,
    action_count: u32,
    rng_seed: u32,
    effects: Vec<EffectRing>,
    pub layout: Rc<RefCell<LayoutSnapshot>>,
    bump_until: Rc<RefCell<std::collections::HashMap<String, Instant>>>,
    pub playground_isolated: bool,
    pub status_toast: Option<String>,
}

impl CompanionState {
    pub fn new() -> Self {
        let now = Instant::now();
        Self {
            skin: SkinTex::default_haka(),
            live: false,
            launch_hovered: false,
            orbiting_hero: false,
            orbit_drag_moved: false,
            orbit_last_x: 0.0,
            hero_yaw: -0.32,
            hero_target_yaw: -0.32,
            habit: Habit::Wave,
            next_habit_at: now + std::time::Duration::from_millis(3400),
            forced_habit: None,
            hero_pose: RigPose::empty(),
            roam_pose: RigPose::empty(),
            walker: Walker {
                mode: WalkerMode::Idle,
                next_action: NextAction::Idle,
                peek_side: 1.0,
                x: -24.0,
                y: ROAM_FLOOR_Y,
                z: 22.0,
                hop_y: 0.0,
                yaw: 0.35,
                speed: 0.0,
                max_speed: 28.0,
                stride_phase: 0.0,
                state_time: 0.0,
                state_dur: 1.6,
                target_x: 0.0,
                target_z: 20.0,
                has_target: false,
                layer: RenderLayer::Front,
                focused_card_idx: None,
                focused_hero: false,
                bumped_card: false,
                climb_start_y: ROAM_FLOOR_Y,
                mantle_start_x: 0.0,
                jump: None,
                pending_jump: None,
            },
            last_step: now,
            last_interact: now,
            cursor_wx: 0.0,
            cursor_wy: 10.0,
            cursor_active_until: now,
            catching_click: false,
            last_pointer: Point::new(640.0, 400.0),
            idle_cursor_time: 0.0,
            is_dragging_char: false,
            drag_vx: 0.0,
            drag_vy: 0.0,
            last_drag_at: now,
            last_drag_wx: 0.0,
            last_drag_wy: 0.0,
            grab_cursor: Point::new(640.0, 400.0),
            roll_z: 0.0,
            roll_vel: 0.0,
            shake_level: 0.0,
            throw_vx: 0.0,
            throw_vy: 0.0,
            throw_bounced: false,
            cursor_hang_cooldown: now,
            hi_five_cooldown: now,
            hi_five_target_y: 300.0,
            hi_five_side: -1.0,
            hi_five_sparked: false,
            action_count: 0,
            rng_seed: 0x1337_BEEF,
            effects: Vec::new(),
            layout: Rc::new(RefCell::new(LayoutSnapshot::default())),
            bump_until: Rc::new(RefCell::new(std::collections::HashMap::new())),
            playground_isolated: true,
            status_toast: None,
        }
    }

    fn rand_f32(&mut self) -> f32 {
        self.rng_seed = self.rng_seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.rng_seed as f32) / 4_294_967_296.0
    }

    pub fn set_skin_png(&mut self, bytes: &[u8]) -> bool {
        if let Some(tex) = SkinTex::from_png_bytes(bytes) {
            self.skin = tex;
            true
        } else {
            false
        }
    }

    pub fn reset_default_skin(&mut self) {
        self.skin = SkinTex::default_haka();
    }

    pub fn trigger_cheer(&mut self, secs: f32) {
        let now = Instant::now();
        self.forced_habit = Some((Habit::Cheer, now + std::time::Duration::from_secs_f32(secs)));
        if self.live && !matches!(self.walker.mode, WalkerMode::Grabbed | WalkerMode::Thrown) {
            if let Some(n) = self.notch_target(CARD_Z) {
                if self.rand_f32() < 0.65 {
                    self.start_arc_jump(n.cx, n.bot - 25.0, CARD_Z, 8.0, 0.74, WalkerMode::SitNotch, None, true);
                    return;
                }
            }
            self.walker.has_target = false;
            self.walker.speed = 0.0;
            self.walker.mode = WalkerMode::Hop;
            self.walker.state_time = 0.0;
            self.walker.state_dur = 1.05;
        }
    }

    pub fn trigger_wave(&mut self, secs: f32) {
        self.forced_habit = Some((Habit::Wave, Instant::now() + std::time::Duration::from_secs_f32(secs)));
    }

    pub fn set_live(&mut self, on: bool) {
        if self.live == on {
            return;
        }
        let now = Instant::now();
        self.live = on;
        self.last_interact = now;
        self.is_dragging_char = false;
        self.orbiting_hero = false;
        self.roll_z = 0.0;
        self.roll_vel = 0.0;
        self.shake_level = 0.0;
        if on {
            if let Some(hw) = self.hero_target(CARD_Z) {
                self.walker.x = hw.station_x;
                self.walker.y = hw.station_y;
                self.walker.z = CARD_Z;
                self.walker.yaw = self.hero_yaw;
                self.start_arc_jump(hw.station_x - 16.0, ROAM_FLOOR_Y, 18.0, 8.0, 0.78, WalkerMode::Hop, None, false);
            } else {
                self.walker.x = -24.0;
                self.walker.y = ROAM_FLOOR_Y;
                self.walker.z = 22.0;
                self.choose_next_action();
            }
            self.status_toast = Some("Live Mode ON — drag, climb cards & Notch".into());
        } else {
            self.walker.has_target = false;
            self.walker.jump = None;
            self.walker.pending_jump = None;
            self.trigger_wave(2.0);
        }
    }

    pub fn on_card_selected(&mut self, inst_idx: usize) {
        self.last_interact = Instant::now();
        if !self.live {
            return;
        }
        let cards = self.card_targets(CARD_Z);
        let pick = cards.iter().find(|(c, _)| c.idx == inst_idx).or_else(|| cards.iter().find(|(c, _)| c.active));
        if let Some((c, wr)) = pick {
            let side = if self.walker.x < wr.cx { -1.0 } else { 1.0 };
            let edge_x = if side < 0.0 { wr.left - 2.6 } else { wr.right + 2.6 };
            if matches!(self.walker.mode, WalkerMode::SitCard | WalkerMode::StandCard | WalkerMode::TestJump | WalkerMode::JumpPrep | WalkerMode::LandStand) {
                self.queue_card_jump(wr.cx, wr.top - 4.9, CARD_Z, 7.0, 0.72, WalkerMode::LandStand, Some(c.idx), false);
            } else if matches!(self.walker.mode, WalkerMode::SitNotch | WalkerMode::Climb | WalkerMode::Mantle) {
                self.start_arc_jump(wr.cx, wr.top - 4.9, CARD_Z, 7.0, 0.72, WalkerMode::LandStand, Some(c.idx), false);
            } else {
                self.go_to(edge_x, CARD_Z, WalkerMode::Jog, NextAction::Climb, side, Some(c.idx), false);
            }
        }
    }

    pub fn trigger_return_home(&mut self) {
        if !self.live || matches!(self.walker.mode, WalkerMode::ReturnJumpGrab | WalkerMode::Grabbed) {
            return;
        }
        let Some(hw) = self.hero_target(CARD_Z) else {
            self.set_live(false);
            return;
        };
        self.walker.jump = None;
        self.walker.pending_jump = None;
        let approach_x = hw.station_x;
        let approach_z = CARD_Z + 12.0;
        if self.walker.y > ROAM_FLOOR_Y + 4.0 {
            self.start_arc_jump(approach_x, ROAM_FLOOR_Y, approach_z, 8.0, 0.72, WalkerMode::ReturnJumpGrab, None, false);
        } else {
            self.go_to(approach_x, approach_z, WalkerMode::Jog, NextAction::ReturnJumpGrab, 1.0, None, true);
        }
    }

    pub fn is_card_bumped(&self, key: &str) -> bool {
        let now = Instant::now();
        self.bump_until.borrow().get(key).is_some_and(|&until| now < until)
    }

    fn bump_key(&self, key: &str) {
        self.bump_until.borrow_mut().insert(key.to_string(), Instant::now() + std::time::Duration::from_millis(380));
    }

    fn win_size(&self) -> (f32, f32) {
        let snap = self.layout.borrow();
        (snap.window.width.max(960.0), snap.window.height.max(640.0))
    }

    fn screen_to_world_at_z(&self, sx: f32, sy: f32, z: f32) -> (f32, f32) {
        let (w, h) = self.win_size();
        let d = (CAM_Z - z).max(20.0);
        let hh = d * (ROAM_FOV_DEG * 0.5).to_radians().tan();
        let hw = hh * (w / h);
        let axis_y = CAM_Y + (TARGET_Y - CAM_Y) * (d / CAM_Z);
        (((sx / w) * 2.0 - 1.0) * hw, axis_y + (0.5 - sy / h) * (hh * 2.0))
    }

    fn rect_to_world(&self, r: Rectangle, z: f32) -> WorldRect {
        let (left, top) = self.screen_to_world_at_z(r.x, r.y, z);
        let (right, bot) = self.screen_to_world_at_z(r.x + r.width, r.y + r.height, z);
        WorldRect {
            left,
            right,
            cx: (left + right) * 0.5,
            top,
            bot,
        }
    }

    fn card_targets(&self, z: f32) -> Vec<(TrackedCard, WorldRect)> {
        let (w, _) = self.win_size();
        let snap = self.layout.borrow().clone();
        snap.cards
            .into_iter()
            .filter(|c| c.rect.width > 12.0 && c.rect.x + c.rect.width > 96.0 && c.rect.x < w - 16.0)
            .map(|c| {
                let wr = self.rect_to_world(c.rect, z);
                (c, wr)
            })
            .collect()
    }

    fn hero_target(&self, z: f32) -> Option<HeroWorldTarget> {
        let snap = self.layout.borrow().clone();
        let hr = snap.hero?;
        let sr = snap.hero_stage.unwrap_or(hr);
        let wr = self.rect_to_world(hr, z);
        let (sx, sy) = self.screen_to_world_at_z(sr.x + sr.width * 0.5, sr.y + sr.height - 12.0, z);
        Some(HeroWorldTarget {
            station_x: sx,
            station_y: sy,
            rect: wr,
        })
    }

    fn notch_target(&self, z: f32) -> Option<WorldRect> {
        let nr = self.layout.borrow().notch?;
        if nr.width < 12.0 {
            return None;
        }
        Some(self.rect_to_world(nr, z))
    }

    fn screen_to_floor_target(&self, sx: f32, sy: f32) -> (f32, f32) {
        let (w, h) = self.win_size();
        let nx = (sx / w) * 2.0 - 1.0;
        let ny = ((sy / h - 0.12) / 0.85).clamp(0.0, 1.0);
        let tz = (-62.0 + ny * 96.0).clamp(-62.0, 34.0);
        let d = CAM_Z - tz;
        let hw = d * (ROAM_FOV_DEG * 0.5).to_radians().tan() * (w / h);
        ((nx * hw * 0.88).clamp(-hw + 14.0, hw - 14.0), tz)
    }

    pub fn char_screen_rect(&self) -> Rectangle {
        let (w, h) = self.win_size();
        let d = (CAM_Z - self.walker.z).max(20.0);
        let hh = d * (ROAM_FOV_DEG * 0.5).to_radians().tan();
        let hw = hh * (w / h);
        let axis_y = CAM_Y + (TARGET_Y - CAM_Y) * (d / CAM_Z);
        let base_y = self.walker.y + self.walker.hop_y;
        let sx = (self.walker.x / hw * 0.5 + 0.5) * w;
        let sy_bot = (0.5 - (base_y - axis_y) / (hh * 2.0)) * h;
        let sy_top = (0.5 - (base_y + CHAR_H - axis_y) / (hh * 2.0)) * h;
        let ch = (sy_bot - sy_top).max(36.0);
        let half_w = (ch * 0.40).max(26.0);
        Rectangle::new(
            Point::new(sx - half_w, sy_top - 16.0),
            Size::new(half_w * 2.0, ch + 30.0),
        )
    }

    /// Normalized `(0..1)` screen-space targets for the deep-blue GPU wave shader:
    /// 1) `model_interact = [u, v, strength, motion]` (Hero stage or live roaming model)
    /// 2) `profile_interact = [cx_u, cy_u, half_w_u, half_h_u]` (active Profile Deck card)
    pub fn shader_targets(&self) -> ([f32; 4], [f32; 4]) {
        let (w, h) = self.win_size();
        let w = w.max(1.0);
        let h = h.max(1.0);
        let snap = self.layout.borrow();

        let model = if self.live {
            let cr = self.char_screen_rect();
            let u = ((cr.x + cr.width * 0.5) / w).clamp(0.0, 1.0);
            let v = ((cr.y + cr.height * 0.56) / h).clamp(0.0, 1.0);
            let jumping = self.walker.jump.is_some() || self.is_dragging_char;
            let motion = (self.walker.speed / 28.0).clamp(0.0, 1.35)
                + if jumping { 0.65 } else { 0.18 };
            let strength = if jumping { 1.45 } else { 1.15 };
            [u, v, strength, motion.min(1.8)]
        } else if let Some(sr) = snap.hero_stage {
            let u = ((sr.x + sr.width * 0.5) / w).clamp(0.0, 1.0);
            let v = ((sr.y + sr.height * 0.52) / h).clamp(0.0, 1.0);
            let yaw_delta = (self.hero_target_yaw - self.hero_yaw).abs().min(1.0);
            let active_boost = if self.launch_hovered || self.orbiting_hero || self.forced_habit.is_some() {
                0.45
            } else {
                0.0
            };
            let motion = 0.22 + yaw_delta * 0.75 + active_boost;
            [u, v, 0.95 + active_boost * 0.6, motion]
        } else {
            [0.0; 4]
        };

        let profile = snap
            .cards
            .iter()
            .find(|c| c.active && c.rect.width > 12.0 && c.rect.height > 12.0)
            .or_else(|| snap.cards.iter().find(|c| c.rect.width > 12.0 && c.rect.height > 12.0))
            .map(|c| {
                let cx = ((c.rect.x + c.rect.width * 0.5) / w).clamp(0.0, 1.0);
                let cy = ((c.rect.y + c.rect.height * 0.5) / h).clamp(0.0, 1.0);
                let hw = (c.rect.width * 0.5 / w).clamp(0.01, 0.5);
                let hh = (c.rect.height * 0.5 / h).clamp(0.01, 0.5);
                [cx, cy, hw, hh]
            })
            .unwrap_or([0.0; 4]);

        (model, profile)
    }

    pub fn handle_pointer_moved(&mut self, pos: Point) {
        let now = Instant::now();
        self.last_pointer = pos;
        if self.orbiting_hero && !self.live {
            let dx = pos.x - self.orbit_last_x;
            if dx.abs() > 2.0 {
                self.orbit_drag_moved = true;
            }
            self.hero_target_yaw += dx * 0.015;
            self.orbit_last_x = pos.x;
            return;
        }
        if !self.live {
            return;
        }
        self.idle_cursor_time = 0.0;
        let (wx, wy) = self.screen_to_world_at_z(pos.x, pos.y, self.walker.z);
        self.cursor_wx = wx;
        self.cursor_wy = wy;
        self.cursor_active_until = now + std::time::Duration::from_millis(2600);

        if matches!(self.walker.mode, WalkerMode::Grabbed | WalkerMode::CursorHang) {
            self.last_interact = now;
            self.grab_cursor = pos;
            let dtm = now.duration_since(self.last_drag_at).as_secs_f32().max(0.008);
            let ivx = ((wx - self.last_drag_wx) / dtm).clamp(-280.0, 280.0);
            let ivy = ((wy - self.last_drag_wy) / dtm).clamp(-280.0, 280.0);
            self.drag_vx = self.drag_vx * 0.45 + ivx * 0.55;
            self.drag_vy = self.drag_vy * 0.45 + ivy * 0.55;
            self.last_drag_wx = wx;
            self.last_drag_wy = wy;
            self.last_drag_at = now;
            let spd = self.drag_vx.hypot(self.drag_vy);
            self.shake_level = self.shake_level.max((spd / 120.0).clamp(0.0, 1.0));
            if self.walker.mode == WalkerMode::CursorHang && spd > 210.0 && self.walker.state_time > 0.35 {
                self.release_thrown(self.drag_vx * 0.75, self.drag_vy * 0.5 + 35.0);
            }
            return;
        }

        let busy = matches!(
            self.walker.mode,
            WalkerMode::Climb
                | WalkerMode::Mantle
                | WalkerMode::StandCard
                | WalkerMode::TestJump
                | WalkerMode::JumpPrep
                | WalkerMode::LandStand
                | WalkerMode::SitCard
                | WalkerMode::ArcJump
                | WalkerMode::SitNotch
                | WalkerMode::Catch
                | WalkerMode::Thrown
                | WalkerMode::HighFive
                | WalkerMode::ReturnJumpGrab
        );
        if !self.catching_click && !busy {
            let (fx, fz) = self.screen_to_floor_target(pos.x, pos.y);
            let dist = (fx - self.walker.x).hypot(fz - self.walker.z);
            if dist > 18.0 {
                let m = if dist > 52.0 { WalkerMode::Jog } else { WalkerMode::Roam };
                self.go_to(fx, fz, m, NextAction::Idle, 1.0, None, false);
            }
        }
    }

    pub fn handle_pointer_pressed(&mut self, pos: Point, modal_open: bool) {
        self.last_interact = Instant::now();
        if modal_open {
            return;
        }
        if !self.live {
            if let Some(sr) = self.layout.borrow().hero_stage {
                let char_box = Rectangle::new(Point::new(sr.x, sr.y), Size::new(sr.width, (sr.height - 34.0).max(40.0)));
                if char_box.contains(pos) {
                    self.orbiting_hero = true;
                    self.orbit_drag_moved = false;
                    self.orbit_last_x = pos.x;
                }
            }
            return;
        }

        if self.walker.mode == WalkerMode::CursorHang {
            self.release_thrown(self.drag_vx * 0.7, (self.drag_vy * 0.4).max(40.0));
            return;
        }

        // Ignore rail & interactive UI cards unless hitting Haka directly in Front/Notch layer
        if pos.x <= 104.0 {
            return;
        }
        let snap = self.layout.borrow().clone();
        if snap.notch.is_some_and(|r| r.contains(pos)) && self.walker.mode != WalkerMode::SitNotch {
            return;
        }

        if self.walker.layer != RenderLayer::Behind && self.char_screen_rect().contains(pos) {
            self.start_cursor_grab(pos, false);
            return;
        }

        let over_ui = snap.hero.is_some_and(|r| r.contains(pos)) || snap.cards.iter().any(|c| c.rect.contains(pos));
        if over_ui {
            return;
        }

        // Open dark sky / canvas click -> ripple ring + run/jump to catch!
        self.effects.push(EffectRing {
            spark: false,
            x: pos.x,
            y: pos.y,
            born: Instant::now(),
            life_secs: 0.44,
        });
        let (fx, fz) = self.screen_to_floor_target(pos.x, pos.y);
        self.catching_click = true;
        if matches!(
            self.walker.mode,
            WalkerMode::Climb
                | WalkerMode::Mantle
                | WalkerMode::StandCard
                | WalkerMode::TestJump
                | WalkerMode::JumpPrep
                | WalkerMode::LandStand
                | WalkerMode::SitCard
                | WalkerMode::SitNotch
        ) {
            self.start_arc_jump(fx, ROAM_FLOOR_Y, fz, 20.0, 0.85, WalkerMode::Catch, None, false);
        } else {
            self.go_to(fx, fz, WalkerMode::Jog, NextAction::Catch, 1.0, None, false);
        }
    }

    pub fn handle_pointer_released(&mut self) {
        if self.orbiting_hero && !self.live {
            if !self.orbit_drag_moved {
                self.trigger_wave(2.8);
            }
            self.orbiting_hero = false;
            return;
        }
        if self.live && self.walker.mode == WalkerMode::Grabbed && self.is_dragging_char {
            self.release_thrown(self.drag_vx * 0.9, self.drag_vy * 0.85);
        }
    }

    fn start_cursor_grab(&mut self, pos: Point, auto_hang: bool) {
        let now = Instant::now();
        self.last_interact = now;
        self.grab_cursor = pos;
        let (wx, wy) = self.screen_to_world_at_z(pos.x, pos.y, self.walker.z);
        self.last_drag_wx = wx;
        self.last_drag_wy = wy;
        self.last_drag_at = now;
        self.drag_vx = 0.0;
        self.drag_vy = 0.0;
        self.walker.has_target = false;
        self.walker.speed = 0.0;
        self.walker.hop_y = 0.0;
        self.walker.state_time = 0.0;
        self.walker.state_dur = if auto_hang { 3.8 } else { 9999.0 };
        self.walker.mode = if auto_hang { WalkerMode::CursorHang } else { WalkerMode::Grabbed };
        self.walker.jump = None;
        self.walker.pending_jump = None;
        self.is_dragging_char = !auto_hang;
        self.pin_hands_to_cursor(pos);
    }

    fn release_thrown(&mut self, vx: f32, vy: f32) {
        self.last_interact = Instant::now();
        self.is_dragging_char = false;
        self.throw_vx = vx.clamp(-210.0, 210.0);
        self.throw_vy = vy.clamp(-110.0, 200.0);
        self.throw_bounced = false;
        self.walker.mode = WalkerMode::Thrown;
        self.walker.state_time = 0.0;
        self.walker.hop_y = 0.0;
        self.cursor_hang_cooldown = Instant::now() + std::time::Duration::from_millis(3500);
    }

    fn start_hi_five(&mut self, pos: Point) {
        self.hi_five_target_y = pos.y;
        let cr = self.char_screen_rect();
        self.hi_five_side = if pos.x < cr.x + cr.width * 0.5 { -1.0 } else { 1.0 };
        self.hi_five_sparked = false;
        self.walker.has_target = false;
        self.walker.speed = 0.0;
        self.walker.hop_y = 0.0;
        self.walker.state_time = 0.0;
        self.walker.state_dur = 1.38;
        self.walker.mode = WalkerMode::HighFive;
        self.hi_five_cooldown = Instant::now() + std::time::Duration::from_millis(3400);
    }

    fn queue_card_jump(
        &mut self,
        to_x: f32,
        to_y: f32,
        to_z: f32,
        arc_h: f32,
        dur: f32,
        end_mode: WalkerMode,
        end_card_idx: Option<usize>,
        end_notch: bool,
    ) {
        self.walker.has_target = false;
        self.walker.speed = 0.0;
        self.walker.hop_y = 0.0;
        self.walker.state_time = 0.0;
        self.walker.state_dur = 0.44;
        self.walker.mode = WalkerMode::StandCard;
        self.walker.pending_jump = Some(PendingJump {
            to_x,
            to_y,
            to_z,
            arc_h,
            dur,
            end_mode,
            end_card_idx,
            end_notch,
        });
    }

    fn start_arc_jump(
        &mut self,
        to_x: f32,
        to_y: f32,
        to_z: f32,
        arc_h: f32,
        dur: f32,
        end_mode: WalkerMode,
        end_card_idx: Option<usize>,
        end_notch: bool,
    ) {
        self.walker.has_target = false;
        self.walker.speed = 0.0;
        self.walker.hop_y = 0.0;
        self.walker.state_time = 0.0;
        self.walker.state_dur = dur;
        self.walker.mode = WalkerMode::ArcJump;
        self.walker.focused_card_idx = end_card_idx;
        self.walker.bumped_card = false;
        self.walker.jump = Some(JumpArc {
            from_x: self.walker.x,
            from_y: self.walker.y,
            from_z: self.walker.z,
            to_x,
            to_y,
            to_z,
            arc_h,
            end_mode,
            end_card_idx,
            end_notch,
        });
    }

    fn go_to(
        &mut self,
        tx: f32,
        tz: f32,
        mode: WalkerMode,
        next_action: NextAction,
        peek_side: f32,
        card_idx: Option<usize>,
        hero_focus: bool,
    ) {
        let clamped_z = tz.clamp(-62.0, 34.0);
        let (w, h) = self.win_size();
        let d = CAM_Z - clamped_z;
        let max_vis_x = (d * (ROAM_FOV_DEG * 0.5).to_radians().tan() * (w / h) - 14.0).max(18.0);
        self.walker.target_x = tx.clamp(-max_vis_x, max_vis_x);
        self.walker.target_z = clamped_z;
        self.walker.mode = mode;
        self.walker.max_speed = if mode == WalkerMode::Jog { 56.0 } else { 30.0 };
        self.walker.next_action = next_action;
        self.walker.peek_side = peek_side;
        self.walker.focused_card_idx = card_idx;
        self.walker.focused_hero = hero_focus;
        self.walker.has_target = true;
        self.walker.bumped_card = false;
    }

    fn choose_next_action(&mut self) {
        if self.playground_isolated {
            self.action_count = self.action_count.wrapping_add(1);
            let close_z = 16.0 + self.rand_f32() * 16.0;
            let close_x = (self.rand_f32() * 2.0 - 1.0) * 34.0;
            let mode = if self.rand_f32() < 0.35 { WalkerMode::Jog } else { WalkerMode::Roam };
            self.go_to(close_x, close_z, mode, NextAction::Hop, 1.0, None, false);
            return;
        }
        self.action_count = self.action_count.wrapping_add(1);
        let cards = self.card_targets(CARD_Z);
        let hero_t = self.hero_target(CARD_Z);
        let notch_t = self.notch_target(CARD_Z);
        let roll = self.rand_f32();
        let side = if self.rand_f32() < 0.5 { -1.0 } else { 1.0 };

        if let Some(n) = notch_t {
            if roll < 0.16 && self.walker.y > ROAM_FLOOR_Y + 8.0 {
                self.queue_card_jump(n.cx, n.bot - 25.0, CARD_Z, 6.0, 0.76, WalkerMode::SitNotch, None, true);
                return;
            }
        }
        if !cards.is_empty() && (self.action_count % 2 == 1 || roll < 0.44) {
            let active_card = cards.iter().find(|(c, _)| c.active);
            let idx_pick = if roll < 0.25 {
                active_card.unwrap_or(&cards[0])
            } else {
                let n = ((self.rand_f32() * cards.len() as f32) as usize).min(cards.len() - 1);
                &cards[n]
            };
            let edge_x = if side < 0.0 { idx_pick.1.left - 2.6 } else { idx_pick.1.right + 2.6 };
            self.go_to(edge_x, CARD_Z, WalkerMode::Jog, NextAction::Climb, side, Some(idx_pick.0.idx), false);
            return;
        }
        if (!cards.is_empty() || hero_t.is_some()) && roll < 0.66 {
            let pick_hero = hero_t.is_some() && (cards.is_empty() || self.rand_f32() < 0.42);
            let back_z = -56.0;
            if pick_hero {
                if let Some(hw) = self.hero_target(back_z).or_else(|| hero_t.clone()) {
                    self.go_to(if side < 0.0 { hw.rect.left - 2.0 } else { hw.rect.right + 2.0 }, back_z, WalkerMode::Jog, NextAction::Peek, side, None, true);
                    return;
                }
            } else if let Some((c, wr)) = self.card_targets(back_z).into_iter().find(|(c, _)| c.active).or_else(|| cards.first().cloned()) {
                self.go_to(if side < 0.0 { wr.left - 2.0 } else { wr.right + 2.0 }, back_z, WalkerMode::Jog, NextAction::Peek, side, Some(c.idx), false);
                return;
            }
        }
        if (!cards.is_empty() || hero_t.is_some()) && roll < 0.86 {
            let front_z = -18.0;
            let cards_front = self.card_targets(front_z);
            let tap_hero = hero_t.is_some() && (cards_front.is_empty() || self.rand_f32() < 0.35);
            if tap_hero {
                if let Some(hw) = self.hero_target(front_z).or(hero_t) {
                    self.go_to(if side < 0.0 { hw.rect.left - 2.0 } else { hw.rect.right + 2.0 }, front_z, WalkerMode::Roam, NextAction::TapCard, side, None, true);
                    return;
                }
            } else if !cards_front.is_empty() {
                let n = ((self.rand_f32() * cards_front.len() as f32) as usize).min(cards_front.len() - 1);
                let (c, wr) = &cards_front[n];
                self.go_to(if side < 0.0 { wr.left - 2.0 } else { wr.right + 2.0 }, front_z, WalkerMode::Roam, NextAction::TapCard, side, Some(c.idx), false);
                return;
            }
        }
        let close_z = 18.0 + self.rand_f32() * 14.0;
        let close_x = (self.rand_f32() * 2.0 - 1.0) * 32.0;
        self.go_to(close_x, close_z, WalkerMode::Roam, NextAction::Hop, 1.0, None, false);
    }

    pub fn step(&mut self, elapsed_secs: f32) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_step).as_secs_f32().clamp(0.001, 0.05);
        self.last_step = now;
        self.effects.retain(|ef| now.duration_since(ef.born).as_secs_f32() < ef.life_secs);

        if !self.live {
            if now >= self.next_habit_at && self.forced_habit.as_ref().is_none_or(|(_, u)| now >= *u) {
                let cur = self.habit;
                let choices: Vec<Habit> = RANDOM_HABITS.iter().copied().filter(|&h| h != cur).collect();
                let idx = ((self.rand_f32() * choices.len() as f32) as usize).min(choices.len() - 1);
                self.habit = choices[idx];
                let dur_ms = if self.habit == Habit::Idle { 4200 } else { (3200.0 + self.rand_f32() * 2600.0) as u64 };
                self.next_habit_at = now + std::time::Duration::from_millis(dur_ms);
            }
            let active = if let Some((h, until)) = self.forced_habit {
                if now < until { h } else { self.habit }
            } else if self.launch_hovered {
                Habit::Ready
            } else {
                self.habit
            };
            let target = eval_habit(active, elapsed_secs);
            let alpha = (dt * 7.5).clamp(0.0, 1.0);
            self.hero_pose.lerp_towards(&target, alpha);
            self.hero_yaw += (self.hero_target_yaw - self.hero_yaw) * (dt * 9.0).clamp(0.0, 1.0);
            return;
        }

        // Idle auto-return to Hero station after 90s of no interaction
        let can_auto_return = matches!(
            self.walker.mode,
            WalkerMode::Idle | WalkerMode::Roam | WalkerMode::SitCard | WalkerMode::SitNotch | WalkerMode::Peek | WalkerMode::TapCard
        );
        if can_auto_return && now.duration_since(self.last_interact).as_secs_f32() >= AUTO_RETURN_IDLE_SECS {
            self.trigger_return_home();
        }

        let mut target_pose = eval_idle_pose(self.walker.state_time, &self.walker, self.cursor_wx, self.cursor_wy);
        let mut snap_y = false;
        let mut target_y = ROAM_FLOOR_Y;

        match self.walker.mode {
            WalkerMode::Roam | WalkerMode::Jog if self.walker.has_target => {
                self.walker.hop_y = 0.0;
                let dx = self.walker.target_x - self.walker.x;
                let dz = self.walker.target_z - self.walker.z;
                let dist = dx.hypot(dz);
                if dist < 2.2 {
                    self.walker.has_target = false;
                    self.walker.speed = 0.0;
                    self.walker.state_time = 0.0;
                    match self.walker.next_action {
                        NextAction::Peek => {
                            self.walker.mode = WalkerMode::Peek;
                            self.walker.state_dur = 2.6;
                        }
                        NextAction::Hop => {
                            self.walker.mode = WalkerMode::Hop;
                            self.walker.state_dur = 1.05;
                        }
                        NextAction::TapCard => {
                            self.walker.mode = WalkerMode::TapCard;
                            self.walker.state_dur = 1.55;
                        }
                        NextAction::Catch => {
                            self.walker.mode = WalkerMode::Catch;
                            self.walker.state_dur = 0.82;
                        }
                        NextAction::ReturnJumpGrab => {
                            self.walker.mode = WalkerMode::ReturnJumpGrab;
                            self.walker.state_dur = 1.28;
                            self.walker.bumped_card = false;
                            self.walker.climb_start_y = self.walker.y;
                            self.walker.mantle_start_x = self.walker.x;
                        }
                        NextAction::Climb => {
                            self.walker.mode = WalkerMode::Climb;
                            self.walker.state_dur = 1.12;
                            self.walker.climb_start_y = self.walker.y;
                            self.walker.bumped_card = false;
                            if let Some((c, _)) = self.focused_card(self.walker.z) {
                                self.bump_key(&c.id);
                            }
                        }
                        NextAction::Idle => {
                            self.walker.mode = WalkerMode::Idle;
                            self.walker.state_dur = 1.8 + self.rand_f32() * 1.4;
                        }
                    }
                } else {
                    let desired_yaw = dx.atan2(dz);
                    let diff = shortest_angle(self.walker.yaw, desired_yaw);
                    self.walker.yaw += diff * (6.2 * dt).min(1.0);
                    let turn_factor = (1.0 - diff.abs() / PI).clamp(0.28, 1.0);
                    let arrive_factor = (dist / 12.0).clamp(0.34, 1.0);
                    let desired_speed = self.walker.max_speed * turn_factor * arrive_factor;
                    self.walker.speed += (desired_speed - self.walker.speed) * (8.0 * dt).min(1.0);
                    let step = dist.min(self.walker.speed * dt);
                    self.walker.x = (self.walker.x + self.walker.yaw.sin() * step).clamp(-72.0, 72.0);
                    self.walker.z = (self.walker.z + self.walker.yaw.cos() * step).clamp(-62.0, 34.0);
                    self.walker.stride_phase += step * if self.walker.mode == WalkerMode::Jog { 0.22 } else { 0.26 };
                }
                let blend = (self.walker.speed / self.walker.max_speed.max(1.0)).clamp(0.22, 1.0);
                target_pose = eval_walk_pose(self.walker.stride_phase, blend, self.walker.mode == WalkerMode::Jog);
            }
            WalkerMode::Climb => {
                self.walker.hop_y = 0.0;
                self.walker.state_time += dt;
                let u = (self.walker.state_time / self.walker.state_dur).clamp(0.0, 1.0);
                let ease = u * u * (3.0 - 2.0 * u);
                let cw = self.focused_card(self.walker.z);
                let top_y = cw.as_ref().map(|(_, r)| r.top - 6.8).unwrap_or(0.0);
                self.walker.y = self.walker.climb_start_y + (top_y - self.walker.climb_start_y) * ease;
                snap_y = true;
                self.walker.yaw += shortest_angle(self.walker.yaw, -self.walker.peek_side * FRAC_PI_2 * 0.96) * (8.0 * dt).min(1.0);
                target_pose = eval_climb_pose(self.walker.state_time);
                if u >= 1.0 {
                    self.walker.mode = WalkerMode::Mantle;
                    self.walker.state_time = 0.0;
                    self.walker.state_dur = 0.56;
                    self.walker.mantle_start_x = self.walker.x;
                    if let Some((c, _)) = cw {
                        self.bump_key(&c.id);
                    }
                }
            }
            WalkerMode::Mantle => {
                self.walker.hop_y = 0.0;
                self.walker.state_time += dt;
                let u = (self.walker.state_time / self.walker.state_dur).clamp(0.0, 1.0);
                let ease = u * u * (3.0 - 2.0 * u);
                let cw = self.focused_card(self.walker.z);
                let end_x = cw.as_ref().map(|(_, r)| r.cx).unwrap_or(self.walker.x);
                let end_y = cw.as_ref().map(|(_, r)| r.top - 4.9).unwrap_or(self.walker.y);
                self.walker.x = self.walker.mantle_start_x + (end_x - self.walker.mantle_start_x) * ease;
                self.walker.y = end_y + (u * PI).sin() * 4.4 - (1.0 - ease) * 2.8;
                snap_y = true;
                self.walker.yaw += shortest_angle(self.walker.yaw, 0.08) * (7.0 * dt).min(1.0);
                target_pose = eval_mantle_pose(u);
                if u >= 1.0 {
                    self.walker.mode = WalkerMode::SitCard;
                    self.walker.state_time = 0.0;
                    self.walker.state_dur = 2.3;
                }
            }
            WalkerMode::Peek => {
                self.walker.hop_y = 0.0;
                self.walker.state_time += dt;
                self.walker.yaw += shortest_angle(self.walker.yaw, 0.08 * self.walker.peek_side) * (4.5 * dt).min(1.0);
                target_pose = eval_peek_pose(self.walker.state_time, self.walker.peek_side);
                if self.walker.state_time >= self.walker.state_dur {
                    self.choose_next_action();
                }
            }
            WalkerMode::Hop => {
                self.walker.state_time += dt;
                self.walker.yaw += shortest_angle(self.walker.yaw, 0.1) * (4.5 * dt).min(1.0);
                let (p, hy) = eval_hop_pose(self.walker.state_time, self.walker.state_dur);
                self.walker.hop_y = hy;
                target_pose = p;
                if self.walker.state_time >= self.walker.state_dur {
                    self.walker.hop_y = 0.0;
                    self.choose_next_action();
                }
            }
            WalkerMode::TapCard => {
                self.walker.hop_y = 0.0;
                self.walker.state_time += dt;
                self.walker.yaw += shortest_angle(self.walker.yaw, -self.walker.peek_side * 0.65) * (6.0 * dt).min(1.0);
                target_pose = eval_tap_card_pose(self.walker.state_time, self.walker.peek_side);
                if !self.walker.bumped_card && self.walker.state_time > 0.22 {
                    self.walker.bumped_card = true;
                    if self.walker.focused_hero {
                        self.bump_key("__hero__");
                    } else if let Some((c, _)) = self.focused_card(0.0) {
                        self.bump_key(&c.id);
                    }
                }
                if self.walker.state_time >= self.walker.state_dur {
                    self.choose_next_action();
                }
            }
            WalkerMode::SitCard => {
                self.walker.hop_y = 0.0;
                self.walker.state_time += dt;
                if let Some((_, r)) = self.focused_card(self.walker.z) {
                    target_y = r.top - 4.9;
                }
                self.walker.yaw += shortest_angle(self.walker.yaw, 0.08) * (5.0 * dt).min(1.0);
                target_pose = eval_sit_card_pose(self.walker.state_time);
                if self.walker.state_time >= self.walker.state_dur {
                    let notch = self.notch_target(CARD_Z);
                    let others: Vec<(TrackedCard, WorldRect)> = self
                        .card_targets(CARD_Z)
                        .into_iter()
                        .filter(|(c, _)| Some(c.idx) != self.walker.focused_card_idx)
                        .collect();
                    let r1 = self.rand_f32();
                    let r2 = self.rand_f32();
                    if let Some(n) = notch {
                        if r1 < 0.55 {
                            self.queue_card_jump(n.cx, n.bot - 25.0, CARD_Z, 6.0, 0.76, WalkerMode::SitNotch, None, true);
                        } else if !others.is_empty() && r2 < 0.70 {
                            let idx = ((self.rand_f32() * others.len() as f32) as usize).min(others.len() - 1);
                            let (nc, nr) = &others[idx];
                            self.queue_card_jump(nr.cx, nr.top, CARD_Z, 7.0, 0.74, WalkerMode::LandStand, Some(nc.idx), false);
                        } else {
                            let dir = if self.rand_f32() < 0.5 { -1.0 } else { 1.0 };
                            self.queue_card_jump((self.walker.x + dir * 22.0).clamp(-72.0, 72.0), ROAM_FLOOR_Y, 20.0, 10.0, 0.82, WalkerMode::Idle, None, false);
                        }
                    } else if !others.is_empty() && r1 < 0.70 {
                        let idx = ((self.rand_f32() * others.len() as f32) as usize).min(others.len() - 1);
                        let (nc, nr) = &others[idx];
                        self.queue_card_jump(nr.cx, nr.top, CARD_Z, 7.0, 0.74, WalkerMode::LandStand, Some(nc.idx), false);
                    } else {
                        let dir = if self.rand_f32() < 0.5 { -1.0 } else { 1.0 };
                        self.queue_card_jump((self.walker.x + dir * 22.0).clamp(-72.0, 72.0), ROAM_FLOOR_Y, 20.0, 10.0, 0.82, WalkerMode::Idle, None, false);
                    }
                }
            }
            WalkerMode::StandCard => {
                self.walker.hop_y = 0.0;
                self.walker.state_time += dt;
                let u = (self.walker.state_time / self.walker.state_dur).clamp(0.0, 1.0);
                let cw = self.focused_card(self.walker.z);
                if let Some((_, r)) = &cw {
                    target_y = r.top;
                }
                let aim = self.walker.pending_jump.as_ref().map(|p| (p.to_x - self.walker.x).atan2(22.0) * 0.55).unwrap_or(0.08);
                self.walker.yaw += shortest_angle(self.walker.yaw, aim) * (6.0 * dt).min(1.0);
                target_pose = eval_stand_pose(self.walker.state_time);
                if u >= 1.0 {
                    self.walker.mode = WalkerMode::TestJump;
                    self.walker.state_time = 0.0;
                    self.walker.state_dur = 0.55;
                    if let Some((c, _)) = cw {
                        self.bump_key(&c.id);
                    }
                }
            }
            WalkerMode::TestJump => {
                self.walker.state_time += dt;
                let u = (self.walker.state_time / self.walker.state_dur).clamp(0.0, 1.0);
                let cw = self.focused_card(self.walker.z);
                if let Some((_, r)) = &cw {
                    target_y = r.top;
                }
                let aim = self.walker.pending_jump.as_ref().map(|p| (p.to_x - self.walker.x).atan2(18.0) * 0.75).unwrap_or(0.08);
                self.walker.yaw += shortest_angle(self.walker.yaw, aim) * (7.0 * dt).min(1.0);
                let (p, hy) = eval_test_jump_pose(u);
                self.walker.hop_y = hy;
                target_pose = p;
                if u >= 1.0 {
                    self.walker.hop_y = 0.0;
                    self.walker.mode = WalkerMode::JumpPrep;
                    self.walker.state_time = 0.0;
                    self.walker.state_dur = 0.40;
                    if let Some((c, _)) = cw {
                        self.bump_key(&c.id);
                    }
                }
            }
            WalkerMode::JumpPrep => {
                self.walker.hop_y = 0.0;
                self.walker.state_time += dt;
                let u = (self.walker.state_time / self.walker.state_dur).clamp(0.0, 1.0);
                if let Some((_, r)) = self.focused_card(self.walker.z) {
                    target_y = r.top;
                }
                let aim = self.walker.pending_jump.as_ref().map(|p| (p.to_x - self.walker.x).atan2(14.0) * 0.85).unwrap_or(0.08);
                self.walker.yaw += shortest_angle(self.walker.yaw, aim) * (9.0 * dt).min(1.0);
                target_pose = eval_jump_prep_pose(u);
                if u >= 1.0 {
                    if let Some(pj) = self.walker.pending_jump.take() {
                        self.start_arc_jump(pj.to_x, pj.to_y, pj.to_z, pj.arc_h, pj.dur, pj.end_mode, pj.end_card_idx, pj.end_notch);
                    }
                }
            }
            WalkerMode::LandStand => {
                self.walker.hop_y = 0.0;
                self.walker.state_time += dt;
                let u = (self.walker.state_time / self.walker.state_dur).clamp(0.0, 1.0);
                if let Some((_, r)) = self.focused_card(self.walker.z) {
                    target_y = r.top;
                }
                self.walker.yaw += shortest_angle(self.walker.yaw, 0.08) * (6.0 * dt).min(1.0);
                target_pose = eval_land_stand_pose(u);
                if u >= 1.0 {
                    self.walker.mode = WalkerMode::SitCard;
                    self.walker.state_time = 0.0;
                    self.walker.state_dur = 2.3;
                }
            }
            WalkerMode::SitNotch => {
                self.walker.hop_y = 0.0;
                self.walker.state_time += dt;
                if let Some(n) = self.notch_target(CARD_Z) {
                    target_y = n.bot - 25.0;
                    self.walker.yaw += shortest_angle(self.walker.yaw, 0.06) * (5.0 * dt).min(1.0);
                    target_pose = eval_hang_notch_pose(self.walker.state_time);
                } else {
                    self.start_arc_jump(self.walker.x, ROAM_FLOOR_Y, 20.0, 6.0, 0.72, WalkerMode::Idle, None, false);
                    target_pose = eval_arc_jump_pose(0.5);
                }
                if self.walker.mode == WalkerMode::SitNotch && self.walker.state_time >= self.walker.state_dur {
                    if let Some((c, wr)) = self.card_targets(CARD_Z).into_iter().find(|(c, _)| c.active) {
                        self.start_arc_jump(wr.cx, wr.top, CARD_Z, 6.0, 0.72, WalkerMode::LandStand, Some(c.idx), false);
                    } else {
                        self.start_arc_jump(self.walker.x, ROAM_FLOOR_Y, 20.0, 8.0, 0.85, WalkerMode::Idle, None, false);
                    }
                }
            }
            WalkerMode::ArcJump => {
                self.walker.hop_y = 0.0;
                self.walker.state_time += dt;
                if let Some(j) = self.walker.jump.clone() {
                    let u = (self.walker.state_time / self.walker.state_dur).clamp(0.0, 1.0);
                    self.walker.x = j.from_x + (j.to_x - j.from_x) * u;
                    self.walker.z = j.from_z + (j.to_z - j.from_z) * u;
                    let max_peak = if j.end_notch { j.to_y + 6.0 } else { 48.0 };
                    self.walker.y = (j.from_y + (j.to_y - j.from_y) * u + (u * PI).sin() * j.arc_h).min(max_peak);
                    snap_y = true;
                    let aim = (j.to_x - j.from_x).atan2((j.to_z - j.from_z).abs().max(12.0) + 28.0);
                    self.walker.yaw += shortest_angle(self.walker.yaw, if u > 0.78 { 0.08 } else { aim }) * (7.0 * dt).min(1.0);
                    target_pose = eval_arc_jump_pose(u);
                    if u >= 1.0 {
                        self.walker.y = j.to_y;
                        self.walker.mode = j.end_mode;
                        self.walker.state_time = 0.0;
                        self.walker.jump = None;
                        match j.end_mode {
                            WalkerMode::LandStand => {
                                self.walker.state_dur = 0.72;
                                if let Some((c, _)) = self.card_targets(CARD_Z).into_iter().find(|(c, _)| Some(c.idx) == j.end_card_idx) {
                                    self.bump_key(&c.id);
                                }
                            }
                            WalkerMode::SitCard => {
                                self.walker.state_dur = 2.3;
                                if let Some((c, _)) = self.card_targets(CARD_Z).into_iter().find(|(c, _)| Some(c.idx) == j.end_card_idx) {
                                    self.bump_key(&c.id);
                                }
                            }
                            WalkerMode::SitNotch => self.walker.state_dur = 2.4,
                            WalkerMode::ReturnJumpGrab => {
                                self.walker.state_dur = 1.28;
                                self.walker.climb_start_y = self.walker.y;
                                self.walker.mantle_start_x = self.walker.x;
                                self.walker.bumped_card = false;
                            }
                            WalkerMode::Catch => self.walker.state_dur = 0.82,
                            WalkerMode::Hop => self.walker.state_dur = 0.95,
                            _ => self.walker.state_dur = 1.6,
                        }
                    }
                }
            }
            WalkerMode::ReturnJumpGrab => {
                self.walker.hop_y = 0.0;
                self.walker.state_time += dt;
                let u = (self.walker.state_time / self.walker.state_dur).clamp(0.0, 1.0);
                let Some(hw) = self.hero_target(CARD_Z) else {
                    self.live = false;
                    self.status_toast = Some("Companion returned to Hero station".into());
                    self.trigger_wave(2.2);
                    return;
                };
                snap_y = true;
                let start_x = self.walker.mantle_start_x;
                let start_y = self.walker.climb_start_y;
                if u < 0.25 {
                    let p = u / 0.25;
                    self.walker.yaw += shortest_angle(self.walker.yaw, 0.05) * (8.0 * dt).min(1.0);
                    target_pose = eval_jump_prep_pose(p);
                } else if u < 0.65 {
                    let p = (u - 0.25) / 0.40;
                    let ease = p * p * (3.0 - 2.0 * p);
                    self.walker.x = start_x + (hw.station_x - start_x) * ease;
                    self.walker.z = (CARD_Z + 10.0) - 10.0 * ease;
                    self.walker.y = start_y + (hw.station_y - start_y) * ease + (p * PI).sin() * 7.5;
                    self.walker.yaw += shortest_angle(self.walker.yaw, -0.18) * (8.0 * dt).min(1.0);
                    target_pose = eval_arc_jump_pose(p);
                    if !self.walker.bumped_card && p > 0.72 {
                        self.walker.bumped_card = true;
                        self.bump_key("__hero__");
                    }
                } else {
                    let p = (u - 0.65) / 0.35;
                    self.walker.x = hw.station_x;
                    self.walker.z = CARD_Z;
                    self.walker.y = hw.station_y;
                    self.walker.yaw += shortest_angle(self.walker.yaw, self.hero_yaw) * (10.0 * dt).min(1.0);
                    target_pose = eval_mantle_pose(p);
                }
                if u >= 1.0 {
                    self.live = false;
                    self.status_toast = Some("Companion climbed back to Hero station".into());
                    self.trigger_wave(2.2);
                    return;
                }
            }
            WalkerMode::Grabbed | WalkerMode::CursorHang => {
                self.walker.hop_y = 0.0;
                self.walker.state_time += dt;
                snap_y = true;
                let target_roll = (-self.drag_vx * 0.0085).clamp(-0.95, 0.95);
                let spring = (target_roll - self.roll_z) * 42.0 - self.roll_vel * 6.5;
                self.roll_vel += spring * dt;
                self.roll_z += self.roll_vel * dt;
                self.drag_vx *= (-9.0 * dt).exp();
                self.drag_vy *= (-9.0 * dt).exp();
                self.shake_level = (self.shake_level - dt * 1.6).max(0.0);
                self.walker.yaw += shortest_angle(self.walker.yaw, (self.drag_vx * 0.008).clamp(-0.7, 0.7)) * (7.0 * dt).min(1.0);
                target_pose = eval_hold_dangle_pose(self.walker.state_time, self.shake_level);
                if self.walker.mode == WalkerMode::CursorHang && self.walker.state_time >= self.walker.state_dur {
                    self.release_thrown(self.drag_vx * 0.55, 25.0);
                }
            }
            WalkerMode::Thrown => {
                self.walker.hop_y = 0.0;
                self.walker.state_time += dt;
                snap_y = true;
                let prev_y = self.walker.y;
                self.throw_vy -= 250.0 * dt;
                self.throw_vx *= (-0.45 * dt).exp();
                self.walker.x += self.throw_vx * dt;
                self.walker.y += self.throw_vy * dt;

                let (w, h) = self.win_size();
                let d = (CAM_Z - self.walker.z).max(20.0);
                let hh = d * (ROAM_FOV_DEG * 0.5).to_radians().tan();
                let hw = hh * (w / h);
                let axis_y = CAM_Y + (TARGET_Y - CAM_Y) * (d / CAM_Z);
                let max_y = axis_y + hh - 22.0;
                let min_x = -hw + 12.0;
                let max_x = hw - 12.0;
                if self.walker.x < min_x {
                    self.walker.x = min_x;
                    self.throw_vx = self.throw_vx.abs() * 0.6;
                }
                if self.walker.x > max_x {
                    self.walker.x = max_x;
                    self.throw_vx = -self.throw_vx.abs() * 0.6;
                }
                if self.walker.y > max_y {
                    self.walker.y = max_y;
                    self.throw_vy = -self.throw_vy.abs() * 0.45;
                }
                self.roll_z += ((-self.throw_vx * 0.009).clamp(-1.05, 1.05) - self.roll_z) * (10.0 * dt).min(1.0);
                target_pose = eval_thrown_pose(self.walker.state_time);

                if self.throw_vy < 0.0 {
                    let landed = self.card_targets(self.walker.z).into_iter().find(|(_, r)| {
                        self.walker.x >= r.left + 2.0 && self.walker.x <= r.right - 2.0 && prev_y >= r.top - 4.0 && self.walker.y <= r.top
                    });
                    if let Some((lc, lr)) = landed {
                        self.walker.y = lr.top;
                        self.walker.mode = WalkerMode::LandStand;
                        self.walker.focused_card_idx = Some(lc.idx);
                        self.walker.state_time = 0.0;
                        self.walker.state_dur = 0.72;
                        self.roll_z *= 0.2;
                        self.bump_key(&lc.id);
                    }
                }
                if self.walker.mode == WalkerMode::Thrown && self.walker.y <= ROAM_FLOOR_Y {
                    self.walker.y = ROAM_FLOOR_Y;
                    if !self.throw_bounced && self.throw_vy.abs() > 58.0 {
                        self.throw_bounced = true;
                        self.throw_vy = self.throw_vy.abs() * 0.42;
                        self.throw_vx *= 0.55;
                    } else {
                        self.walker.mode = WalkerMode::Idle;
                        self.walker.state_time = 0.0;
                        self.walker.state_dur = 1.4;
                        self.throw_vx = 0.0;
                        self.throw_vy = 0.0;
                    }
                }
            }
            WalkerMode::HighFive => {
                self.walker.state_time += dt;
                let u = (self.walker.state_time / self.walker.state_dur).clamp(0.0, 1.0);
                self.walker.yaw += shortest_angle(self.walker.yaw, self.hi_five_side * 0.25) * (6.0 * dt).min(1.0);
                let cr = self.char_screen_rect();
                let (p, hy) = eval_hifive_pose(u, self.hi_five_side, cr.y + cr.height * 0.5, self.hi_five_target_y);
                self.walker.hop_y = hy;
                target_pose = p;
                if !self.hi_five_sparked && u >= 0.50 {
                    self.hi_five_sparked = true;
                    let hx = if self.hi_five_side < 0.0 { cr.x + cr.width * 0.18 } else { cr.x + cr.width * 0.82 };
                    let hhy = cr.y + cr.height * 0.24;
                    self.effects.push(EffectRing {
                        spark: true,
                        x: hx,
                        y: hhy,
                        born: Instant::now(),
                        life_secs: 0.38,
                    });
                }
                if u >= 1.0 {
                    self.walker.hop_y = 0.0;
                    self.walker.mode = WalkerMode::Idle;
                    self.walker.state_time = 0.0;
                    self.walker.state_dur = 1.5;
                }
            }
            WalkerMode::Catch => {
                self.walker.state_time += dt;
                let (p, hy) = eval_catch_pose(self.walker.state_time, self.walker.state_dur);
                self.walker.hop_y = hy;
                target_pose = p;
                if self.walker.state_time >= self.walker.state_dur {
                    self.walker.hop_y = 0.0;
                    self.catching_click = false;
                    self.walker.mode = WalkerMode::Idle;
                    self.walker.state_time = 0.0;
                    self.walker.state_dur = 1.4;
                }
            }
            _ => {
                self.walker.hop_y = 0.0;
                self.walker.state_time += dt;
                self.idle_cursor_time += dt;
                self.walker.yaw += shortest_angle(self.walker.yaw, 0.05) * (2.4 * dt).min(1.0);
                target_pose = eval_idle_pose(self.walker.state_time, &self.walker, self.cursor_wx, self.cursor_wy);

                let snap = self.layout.borrow().clone();
                let cursor_on_ui = self.last_pointer.x <= 104.0
                    || snap.hero.is_some_and(|r| r.contains(self.last_pointer))
                    || snap.notch.is_some_and(|r| r.contains(self.last_pointer))
                    || snap.cards.iter().any(|c| c.rect.contains(self.last_pointer));
                if !cursor_on_ui && self.idle_cursor_time > 0.75 {
                    let cr = self.char_screen_rect();
                    let cx = cr.x + cr.width * 0.5;
                    let cy = cr.y + cr.height * 0.32;
                    let d_px = (self.last_pointer.x - cx).hypot(self.last_pointer.y - cy);
                    if now > self.hi_five_cooldown && d_px > 32.0 && d_px < 165.0 && self.last_pointer.y < cr.y + cr.height - 26.0 {
                        self.start_hi_five(self.last_pointer);
                    } else if now > self.cursor_hang_cooldown && self.idle_cursor_time > 1.8 && self.rand_f32() < dt * 0.35 {
                        let (cwx, cwy) = self.screen_to_world_at_z(self.last_pointer.x, self.last_pointer.y, self.walker.z);
                        let (_, h) = self.win_size();
                        if (cwx - self.walker.x).hypot(cwy - (self.walker.y + 16.0)) < 68.0 && self.last_pointer.y > 80.0 && self.last_pointer.y < h - 100.0 {
                            self.start_cursor_grab(self.last_pointer, true);
                        }
                    }
                }
                if self.walker.mode == WalkerMode::Idle && self.walker.state_time >= self.walker.state_dur && now > self.cursor_active_until {
                    self.choose_next_action();
                }
            }
        }

        if !matches!(self.walker.mode, WalkerMode::Grabbed | WalkerMode::CursorHang | WalkerMode::Thrown) {
            self.roll_z += (0.0 - self.roll_z) * (9.0 * dt).min(1.0);
            self.roll_vel *= 0.8;
            self.shake_level = (self.shake_level - dt * 2.5).max(0.0);
        }

        if !snap_y {
            self.walker.y += (target_y - self.walker.y) * (9.0 * dt).min(1.0);
        }

        let on_front = self.playground_isolated
            || matches!(
                self.walker.mode,
                WalkerMode::Grabbed
                    | WalkerMode::CursorHang
                    | WalkerMode::Thrown
                    | WalkerMode::HighFive
                    | WalkerMode::ReturnJumpGrab
                    | WalkerMode::SitNotch
                    | WalkerMode::Climb
                    | WalkerMode::Mantle
                    | WalkerMode::StandCard
                    | WalkerMode::TestJump
                    | WalkerMode::JumpPrep
                    | WalkerMode::LandStand
                    | WalkerMode::SitCard
                    | WalkerMode::ArcJump
            )
            || self.walker.z > -16.0;
        self.walker.layer = if on_front { RenderLayer::Front } else { RenderLayer::Behind };

        let alpha = 1.0 - (-11.0 * dt).exp();
        self.roam_pose.lerp_towards(&target_pose, alpha);
        if matches!(self.walker.mode, WalkerMode::Grabbed | WalkerMode::CursorHang) {
            self.pin_hands_to_cursor(self.grab_cursor);
        }
    }

    fn focused_card(&self, z: f32) -> Option<(TrackedCard, WorldRect)> {
        let cards = self.card_targets(z);
        if let Some(id) = self.walker.focused_card_idx {
            if let Some(pos) = cards.iter().position(|(c, _)| c.idx == id) {
                return Some(cards.into_iter().nth(pos).unwrap());
            }
        }
        cards.into_iter().find(|(c, _)| c.active)
    }

    fn pin_hands_to_cursor(&mut self, pos: Point) {
        let (tx, ty) = self.screen_to_world_at_z(pos.x, pos.y, self.walker.z);
        // Right/left hand centers relative to root when holding dangling pose
        let root_m = root_matrix(
            self.walker.x,
            self.walker.y,
            self.walker.z,
            self.walker.yaw,
            self.roll_z,
            ROAM_SCALE,
        );
        let (lh, rh) = hand_world_tips(root_m, &self.roam_pose);
        let hx = (lh[0] + rh[0]) * 0.5;
        let hy = (lh[1] + rh[1]) * 0.5;
        self.walker.x += tx - hx;
        self.walker.y += ty - hy;
    }
}

// =========================================================================
// Pose Evaluators (1:1 port of deck-full-roam + Hero Habits)
// =========================================================================

fn eval_habit(h: Habit, t: f32) -> RigPose {
    match h {
        Habit::Idle => {
            let b = (t * 2.0).sin();
            let sway = (t * 0.95).sin();
            RigPose {
                w_x: 3.0 + b * 2.0,
                w_y: sway * 4.0,
                w_z: sway * 1.4,
                h_x: -2.0 + (t * 2.0 - 0.5).sin() * 2.2,
                h_y: (t * 0.7).sin() * 8.0,
                h_z: sway * 2.0,
                r_sh_x: -6.0 + b * 3.0,
                r_sh_z: -6.0 - b * 1.8,
                r_el_x: -18.0 - b * 4.0,
                l_sh_x: -4.0 - b * 2.0,
                l_sh_z: 6.0 + b * 1.8,
                l_el_x: -16.0 - b * 4.0,
                r_hip_x: -5.0 + b * 2.0,
                r_hip_z: -2.5,
                r_knee_x: 10.0 - b * 3.0,
                l_hip_x: -2.0 + b * 2.0,
                l_hip_z: 2.5,
                l_knee_x: 7.0 - b * 3.0,
                ..RigPose::empty()
            }
            .auto_ground()
        }
        Habit::Wave => {
            let w = (t * 7.2).sin();
            let b = (t * 2.2).sin();
            RigPose {
                w_x: -3.0,
                w_y: -10.0,
                w_z: 4.0,
                h_x: -6.0,
                h_y: 12.0,
                h_z: -7.0 + w * 2.5,
                r_sh_x: -138.0,
                r_sh_z: -26.0 + w * 18.0,
                r_sh_y: -12.0,
                r_el_x: -32.0 + w * 16.0,
                l_sh_x: -6.0 + b * 2.0,
                l_sh_z: 7.0,
                l_el_x: -18.0,
                r_hip_x: -4.0,
                r_hip_z: -3.0,
                r_knee_x: 8.0,
                l_hip_x: -4.0,
                l_hip_z: 3.0,
                l_knee_x: 8.0,
                ..RigPose::empty()
            }
            .auto_ground()
        }
        Habit::LookAround => {
            let scan = (t * 1.15).sin();
            let hold = scan.signum() * scan.abs().powf(0.75);
            RigPose {
                w_x: 4.0,
                w_y: hold * 16.0,
                w_z: hold * 3.0,
                h_x: -4.0 + (t * 1.8).sin() * 4.0,
                h_y: hold * 36.0 + (t * 2.2).sin() * 5.0,
                h_z: -hold * 10.0,
                r_sh_x: -10.0 + hold * 5.0,
                r_sh_z: -8.0,
                r_el_x: -22.0,
                l_sh_x: -10.0 - hold * 5.0,
                l_sh_z: 8.0,
                l_el_x: -22.0,
                r_hip_x: -6.0,
                r_hip_z: -3.0,
                r_knee_x: 12.0,
                l_hip_x: -6.0,
                l_hip_z: 3.0,
                l_knee_x: 12.0,
                ..RigPose::empty()
            }
            .auto_ground()
        }
        Habit::Stretch => {
            let c = (t % 3.8) / 3.8;
            let reach = if c < 0.25 {
                smoothstep(0.0, 0.25, c)
            } else if c < 0.62 {
                1.0
            } else {
                1.0 - smoothstep(0.62, 0.94, c)
            };
            let yawn = (((c - 0.18) / 0.48).clamp(0.0, 1.0) * PI).sin();
            RigPose {
                w_x: -12.0 * reach + 3.0,
                w_z: (c * TAU).sin() * 3.5 * reach,
                h_x: -18.0 * yawn + 2.0,
                h_y: (t * 0.9).sin() * 4.0,
                h_z: 5.0 * yawn,
                r_sh_x: -148.0 * reach - 6.0 * (1.0 - reach),
                r_sh_z: -24.0 * reach - 6.0,
                r_el_x: -34.0 * reach - 16.0 * (1.0 - reach),
                l_sh_x: -144.0 * reach - 6.0 * (1.0 - reach),
                l_sh_z: 24.0 * reach + 6.0,
                l_el_x: -36.0 * reach - 16.0 * (1.0 - reach),
                r_hip_x: -4.0 * (1.0 - reach),
                r_knee_x: 8.0 * (1.0 - reach),
                l_hip_x: -4.0 * (1.0 - reach),
                l_knee_x: 8.0 * (1.0 - reach),
                py: 12.0 + reach * 0.35,
                ..RigPose::empty()
            }
        }
        Habit::FootTap => {
            let tap = (t * 7.8).sin().max(0.0);
            RigPose {
                px: 0.5,
                p_rot_z: -2.0,
                w_x: 4.0,
                w_y: -8.0,
                w_z: 3.0 + (t * 3.9).sin() * 0.5,
                h_x: 5.0 + tap * 1.5,
                h_y: 14.0,
                h_z: -4.0,
                r_sh_x: -18.0,
                r_sh_y: 54.0,
                r_sh_z: -10.0,
                r_el_x: -76.0,
                l_sh_x: -20.0,
                l_sh_y: -54.0,
                l_sh_z: 10.0,
                l_el_x: -76.0,
                r_hip_x: -14.0 - tap * 8.0,
                r_hip_z: -6.0,
                r_knee_x: 20.0 + tap * 14.0,
                l_hip_x: -2.0,
                l_hip_z: 2.0,
                l_knee_x: 5.0,
                py: 11.75,
                ..RigPose::empty()
            }
        }
        Habit::InspectHand => {
            let turn = (t * 1.7).sin();
            let b = smoothstep(-0.25, 0.25, (t * 0.85).sin());
            RigPose {
                w_x: 10.0,
                w_y: b * 10.0 - 10.0,
                h_x: 20.0 + (t * 2.0).sin() * 3.0,
                h_y: b * 18.0 - 18.0,
                r_sh_x: (1.0 - b) * -64.0 + b * -10.0,
                r_sh_y: (1.0 - b) * 14.0,
                r_sh_z: -14.0 * (1.0 - b) - 6.0 * b,
                r_el_x: (1.0 - b) * (-72.0 + turn * 14.0) + b * -18.0,
                l_sh_x: b * -64.0 + (1.0 - b) * -10.0,
                l_sh_y: b * -14.0,
                l_sh_z: 14.0 * b + 6.0 * (1.0 - b),
                l_el_x: b * (-72.0 - turn * 14.0) + (1.0 - b) * -18.0,
                r_hip_x: -8.0,
                r_hip_z: -3.0,
                r_knee_x: 16.0,
                l_hip_x: -6.0,
                l_hip_z: 3.0,
                l_knee_x: 12.0,
                ..RigPose::empty()
            }
            .auto_ground()
        }
        Habit::Ready => {
            let p = (t * 3.4).sin();
            RigPose {
                pz: 1.2,
                w_x: 14.0 + p * 2.0,
                w_y: -10.0,
                h_x: -12.0,
                h_y: 10.0,
                r_sh_x: -44.0 + p * 4.0,
                r_sh_z: -14.0,
                r_el_x: -66.0,
                l_sh_x: -34.0 - p * 4.0,
                l_sh_z: 14.0,
                l_el_x: -56.0,
                r_hip_x: -22.0,
                r_hip_z: -5.0,
                r_knee_x: 34.0,
                l_hip_x: 14.0,
                l_hip_z: 5.0,
                l_knee_x: 20.0,
                ..RigPose::empty()
            }
            .auto_ground()
        }
        Habit::Cheer => {
            let h = (t * 6.0).sin().abs();
            let sw = (t * 3.0).sin();
            let r_h = -h * 14.0 - 4.0;
            let r_k = h * 30.0 + 8.0;
            RigPose {
                w_x: -5.0,
                w_z: sw * 6.0,
                h_x: -12.0,
                h_z: -sw * 5.0,
                r_sh_x: -142.0 + (t * 12.0).sin() * 8.0,
                r_sh_z: -30.0,
                r_el_x: -26.0,
                l_sh_x: -142.0 - (t * 12.0).sin() * 8.0,
                l_sh_z: 30.0,
                l_el_x: -26.0,
                r_hip_x: r_h,
                r_hip_z: -5.0,
                r_knee_x: r_k,
                l_hip_x: r_h,
                l_hip_z: 5.0,
                l_knee_x: r_k,
                py: leg_len(r_h, r_k) + h * 4.0,
                ..RigPose::empty()
            }
        }
    }
}

fn eval_walk_pose(ph: f32, blend: f32, is_jog: bool) -> RigPose {
    let s = ph.sin();
    let r_lift = ph.cos().max(0.0);
    let l_lift = (ph + PI).cos().max(0.0);
    let leg_amp = if is_jog { 52.0 } else { 34.0 };
    let arm_amp = if is_jog { 62.0 } else { 34.0 };
    let r_h = s * leg_amp * blend;
    let l_h = -s * leg_amp * blend;
    let r_k = ((if is_jog { 12.0 } else { 4.0 }) + r_lift * (if is_jog { 58.0 } else { 36.0 })) * blend;
    let l_k = ((if is_jog { 12.0 } else { 4.0 }) + l_lift * (if is_jog { 58.0 } else { 36.0 })) * blend;
    RigPose {
        py: leg_len(r_h, r_k).max(leg_len(l_h, l_k)) + ph.sin().abs() * (if is_jog { 2.1 } else { 0.45 }) * blend,
        w_x: (if is_jog { 20.0 } else { 6.0 + s.abs() * 2.0 }) * blend,
        w_y: s * (if is_jog { 16.0 } else { 10.0 }) * blend,
        w_z: s * 2.4 * blend,
        h_x: (if is_jog { -12.0 } else { -2.0 }) * blend,
        h_y: -s * 6.0 * blend,
        r_sh_x: -s * arm_amp * blend,
        r_sh_z: -5.0,
        r_el_x: (if is_jog { -72.0 } else { -16.0 - s.max(0.0) * 24.0 }) * blend,
        l_sh_x: s * arm_amp * blend,
        l_sh_z: 5.0,
        l_el_x: (if is_jog { -72.0 } else { -16.0 - (-s).max(0.0) * 24.0 }) * blend,
        r_hip_x: r_h,
        r_hip_z: -1.5,
        r_knee_x: r_k,
        l_hip_x: l_h,
        l_hip_z: 1.5,
        l_knee_x: l_k,
        ..RigPose::empty()
    }
}

fn eval_idle_pose(t: f32, walker: &Walker, cursor_wx: f32, cursor_wy: f32) -> RigPose {
    let b = (t * 2.1).sin();
    let r_h = -4.0 + b * 1.5;
    let r_k = 8.0 - b * 2.5;
    let l_h = -3.0 + b * 1.5;
    let l_k = 6.0 - b * 2.5;
    let rel_y = (((cursor_wx - walker.x).atan2((CAM_Z - walker.z).max(25.0)) * 180.0 / PI) - (walker.yaw * 180.0 / PI)).clamp(-56.0, 56.0);
    let rel_x = (-(cursor_wy - (walker.y + 18.0)) * 0.72).clamp(-26.0, 26.0);
    RigPose {
        py: leg_len(r_h, r_k).max(leg_len(l_h, l_k)),
        w_x: 2.5 + b * 1.8,
        w_y: rel_y * 0.2,
        w_z: (t * 1.1).sin() * 1.2,
        h_x: rel_x + (t * 1.6).sin() * 2.0,
        h_y: rel_y * 0.78,
        h_z: -rel_y * 0.08,
        r_sh_x: -5.0 + b * 2.5,
        r_sh_z: -5.0 - b * 1.5,
        r_el_x: -16.0 - b * 3.0,
        l_sh_x: -4.0 - b * 2.0,
        l_sh_z: 5.0 + b * 1.5,
        l_el_x: -15.0 - b * 3.0,
        r_hip_x: r_h,
        r_hip_z: -2.2,
        r_knee_x: r_k,
        l_hip_x: l_h,
        l_hip_z: 2.2,
        l_knee_x: l_k,
        ..RigPose::empty()
    }
}

fn eval_peek_pose(t: f32, side: f32) -> RigPose {
    let wave = (t * 6.5).sin();
    let lean = ((t * 2.4).min(1.0) * FRAC_PI_2).sin();
    RigPose {
        py: 11.4,
        w_x: 8.0 * lean,
        w_y: -side * 16.0 * lean,
        w_z: -side * 18.0 * lean,
        h_x: -6.0,
        h_y: side * 14.0 * lean,
        h_z: side * 12.0 * lean,
        r_sh_x: if side < 0.0 { -128.0 * lean } else { -10.0 },
        r_sh_z: if side < 0.0 { -34.0 + wave * 14.0 } else { -6.0 },
        r_el_x: if side < 0.0 { -42.0 + wave * 24.0 } else { -18.0 },
        l_sh_x: if side > 0.0 { -128.0 * lean } else { -10.0 },
        l_sh_z: if side > 0.0 { 34.0 - wave * 14.0 } else { 6.0 },
        l_el_x: if side > 0.0 { -42.0 + wave * 24.0 } else { -18.0 },
        r_hip_x: -8.0,
        r_hip_z: -3.0,
        r_knee_x: 16.0,
        l_hip_x: -8.0,
        l_hip_z: 3.0,
        l_knee_x: 16.0,
        ..RigPose::empty()
    }
}

fn eval_hop_pose(t: f32, dur: f32) -> (RigPose, f32) {
    let c = (t / dur).clamp(0.0, 1.0);
    let (mut crouch, mut air, mut land) = (0.0, 0.0, 0.0);
    if c < 0.20 {
        crouch = ((c / 0.20) * FRAC_PI_2).sin();
    } else if c < 0.72 {
        let u = (c - 0.20) / 0.52;
        air = 4.0 * u * (1.0 - u);
    } else {
        land = (((c - 0.72) / 0.28) * PI).sin();
    }
    let hop_y = air * 20.0;
    let sq = crouch.max(land * 0.85);
    let r_h = -sq * 40.0 - air * 46.0;
    let r_k = sq * 74.0 + air * 78.0;
    let l_h = -sq * 40.0 + air * 14.0;
    let l_k = sq * 74.0 + air * 42.0;
    let p = RigPose {
        py: leg_len(r_h, r_k).max(leg_len(l_h, l_k)),
        w_x: sq * 22.0 - air * 6.0,
        h_x: -air * 16.0 + sq * 6.0,
        r_sh_x: sq * 20.0 - air * 136.0,
        r_sh_z: -8.0 - air * 26.0,
        r_el_x: -18.0 - air * 28.0,
        l_sh_x: sq * 20.0 - air * 126.0,
        l_sh_z: 8.0 + air * 26.0,
        l_el_x: -18.0 - air * 28.0,
        r_hip_x: r_h,
        r_hip_z: -3.0,
        r_knee_x: r_k,
        l_hip_x: l_h,
        l_hip_z: 3.0,
        l_knee_x: l_k,
        ..RigPose::empty()
    };
    (p, hop_y)
}

fn eval_tap_card_pose(t: f32, side: f32) -> RigPose {
    let tap = (t * 7.5).sin().max(0.0);
    RigPose {
        py: 11.4,
        w_x: 12.0,
        w_y: -side * 24.0,
        h_x: -8.0,
        h_y: -side * 16.0,
        r_sh_x: if side > 0.0 { -92.0 - tap * 22.0 } else { -14.0 },
        r_sh_z: -8.0,
        r_el_x: if side > 0.0 { -42.0 + tap * 28.0 } else { -18.0 },
        l_sh_x: if side < 0.0 { -92.0 - tap * 22.0 } else { -14.0 },
        l_sh_z: 8.0,
        l_el_x: if side < 0.0 { -42.0 + tap * 28.0 } else { -18.0 },
        r_hip_x: -10.0,
        r_hip_z: -3.0,
        r_knee_x: 18.0,
        l_hip_x: -10.0,
        l_hip_z: 3.0,
        l_knee_x: 18.0,
        ..RigPose::empty()
    }
}

fn eval_catch_pose(t: f32, dur: f32) -> (RigPose, f32) {
    let c = (t / dur).clamp(0.0, 1.0);
    let air = if c < 0.65 { 4.0 * (c / 0.65) * (1.0 - c / 0.65) } else { 0.0 };
    let reach = if c < 0.72 { ((c / 0.72) * PI * 0.85).sin() } else { 0.0 };
    let hop_y = air * 13.0;
    let p = RigPose {
        py: 10.6,
        w_x: 28.0 * reach,
        h_x: -18.0 * reach,
        r_sh_x: -118.0 * reach - 12.0,
        r_sh_z: -20.0,
        r_el_x: -16.0,
        l_sh_x: -118.0 * reach - 12.0,
        l_sh_z: 20.0,
        l_el_x: -16.0,
        r_hip_x: -28.0 * air - 8.0,
        r_hip_z: -4.0,
        r_knee_x: 52.0 * air + 14.0,
        l_hip_x: 18.0 * air - 8.0,
        l_hip_z: 4.0,
        l_knee_x: 36.0 * air + 14.0,
        ..RigPose::empty()
    };
    (p, hop_y)
}

fn eval_sit_card_pose(t: f32) -> RigPose {
    let kick = (t * 4.6).sin();
    let b = (t * 2.2).sin();
    RigPose {
        py: 6.4,
        w_x: -10.0 + b * 2.0,
        w_y: kick * 3.0,
        h_x: -4.0 + b * 2.0,
        h_y: (t * 1.1).sin() * 18.0,
        h_z: (t * 1.1).sin() * 4.0,
        r_sh_x: 24.0,
        r_sh_z: -16.0,
        r_el_x: -14.0,
        l_sh_x: 24.0,
        l_sh_z: 16.0,
        l_el_x: -14.0,
        r_hip_x: -88.0,
        r_hip_z: -4.0,
        r_knee_x: 74.0 + kick * 26.0,
        l_hip_x: -88.0,
        l_hip_z: 4.0,
        l_knee_x: 74.0 - kick * 26.0,
        ..RigPose::empty()
    }
}

fn eval_climb_pose(t: f32) -> RigPose {
    let s = (t * 9.5).sin();
    RigPose {
        py: 10.6,
        w_x: 16.0,
        w_y: s * 8.0,
        w_z: s * 4.0,
        h_x: -28.0,
        r_sh_x: -125.0 - s * 32.0,
        r_sh_z: -12.0,
        r_el_x: -48.0 + s * 22.0,
        l_sh_x: -125.0 + s * 32.0,
        l_sh_z: 12.0,
        l_el_x: -48.0 - s * 22.0,
        r_hip_x: -38.0 + s * 26.0,
        r_hip_z: -4.0,
        r_knee_x: 62.0 - s * 22.0,
        l_hip_x: -38.0 - s * 26.0,
        l_hip_z: 4.0,
        l_knee_x: 62.0 + s * 22.0,
        ..RigPose::empty()
    }
}

fn eval_mantle_pose(u: f32) -> RigPose {
    let k = (u * PI).sin();
    RigPose {
        py: 8.6 + k * 2.2,
        w_x: 24.0 * (1.0 - u),
        h_x: -12.0 * (1.0 - u),
        r_sh_x: -84.0 * (1.0 - u) + 12.0 * u,
        r_sh_z: -16.0,
        r_el_x: -44.0 * (1.0 - u),
        l_sh_x: -84.0 * (1.0 - u) + 12.0 * u,
        l_sh_z: 16.0,
        l_el_x: -44.0 * (1.0 - u),
        r_hip_x: -76.0,
        r_hip_z: -4.0,
        r_knee_x: 84.0,
        l_hip_x: -76.0,
        l_hip_z: 4.0,
        l_knee_x: 84.0,
        ..RigPose::empty()
    }
}

fn eval_arc_jump_pose(u: f32) -> RigPose {
    let air = 4.0 * u * (1.0 - u);
    RigPose {
        py: 12.0 - air * 1.4,
        w_x: -6.0 * air + 10.0 * (1.0 - air),
        h_x: -14.0 * air,
        r_sh_x: -132.0 * air - 10.0,
        r_sh_z: -26.0,
        r_el_x: -34.0,
        l_sh_x: -124.0 * air - 10.0,
        l_sh_z: 26.0,
        l_el_x: -34.0,
        r_hip_x: -48.0 * air,
        r_hip_z: -4.0,
        r_knee_x: 78.0 * air,
        l_hip_x: 16.0 * air,
        l_hip_z: 4.0,
        l_knee_x: 44.0 * air,
        ..RigPose::empty()
    }
}

fn eval_stand_pose(t: f32) -> RigPose {
    let b = (t * 3.0).sin();
    RigPose {
        py: 12.0,
        w_x: 2.0 + b * 1.5,
        h_x: -4.0,
        h_y: (t * 2.2).sin() * 14.0,
        r_sh_x: -6.0,
        r_sh_z: -6.0,
        r_el_x: -14.0,
        l_sh_x: -6.0,
        l_sh_z: 6.0,
        l_el_x: -14.0,
        r_hip_z: -2.5,
        r_knee_x: 2.0,
        l_hip_z: 2.5,
        l_knee_x: 2.0,
        ..RigPose::empty()
    }
}

fn eval_test_jump_pose(u: f32) -> (RigPose, f32) {
    let (mut crouch, mut air, mut land) = (0.0, 0.0, 0.0);
    if u < 0.28 {
        crouch = ((u / 0.28) * FRAC_PI_2).sin();
    } else if u < 0.72 {
        let v = (u - 0.28) / 0.44;
        air = 4.0 * v * (1.0 - v);
    } else {
        land = (((u - 0.72) / 0.28) * PI).sin();
    }
    let hop_y = air * 6.5;
    let sq = crouch.max(land * 0.85);
    let r_h = -sq * 34.0 - air * 22.0;
    let r_k = sq * 62.0 + air * 40.0;
    let p = RigPose {
        py: leg_len(r_h, r_k).max(5.5),
        w_x: sq * 18.0 - air * 4.0,
        h_x: -6.0 * air + sq * 6.0,
        r_sh_x: sq * 16.0 - air * 52.0,
        r_sh_z: -10.0,
        r_el_x: -24.0 - air * 18.0,
        l_sh_x: sq * 16.0 - air * 52.0,
        l_sh_z: 10.0,
        l_el_x: -24.0 - air * 18.0,
        r_hip_x: r_h,
        r_hip_z: -3.0,
        r_knee_x: r_k,
        l_hip_x: r_h,
        l_hip_z: 3.0,
        l_knee_x: r_k,
        ..RigPose::empty()
    };
    (p, hop_y)
}

fn eval_jump_prep_pose(u: f32) -> RigPose {
    let k = (u.clamp(0.0, 1.0) * FRAC_PI_2).sin();
    let r_h = -48.0 * k;
    let r_k = 84.0 * k;
    RigPose {
        py: leg_len(r_h, r_k).max(6.0),
        w_x: 32.0 * k,
        h_x: -22.0 * k,
        r_sh_x: 38.0 * k,
        r_sh_z: -10.0,
        r_el_x: -26.0 * k,
        l_sh_x: 38.0 * k,
        l_sh_z: 10.0,
        l_el_x: -26.0 * k,
        r_hip_x: r_h,
        r_hip_z: -4.0,
        r_knee_x: r_k,
        l_hip_x: r_h,
        l_hip_z: 4.0,
        l_knee_x: r_k,
        ..RigPose::empty()
    }
}

fn eval_land_stand_pose(u: f32) -> RigPose {
    let sq = (1.0 - u.clamp(0.0, 1.0)).powf(1.6);
    let r_h = -44.0 * sq;
    let r_k = 78.0 * sq;
    RigPose {
        py: leg_len(r_h, r_k).max(6.0),
        w_x: 24.0 * sq,
        h_x: 10.0 * sq - 4.0 * (1.0 - sq),
        r_sh_x: -48.0 * sq - 6.0,
        r_sh_z: -14.0 * sq - 6.0,
        r_el_x: -28.0 * sq - 12.0,
        l_sh_x: -48.0 * sq - 6.0,
        l_sh_z: 14.0 * sq + 6.0,
        l_el_x: -28.0 * sq - 12.0,
        r_hip_x: r_h,
        r_hip_z: -3.0,
        r_knee_x: r_k,
        l_hip_x: r_h,
        l_hip_z: 3.0,
        l_knee_x: r_k,
        ..RigPose::empty()
    }
}

fn eval_hang_notch_pose(t: f32) -> RigPose {
    let sw = (t * 3.4).sin();
    let kick = (t * 5.2).sin();
    RigPose {
        py: 12.0,
        w_x: 4.0,
        w_y: sw * 6.0,
        w_z: sw * 7.0,
        h_x: -12.0,
        h_y: sw * 12.0,
        h_z: -sw * 5.0,
        r_sh_x: -168.0,
        r_sh_z: -10.0,
        r_el_x: -12.0,
        l_sh_x: -168.0,
        l_sh_z: 10.0,
        l_el_x: -12.0,
        r_hip_x: -14.0 + kick * 16.0,
        r_hip_z: -4.0,
        r_knee_x: 28.0 + kick.max(0.0) * 26.0,
        l_hip_x: -14.0 - kick * 16.0,
        l_hip_z: 4.0,
        l_knee_x: 28.0 + (-kick).max(0.0) * 26.0,
        ..RigPose::empty()
    }
}

fn eval_hold_dangle_pose(t: f32, shake: f32) -> RigPose {
    let kick_freq = 5.5 + shake * 12.0;
    let kick_amp = 18.0 + shake * 38.0;
    let k = (t * kick_freq).sin();
    RigPose {
        py: 12.0,
        w_x: 4.0 + shake * 8.0,
        w_y: (t * 7.5).sin() * (6.0 + shake * 14.0),
        w_z: (t * 6.0).sin() * shake * 10.0,
        h_x: -14.0 - shake * 8.0,
        h_y: (t * 4.5).sin() * (10.0 + shake * 18.0),
        h_z: k * shake * 10.0,
        r_sh_x: -172.0,
        r_sh_z: 22.0 - shake * 4.0,
        r_el_x: -14.0 - shake * 8.0,
        l_sh_x: -172.0,
        l_sh_z: -22.0 + shake * 4.0,
        l_el_x: -14.0 - shake * 8.0,
        r_hip_x: -14.0 + k * kick_amp,
        r_hip_z: -5.0 - shake * 10.0,
        r_knee_x: 28.0 + k.max(0.0) * (24.0 + shake * 42.0),
        l_hip_x: -14.0 - k * kick_amp,
        l_hip_z: 5.0 + shake * 10.0,
        l_knee_x: 28.0 + (-k).max(0.0) * (24.0 + shake * 42.0),
        ..RigPose::empty()
    }
}

fn eval_thrown_pose(t: f32) -> RigPose {
    let flail = (t * 15.0).sin();
    RigPose {
        py: 11.2,
        w_x: 12.0,
        w_z: flail * 8.0,
        h_x: -18.0,
        h_y: flail * 12.0,
        r_sh_x: -135.0 + flail * 28.0,
        r_sh_z: -38.0,
        r_el_x: -26.0,
        l_sh_x: -135.0 - flail * 28.0,
        l_sh_z: 38.0,
        l_el_x: -26.0,
        r_hip_x: -26.0 + flail * 28.0,
        r_hip_z: -8.0,
        r_knee_x: 48.0,
        l_hip_x: -26.0 - flail * 28.0,
        l_hip_z: 8.0,
        l_knee_x: 48.0,
        ..RigPose::empty()
    }
}

fn eval_hifive_pose(u: f32, side: f32, char_cy: f32, target_y: f32) -> (RigPose, f32) {
    let dy = ((char_cy - target_y) / 110.0).clamp(-0.5, 0.9);
    let pitch_lift = dy * 20.0;
    let sgn = if side < 0.0 { -1.0 } else { 1.0 };

    let (sh_x, sh_z, el_x, waist_y, waist_x, hop, head_x) = if u < 0.32 {
        let k = ((u / 0.32) * FRAC_PI_2).sin();
        (
            -10.0 - (142.0 + pitch_lift * 0.6) * k,
            sgn * (8.0 + 26.0 * k),
            -14.0 - 46.0 * k,
            -side * 16.0 * k,
            -4.0 * k,
            0.0,
            -12.0 * k,
        )
    } else if u < 0.56 {
        let v = (u - 0.32) / 0.24;
        let slap = (v * FRAC_PI_2).sin();
        (
            -152.0 + slap * (36.0 - pitch_lift * 0.5),
            sgn * (34.0 - slap * 22.0),
            -60.0 + slap * 46.0,
            -side * 16.0 + side * 28.0 * slap,
            -4.0 + 14.0 * slap,
            (v * PI).sin() * 5.5,
            -14.0 + 4.0 * slap,
        )
    } else if u < 0.78 {
        let v = (u - 0.56) / 0.22;
        let nod = (v * PI).sin() * 8.0;
        (
            -116.0 - pitch_lift * 0.5,
            sgn * 12.0,
            -14.0,
            side * 12.0,
            10.0,
            0.0,
            -10.0 + nod,
        )
    } else {
        let v = (u - 0.78) / 0.22;
        let ease = 1.0 - (v * v * (3.0 - 2.0 * v));
        (
            -10.0 + (-106.0 - pitch_lift * 0.5) * ease,
            sgn * (8.0 + 4.0 * ease),
            -14.0,
            side * 12.0 * ease,
            10.0 * ease,
            0.0,
            -10.0 * ease,
        )
    };
    let p = RigPose {
        py: 12.0 - if hop > 0.0 { 0.6 } else { 0.0 },
        w_x: waist_x,
        w_y: waist_y,
        w_z: if u < 0.78 { side * 3.0 } else { 0.0 },
        h_x: head_x,
        h_y: side * 12.0,
        h_z: -side * 5.0,
        r_sh_x: if side < 0.0 { sh_x } else { -10.0 },
        r_sh_z: if side < 0.0 { sh_z } else { -10.0 },
        r_el_x: if side < 0.0 { el_x } else { -22.0 },
        l_sh_x: if side > 0.0 { sh_x } else { -10.0 },
        l_sh_z: if side > 0.0 { sh_z } else { 10.0 },
        l_el_x: if side > 0.0 { el_x } else { -22.0 },
        r_hip_x: if side < 0.0 { -10.0 } else { 6.0 },
        r_hip_z: -4.0,
        r_knee_x: if hop > 0.0 { 22.0 } else { 12.0 },
        l_hip_x: if side > 0.0 { -10.0 } else { 6.0 },
        l_hip_z: 4.0,
        l_knee_x: if hop > 0.0 { 22.0 } else { 12.0 },
        ..RigPose::empty()
    };
    (p, hop)
}

// =========================================================================
// Minimal 4x4 Matrix Math + 3D Box Face Rasterizer into Iced Mesh::Solid
// =========================================================================

type Mat4 = [f32; 16]; // column-major
type Vec3 = [f32; 3];

fn m_ident() -> Mat4 {
    [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0]
}

fn m_mul(a: Mat4, b: Mat4) -> Mat4 {
    let mut o = [0.0f32; 16];
    for c in 0..4 {
        for r in 0..4 {
            o[c * 4 + r] = a[r] * b[c * 4]
                + a[4 + r] * b[c * 4 + 1]
                + a[8 + r] * b[c * 4 + 2]
                + a[12 + r] * b[c * 4 + 3];
        }
    }
    o
}

fn m_trans(x: f32, y: f32, z: f32) -> Mat4 {
    let mut m = m_ident();
    m[12] = x;
    m[13] = y;
    m[14] = z;
    m
}

fn m_scale(s: f32) -> Mat4 {
    let mut m = m_ident();
    m[0] = s;
    m[5] = s;
    m[10] = s;
    m
}

/// Three.js default Euler XYZ (`Rx * Ry * Rz`)
fn m_euler_xyz(rx_deg: f32, ry_deg: f32, rz_deg: f32) -> Mat4 {
    let (sx, cx) = rx_deg.to_radians().sin_cos();
    let (sy, cy) = ry_deg.to_radians().sin_cos();
    let (sz, cz) = rz_deg.to_radians().sin_cos();
    let rx = [1.0, 0.0, 0.0, 0.0, 0.0, cx, sx, 0.0, 0.0, -sx, cx, 0.0, 0.0, 0.0, 0.0, 1.0];
    let ry = [cy, 0.0, -sy, 0.0, 0.0, 1.0, 0.0, 0.0, sy, 0.0, cy, 0.0, 0.0, 0.0, 0.0, 1.0];
    let rz = [cz, sz, 0.0, 0.0, -sz, cz, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
    m_mul(rx, m_mul(ry, rz))
}

fn xf_pt(m: Mat4, p: Vec3) -> Vec3 {
    [
        m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12],
        m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13],
        m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14],
    ]
}

fn xf_dir(m: Mat4, p: Vec3) -> Vec3 {
    let v = [
        m[0] * p[0] + m[4] * p[1] + m[8] * p[2],
        m[1] * p[0] + m[5] * p[1] + m[9] * p[2],
        m[2] * p[0] + m[6] * p[1] + m[10] * p[2],
    ];
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
    [v[0] / len, v[1] / len, v[2] / len]
}

fn v_dot(a: Vec3, b: Vec3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn v_sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn v_add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn v_norm(a: Vec3) -> Vec3 {
    let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt().max(1e-6);
    [a[0] / l, a[1] / l, a[2] / l]
}

fn root_matrix(x: f32, y: f32, z: f32, yaw_rad: f32, roll_rad: f32, scale: f32) -> Mat4 {
    m_mul(
        m_trans(x, y, z),
        m_mul(m_euler_xyz(0.0, yaw_rad.to_degrees(), roll_rad.to_degrees()), m_scale(scale)),
    )
}

fn hand_world_tips(root_m: Mat4, pose: &RigPose) -> (Vec3, Vec3) {
    let pel = m_mul(root_m, m_mul(m_trans(pose.px, pose.py, pose.pz), m_euler_xyz(pose.p_rot_x, pose.p_rot_y, pose.p_rot_z)));
    let waist = m_mul(pel, m_euler_xyz(pose.w_x, pose.w_y, pose.w_z));
    let l_sh = m_mul(waist, m_mul(m_trans(6.0, 10.0, 0.0), m_euler_xyz(pose.l_sh_x, pose.l_sh_y, pose.l_sh_z)));
    let l_el = m_mul(l_sh, m_mul(m_trans(0.0, -4.0, 0.0), m_euler_xyz(pose.l_el_x, 0.0, 0.0)));
    let r_sh = m_mul(waist, m_mul(m_trans(-6.0, 10.0, 0.0), m_euler_xyz(pose.r_sh_x, pose.r_sh_y, pose.r_sh_z)));
    let r_el = m_mul(r_sh, m_mul(m_trans(0.0, -4.0, 0.0), m_euler_xyz(pose.r_el_x, 0.0, 0.0)));
    (xf_pt(l_el, [0.0, -5.8, 0.0]), xf_pt(r_el, [0.0, -5.8, 0.0]))
}

#[derive(Clone, Copy)]
struct BoxUv {
    // (u, v, w, h) in 64x64 skin space for each face: Top, Bot, PosX(+x), NegX(-x), Front(+z), Back(-z)
    top: (usize, usize, usize, usize),
    bot: (usize, usize, usize, usize),
    px: (usize, usize, usize, usize),
    nx: (usize, usize, usize, usize),
    pz: (usize, usize, usize, usize),
    nz: (usize, usize, usize, usize),
}

const UV_HEAD: BoxUv = BoxUv {
    px: (0, 8, 8, 8),
    pz: (8, 8, 8, 8),
    nx: (16, 8, 8, 8),
    nz: (24, 8, 8, 8),
    top: (8, 0, 8, 8),
    bot: (16, 0, 8, 8),
};
const UV_HAT: BoxUv = BoxUv {
    px: (32, 8, 8, 8),
    pz: (40, 8, 8, 8),
    nx: (48, 8, 8, 8),
    nz: (56, 8, 8, 8),
    top: (40, 0, 8, 8),
    bot: (48, 0, 8, 8),
};
const UV_TORSO: BoxUv = BoxUv {
    px: (16, 20, 4, 12),
    pz: (20, 20, 8, 12),
    nx: (28, 20, 4, 12),
    nz: (32, 20, 8, 12),
    top: (20, 16, 8, 4),
    bot: (28, 16, 8, 4),
};
const UV_JACKET: BoxUv = BoxUv {
    px: (16, 36, 4, 12),
    pz: (20, 36, 8, 12),
    nx: (28, 36, 4, 12),
    nz: (32, 36, 8, 12),
    top: (20, 32, 8, 4),
    bot: (28, 32, 8, 4),
};
const UV_R_ARM_UP: BoxUv = BoxUv {
    px: (40, 20, 4, 6),
    pz: (44, 20, 4, 6),
    nx: (48, 20, 4, 6),
    nz: (52, 20, 4, 6),
    top: (44, 16, 4, 4),
    bot: (44, 25, 4, 1),
};
const UV_R_ARM_LO: BoxUv = BoxUv {
    px: (40, 26, 4, 6),
    pz: (44, 26, 4, 6),
    nx: (48, 26, 4, 6),
    nz: (52, 26, 4, 6),
    top: (44, 26, 4, 1),
    bot: (48, 16, 4, 4),
};
const UV_L_ARM_UP: BoxUv = BoxUv {
    px: (32, 52, 4, 6),
    pz: (36, 52, 4, 6),
    nx: (40, 52, 4, 6),
    nz: (44, 52, 4, 6),
    top: (36, 48, 4, 4),
    bot: (36, 57, 4, 1),
};
const UV_L_ARM_LO: BoxUv = BoxUv {
    px: (32, 58, 4, 6),
    pz: (36, 58, 4, 6),
    nx: (40, 58, 4, 6),
    nz: (44, 58, 4, 6),
    top: (36, 58, 4, 1),
    bot: (40, 48, 4, 4),
};
const UV_R_LEG_UP: BoxUv = BoxUv {
    px: (0, 20, 4, 6),
    pz: (4, 20, 4, 6),
    nx: (8, 20, 4, 6),
    nz: (12, 20, 4, 6),
    top: (4, 16, 4, 4),
    bot: (4, 25, 4, 1),
};
const UV_R_LEG_LO: BoxUv = BoxUv {
    px: (0, 26, 4, 6),
    pz: (4, 26, 4, 6),
    nx: (8, 26, 4, 6),
    nz: (12, 26, 4, 6),
    top: (4, 26, 4, 1),
    bot: (8, 16, 4, 4),
};
const UV_L_LEG_UP: BoxUv = BoxUv {
    px: (16, 52, 4, 6),
    pz: (20, 52, 4, 6),
    nx: (24, 52, 4, 6),
    nz: (28, 52, 4, 6),
    top: (20, 48, 4, 4),
    bot: (20, 57, 4, 1),
};
const UV_L_LEG_LO: BoxUv = BoxUv {
    px: (16, 58, 4, 6),
    pz: (20, 58, 4, 6),
    nx: (24, 58, 4, 6),
    nz: (28, 58, 4, 6),
    top: (20, 58, 4, 1),
    bot: (24, 48, 4, 4),
};

struct ProjectedQuad {
    pts: [[f32; 2]; 4],
    depth: f32,
    rgba: color::Packed,
}

#[derive(Clone, Copy)]
struct CameraProj {
    cam_pos: Vec3,
    target: Vec3,
    fov_deg: f32,
    bounds: Rectangle,
    axis_y_slope: f32,
}

impl CameraProj {
    fn project(&self, p: Vec3) -> Option<([f32; 2], f32)> {
        let z = p[2];
        let d = self.cam_pos[2] - z;
        if d < 1.5 {
            return None;
        }
        let hh = d * (self.fov_deg * 0.5).to_radians().tan();
        let hw = hh * (self.bounds.width.max(1.0) / self.bounds.height.max(1.0));
        let axis_y = self.cam_pos[1] + (self.target[1] - self.cam_pos[1]) * (d / self.cam_pos[2]);
        let sx = self.bounds.x + ((p[0] - self.cam_pos[0]) / hw * 0.5 + 0.5) * self.bounds.width;
        let _ = self.axis_y_slope;
        let sy = self.bounds.y + (0.5 - (p[1] - axis_y) / (hh * 2.0)) * self.bounds.height;
        Some(([sx, sy], -d))
    }
}

fn shade_color(px: [u8; 4], normal: Vec3, accent: Color) -> color::Packed {
    let key_dir = v_norm([18.0, 20.0, 62.0]);
    let rim_dir = v_norm([-30.0, 14.0, 52.0]);
    let n_dot_k = v_dot(normal, key_dir).max(0.0);
    let n_dot_r = v_dot(normal, rim_dir).max(0.0);
    let hemi = 0.44 + 0.14 * normal[1].max(-0.5);
    let lum = (hemi + n_dot_k * 0.62).clamp(0.28, 1.08);
    let rim = (n_dot_r.powf(2.0) * 0.18).clamp(0.0, 0.22);

    let r = ((px[0] as f32 / 255.0) * lum + accent.r * rim).clamp(0.0, 1.0);
    let g = ((px[1] as f32 / 255.0) * lum + accent.g * rim).clamp(0.0, 1.0);
    let b = ((px[2] as f32 / 255.0) * lum + accent.b * rim).clamp(0.0, 1.0);
    let a = px[3] as f32 / 255.0;
    color::pack(Color::from_rgba(r, g, b, a))
}

#[allow(clippy::too_many_arguments)]
fn emit_box_textured(
    out: &mut Vec<ProjectedQuad>,
    model: Mat4,
    size: Vec3,
    offset: Vec3,
    uv: BoxUv,
    skin: &SkinTex,
    cam: CameraProj,
    accent: Color,
    is_overlay: bool,
) {
    let hx = size[0] * 0.5;
    let hy = size[1] * 0.5;
    let hz = size[2] * 0.5;
    let c = offset;

    // 6 faces: (origin on face bottom-left in local space, u-axis full span, v-axis full span (top-to-bottom), normal, uv rect)
    let faces: [(Vec3, Vec3, Vec3, Vec3, (usize, usize, usize, usize)); 6] = [
        // Front (+Z)
        ([c[0] - hx, c[1] + hy, c[2] + hz], [size[0], 0.0, 0.0], [0.0, -size[1], 0.0], [0.0, 0.0, 1.0], uv.pz),
        // Back (-Z)
        ([c[0] + hx, c[1] + hy, c[2] - hz], [-size[0], 0.0, 0.0], [0.0, -size[1], 0.0], [0.0, 0.0, -1.0], uv.nz),
        // +X side (viewer's right when facing front -> character left side)
        ([c[0] + hx, c[1] + hy, c[2] + hz], [0.0, 0.0, -size[2]], [0.0, -size[1], 0.0], [1.0, 0.0, 0.0], uv.nx),
        // -X side (character right side)
        ([c[0] - hx, c[1] + hy, c[2] - hz], [0.0, 0.0, size[2]], [0.0, -size[1], 0.0], [-1.0, 0.0, 0.0], uv.px),
        // Top (+Y)
        ([c[0] - hx, c[1] + hy, c[2] - hz], [size[0], 0.0, 0.0], [0.0, 0.0, size[2]], [0.0, 1.0, 0.0], uv.top),
        // Bottom (-Y)
        ([c[0] - hx, c[1] - hy, c[2] + hz], [size[0], 0.0, 0.0], [0.0, 0.0, -size[2]], [0.0, -1.0, 0.0], uv.bot),
    ];

    for (orig, u_vec, v_vec, l_norm, (su, sv, sw, sh)) in faces {
        let w_norm = xf_dir(model, l_norm);
        let center_w = xf_pt(model, [orig[0] + u_vec[0] * 0.5 + v_vec[0] * 0.5, orig[1] + u_vec[1] * 0.5 + v_vec[1] * 0.5, orig[2] + u_vec[2] * 0.5 + v_vec[2] * 0.5]);
        let to_cam = v_sub(cam.cam_pos, center_w);
        if v_dot(w_norm, to_cam) <= 0.0 {
            continue;
        }
        let du = [u_vec[0] / sw as f32, u_vec[1] / sw as f32, u_vec[2] / sw as f32];
        let dv = [v_vec[0] / sh as f32, v_vec[1] / sh as f32, v_vec[2] / sh as f32];

        for ry in 0..sh {
            let mut rx = 0;
            while rx < sw {
                let px = skin.sample(su + rx, sv + ry);
                if is_overlay && px[3] < 24 {
                    rx += 1;
                    continue;
                }
                // Run-length batch identical pixels on the same scanline for super fast Mesh::Solid
                let mut run = 1;
                while rx + run < sw && skin.sample(su + rx + run, sv + ry) == px {
                    run += 1;
                }
                let f0 = rx as f32;
                let f1 = (rx + run) as f32;
                let g0 = ry as f32;
                let g1 = (ry + 1) as f32;
                let p00 = xf_pt(model, v_add(orig, v_add([du[0] * f0, du[1] * f0, du[2] * f0], [dv[0] * g0, dv[1] * g0, dv[2] * g0])));
                let p10 = xf_pt(model, v_add(orig, v_add([du[0] * f1, du[1] * f1, du[2] * f1], [dv[0] * g0, dv[1] * g0, dv[2] * g0])));
                let p11 = xf_pt(model, v_add(orig, v_add([du[0] * f1, du[1] * f1, du[2] * f1], [dv[0] * g1, dv[1] * g1, dv[2] * g1])));
                let p01 = xf_pt(model, v_add(orig, v_add([du[0] * f0, du[1] * f0, du[2] * f0], [dv[0] * g1, dv[1] * g1, dv[2] * g1])));
                if let (Some((s00, z0)), Some((s10, z1)), Some((s11, z2)), Some((s01, z3))) =
                    (cam.project(p00), cam.project(p10), cam.project(p11), cam.project(p01))
                {
                    let avg_z = (z0 + z1 + z2 + z3) * 0.25 + if is_overlay { 0.65 } else { 0.0 };
                    out.push(ProjectedQuad {
                        pts: [s00, s10, s11, s01],
                        depth: avg_z,
                        rgba: shade_color(px, w_norm, accent),
                    });
                }
                rx += run;
            }
        }
    }
}

fn draw_rig(
    out: &mut Vec<ProjectedQuad>,
    root_m: Mat4,
    pose: &RigPose,
    look_yaw: f32,
    look_pitch: f32,
    skin: &SkinTex,
    cam: CameraProj,
    accent: Color,
) {
    let pel = m_mul(root_m, m_mul(m_trans(pose.px, pose.py, pose.pz), m_euler_xyz(pose.p_rot_x, pose.p_rot_y, pose.p_rot_z)));
    let waist = m_mul(pel, m_euler_xyz(pose.w_x, pose.w_y, pose.w_z));
    let head = m_mul(waist, m_mul(m_trans(0.0, 12.15, 0.0), m_euler_xyz(pose.h_x + look_pitch, pose.h_y + look_yaw, pose.h_z)));

    let r_sh = m_mul(waist, m_mul(m_trans(-6.25, 10.0, 0.0), m_euler_xyz(pose.r_sh_x, pose.r_sh_y, pose.r_sh_z)));
    let r_el = m_mul(r_sh, m_mul(m_trans(0.0, -4.0, 0.0), m_euler_xyz(pose.r_el_x, 0.0, 0.0)));
    let l_sh = m_mul(waist, m_mul(m_trans(6.25, 10.0, 0.0), m_euler_xyz(pose.l_sh_x, pose.l_sh_y, pose.l_sh_z)));
    let l_el = m_mul(l_sh, m_mul(m_trans(0.0, -4.0, 0.0), m_euler_xyz(pose.l_el_x, 0.0, 0.0)));

    let r_hip = m_mul(pel, m_mul(m_trans(-2.05, -0.15, 0.0), m_euler_xyz(pose.r_hip_x, 0.0, pose.r_hip_z)));
    let r_knee = m_mul(r_hip, m_mul(m_trans(0.0, -6.0, 0.0), m_euler_xyz(pose.r_knee_x, 0.0, 0.0)));
    let l_hip = m_mul(pel, m_mul(m_trans(2.05, -0.15, 0.0), m_euler_xyz(pose.l_hip_x, 0.0, pose.l_hip_z)));
    let l_knee = m_mul(l_hip, m_mul(m_trans(0.0, -6.0, 0.0), m_euler_xyz(pose.l_knee_x, 0.0, 0.0)));

    emit_box_textured(out, waist, [8.0, 12.0, 4.0], [0.0, 6.0, 0.0], UV_TORSO, skin, cam, accent, false);
    emit_box_textured(out, waist, [8.35, 12.25, 4.4], [0.0, 6.0, 0.0], UV_JACKET, skin, cam, accent, true);
    emit_box_textured(out, head, [8.0, 8.0, 8.0], [0.0, 4.0, 0.0], UV_HEAD, skin, cam, accent, false);
    emit_box_textured(out, head, [8.85, 8.85, 8.85], [0.0, 4.15, 0.0], UV_HAT, skin, cam, accent, true);

    emit_box_textured(out, r_sh, [4.0, 6.0, 4.0], [0.0, -1.0, 0.0], UV_R_ARM_UP, skin, cam, accent, false);
    emit_box_textured(out, r_el, [4.0, 6.0, 4.0], [0.0, -3.0, 0.0], UV_R_ARM_LO, skin, cam, accent, false);
    emit_box_textured(out, l_sh, [4.0, 6.0, 4.0], [0.0, -1.0, 0.0], UV_L_ARM_UP, skin, cam, accent, false);
    emit_box_textured(out, l_el, [4.0, 6.0, 4.0], [0.0, -3.0, 0.0], UV_L_ARM_LO, skin, cam, accent, false);

    emit_box_textured(out, r_hip, [4.0, 6.0, 4.0], [0.0, -3.0, 0.0], UV_R_LEG_UP, skin, cam, accent, false);
    emit_box_textured(out, r_knee, [4.0, 6.0, 4.0], [0.0, -3.0, 0.0], UV_R_LEG_LO, skin, cam, accent, false);
    emit_box_textured(out, l_hip, [4.0, 6.0, 4.0], [0.0, -3.0, 0.0], UV_L_LEG_UP, skin, cam, accent, false);
    emit_box_textured(out, l_knee, [4.0, 6.0, 4.0], [0.0, -3.0, 0.0], UV_L_LEG_LO, skin, cam, accent, false);
}

fn draw_shadow_disc<R: mesh::Renderer>(
    renderer: &mut R,
    cam: CameraProj,
    world_pos: Vec3,
    radius: f32,
    opacity: f32,
    clip_bounds: Rectangle,
) {
    let Some((center, _)) = cam.project(world_pos) else { return };
    let Some((edge, _)) = cam.project([world_pos[0] + radius, world_pos[1], world_pos[2]]) else { return };
    let Some((z_edge, _)) = cam.project([world_pos[0], world_pos[1], world_pos[2] + radius]) else { return };
    let rx = (edge[0] - center[0]).abs().max(4.0);
    let ry = (z_edge[1] - center[1]).abs().max(2.0);
    let segs = 18;
    let mut verts = Vec::with_capacity(segs + 1);
    let mut idxs = Vec::with_capacity(segs * 3);
    verts.push(SolidVertex2D {
        position: center,
        color: color::pack(Color::from_rgba(0.0, 0.0, 0.0, (opacity * 0.58).clamp(0.0, 0.8))),
    });
    for i in 0..segs {
        let ang = (i as f32 / segs as f32) * TAU;
        verts.push(SolidVertex2D {
            position: [center[0] + ang.cos() * rx, center[1] + ang.sin() * ry],
            color: color::pack(Color::from_rgba(0.0, 0.0, 0.0, 0.0)),
        });
        let cur = 1 + i as u32;
        let next = 1 + ((i + 1) % segs) as u32;
        idxs.extend_from_slice(&[0, cur, next]);
    }
    renderer.draw_mesh(Mesh::Solid {
        buffers: Indexed { vertices: verts, indices: idxs },
        transformation: Transformation::IDENTITY,
        clip_bounds,
    });
}

fn draw_quads<R: mesh::Renderer>(renderer: &mut R, mut quads: Vec<ProjectedQuad>, clip_bounds: Rectangle) {
    if quads.is_empty() {
        return;
    }
    quads.sort_by(|a, b| a.depth.total_cmp(&b.depth));
    let mut verts = Vec::with_capacity(quads.len() * 4);
    let mut idxs = Vec::with_capacity(quads.len() * 6);
    for (qi, q) in quads.iter().enumerate() {
        let b = (qi * 4) as u32;
        for pt in q.pts {
            verts.push(SolidVertex2D { position: pt, color: q.rgba });
        }
        idxs.extend_from_slice(&[b, b + 1, b + 2, b, b + 2, b + 3]);
    }
    renderer.draw_mesh(Mesh::Solid {
        buffers: Indexed { vertices: verts, indices: idxs },
        transformation: Transformation::IDENTITY,
        clip_bounds,
    });
}

fn draw_effect_ring<R: mesh::Renderer>(
    renderer: &mut R,
    ef: &EffectRing,
    now: Instant,
    accent: Color,
    clip_bounds: Rectangle,
) {
    let t = (now.duration_since(ef.born).as_secs_f32() / ef.life_secs).clamp(0.0, 1.0);
    let ease = 1.0 - (1.0 - t).powi(3);
    let (r0, r1, stroke, col) = if ef.spark {
        (6.0 + ease * 24.0, 8.0 + ease * 26.0, 2.5, Color::from_rgba(0.992, 0.878, 0.278, (1.0 - t) * 0.92))
    } else {
        (6.0 + ease * 20.0, 7.6 + ease * 21.6, 2.0, Color { a: (1.0 - t) * 0.88, ..accent })
    };
    let _ = r1;
    let segs = 24;
    let mut verts = Vec::with_capacity(segs * 2);
    let mut idxs = Vec::with_capacity(segs * 6);
    let packed = color::pack(col);
    for i in 0..segs {
        let ang = (i as f32 / segs as f32) * TAU;
        let (sa, ca) = ang.sin_cos();
        verts.push(SolidVertex2D { position: [ef.x + ca * r0, ef.y + sa * r0], color: packed });
        verts.push(SolidVertex2D { position: [ef.x + ca * (r0 + stroke), ef.y + sa * (r0 + stroke)], color: packed });
        let b = (i * 2) as u32;
        let nb = (((i + 1) % segs) * 2) as u32;
        idxs.extend_from_slice(&[b, nb, nb + 1, b, nb + 1, b + 1]);
    }
    renderer.draw_mesh(Mesh::Solid {
        buffers: Indexed { vertices: verts, indices: idxs },
        transformation: Transformation::IDENTITY,
        clip_bounds,
    });
}

// =========================================================================
// Iced Widgets: Borderless Hero Widget + Live Overlay Layer + Layout Tracker
// =========================================================================

pub fn hero_widget<'a, M: 'a>(state: &'a CompanionState, width: f32, height: f32) -> Element<'a, M> {
    Element::new(HeroCompanionWidget { state, width, height })
}

pub fn roam_layer<'a, M: 'a>(state: &'a CompanionState, layer: RenderLayer) -> Element<'a, M> {
    Element::new(RoamCompanionWidget { state, layer })
}

pub fn track_box<'a, M: 'a + 'static>(
    layout_ref: Rc<RefCell<LayoutSnapshot>>,
    kind: TargetKind,
    inner: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    Element::new(TrackerWidget {
        layout_ref,
        kind,
        content: inner.into(),
    })
}

struct HeroCompanionWidget<'a> {
    state: &'a CompanionState,
    width: f32,
    height: f32,
}

impl<'a, Message, Theme, Renderer> Widget<Message, Theme, Renderer> for HeroCompanionWidget<'a>
where
    Renderer: renderer::Renderer + mesh::Renderer,
{
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(self.width), Length::Fixed(self.height))
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, self.width, self.height)
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: iced::mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        self.state.layout.borrow_mut().hero_stage = Some(bounds);
        if self.state.live {
            return;
        }
        let look_yaw = ((self.state.last_pointer.x - (bounds.x + bounds.width * 0.5)) / 420.0 * 26.0).clamp(-26.0, 26.0);
        let look_pitch = ((self.state.last_pointer.y - (bounds.y + bounds.height * 0.35)) / 360.0 * 18.0).clamp(-16.0, 18.0);
        let cam = CameraProj {
            cam_pos: [0.0, 16.5, 66.0],
            target: [0.0, 15.5, 0.0],
            fov_deg: 34.0,
            bounds,
            axis_y_slope: 0.0,
        };
        let clip = bounds.intersection(viewport).unwrap_or(bounds);
        draw_shadow_disc(renderer, cam, [0.0, 0.05, 0.0], 11.5, 0.9, clip);
        let mut quads = Vec::with_capacity(420);
        let root_m = root_matrix(0.0, 0.0, 0.0, self.state.hero_yaw, 0.0, 1.0);
        draw_rig(&mut quads, root_m, &self.state.hero_pose, look_yaw, look_pitch, &self.state.skin, cam, theme::accent());
        draw_quads(renderer, quads, clip);
    }
}

struct RoamCompanionWidget<'a> {
    state: &'a CompanionState,
    layer: RenderLayer,
}

impl<'a, Message, Theme, Renderer> Widget<Message, Theme, Renderer> for RoamCompanionWidget<'a>
where
    Renderer: renderer::Renderer + mesh::Renderer,
{
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        let size = limits.max();
        if self.layer == RenderLayer::Front {
            self.state.layout.borrow_mut().window = size;
        }
        layout::Node::new(size)
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: iced::mouse::Cursor,
        viewport: &Rectangle,
    ) {
        if self.state.live && self.state.walker.layer == self.layer {
            let bounds = layout.bounds();
            let cam = CameraProj {
                cam_pos: [0.0, CAM_Y, CAM_Z],
                target: [0.0, TARGET_Y, 0.0],
                fov_deg: ROAM_FOV_DEG,
                bounds,
                axis_y_slope: 0.0,
            };
            let clip = *viewport;
            let wy = self.state.walker.y + self.state.walker.hop_y;
            let ao_alpha = (1.0 - (wy - ROAM_FLOOR_Y) / 38.0).clamp(0.06, 1.0);
            draw_shadow_disc(renderer, cam, [self.state.walker.x, ROAM_FLOOR_Y + 0.05, self.state.walker.z], 11.0 * ROAM_SCALE, ao_alpha, clip);

            let mut quads = Vec::with_capacity(420);
            let root_m = root_matrix(
                self.state.walker.x,
                wy,
                self.state.walker.z,
                self.state.walker.yaw,
                self.state.roll_z,
                ROAM_SCALE,
            );
            draw_rig(&mut quads, root_m, &self.state.roam_pose, 0.0, 0.0, &self.state.skin, cam, theme::accent());
            draw_quads(renderer, quads, clip);

            let now = Instant::now();
            for ef in &self.state.effects {
                draw_effect_ring(renderer, ef, now, theme::accent(), clip);
            }
        }
        if self.layer == RenderLayer::Behind {
            let mut snap = self.state.layout.borrow_mut();
            snap.cards.clear();
            snap.hero = None;
            snap.hero_stage = None;
            snap.notch = None;
        }
    }
}

struct TrackerWidget<'a, Message> {
    layout_ref: Rc<RefCell<LayoutSnapshot>>,
    kind: TargetKind,
    content: Element<'a, Message>,
}

impl<'a, Message> Widget<Message, iced::Theme, iced::Renderer> for TrackerWidget<'a, Message> {
    fn tag(&self) -> widget::tree::Tag {
        self.content.as_widget().tag()
    }

    fn state(&self) -> widget::tree::State {
        self.content.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        let child_node = self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits);
        layout::Node::with_children(child_node.size(), vec![child_node])
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: iced::mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        {
            let mut snap = self.layout_ref.borrow_mut();
            match &self.kind {
                TargetKind::Hero => snap.hero = Some(bounds),
                TargetKind::HeroStage => snap.hero_stage = Some(bounds),
                TargetKind::Notch => snap.notch = Some(bounds),
                TargetKind::DeckCard { idx, id, active } => {
                    if let Some(existing) = snap.cards.iter_mut().find(|c| c.idx == *idx) {
                        existing.rect = bounds;
                        existing.active = *active;
                    } else {
                        snap.cards.push(TrackedCard {
                            idx: *idx,
                            id: id.clone(),
                            active: *active,
                            rect: bounds,
                        });
                    }
                }
            }
        }
        let Some(child_layout) = layout.children().next() else { return };
        self.content.as_widget().draw(&tree.children[0], renderer, theme, style, child_layout, cursor, viewport);
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn widget::Operation) {
        let Some(child_layout) = layout.children().next() else { return };
        self.content.as_widget_mut().operate(&mut tree.children[0], child_layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: iced::mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let Some(child_layout) = layout.children().next() else { return };
        self.content.as_widget_mut().update(&mut tree.children[0], event, child_layout, cursor, renderer, clipboard, shell, viewport);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: iced::mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> iced::mouse::Interaction {
        let Some(child_layout) = layout.children().next() else {
            return iced::mouse::Interaction::None;
        };
        self.content.as_widget().mouse_interaction(&tree.children[0], child_layout, cursor, viewport, renderer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_haka_skin_loads_64x64() {
        let tex = SkinTex::default_haka();
        assert_eq!(tex.px.len(), 64 * 64);
        // Face center on Haka should be non-transparent
        assert!(tex.sample(11, 11)[3] > 200);
    }

    #[test]
    fn legacy_64x32_skin_mirrors_limbs() {
        let mut img = image::RgbaImage::new(64, 32);
        // Mark right leg front (4..8, 20..32) and right arm front (44..48, 20..32)
        for y in 20..32 {
            for x in 4..8 {
                img.put_pixel(x, y, image::Rgba([200, 40, 60, 255]));
            }
            for x in 44..48 {
                img.put_pixel(x, y, image::Rgba([40, 180, 220, 255]));
            }
        }
        let mut png = Vec::new();
        let encoder = image::codecs::png::PngEncoder::new(&mut png);
        image::ImageEncoder::write_image(encoder, img.as_raw(), 64, 32, image::ExtendedColorType::Rgba8).unwrap();

        let tex = SkinTex::from_png_bytes(&png).expect("legacy 64x32 skin should parse");
        assert_eq!(tex.sample(20, 52), [200, 40, 60, 255]); // Left leg populated
        assert_eq!(tex.sample(36, 52), [40, 180, 220, 255]); // Left arm populated
    }

    #[test]
    fn companion_live_toggle_and_step_run_cleanly() {
        let mut st = CompanionState::new();
        assert!(!st.live);
        st.step(0.1);
        st.set_live(true);
        assert!(st.live);
        for i in 1..15 {
            st.step(i as f32 * 0.016);
        }
        st.trigger_return_home();
        st.set_live(false);
        assert!(!st.live);
    }
}
