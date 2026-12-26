//! Pixel landscapes. 1:1 port of src/components/PixelScene.tsx (same palettes, same RNG, same drawing order).
use iced::widget::image::{FilterMethod, Handle};
use iced::widget::{image, responsive};
use iced::{ContentFit, Element, Rectangle};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

type Rgb = (u8, u8, u8);
type Rgba = (u8, u8, u8, f64);

struct Layer {
    base: f64,
    amp: f64,
    f: f64,
    c: Rgb,
    top: Option<Rgb>,
    trees: Option<(Rgb, Rgb)>, // (trunk, leaf)
}

struct Palette {
    sky: Vec<Rgb>,
    stars: bool,
    sun: (f64, f64),
    sunc: Rgb,
    sunc2: Rgb,
    cloud: Rgba,
    layers: Vec<Layer>,
}

const fn h(r: u8, g: u8, b: u8) -> Rgb {
    (r, g, b)
}

fn palette(key: &str) -> Palette {
    match key {
        "sunset" => Palette {
            sky: vec![h(0x2a, 0x1b, 0x4d), h(0x8a, 0x2f, 0x6b), h(0xe0, 0x56, 0x6a), h(0xff, 0x9a, 0x56), h(0xff, 0xd2, 0x7a)],
            stars: true,
            sun: (0.72, 0.42),
            sunc: h(0xff, 0xf1, 0xb8),
            sunc2: h(0xff, 0xe2, 0x7a),
            cloud: (255, 170, 150, 0.55),
            layers: vec![
                Layer { base: 0.62, amp: 9.0, f: 14.0, c: h(0x5a, 0x2a, 0x62), top: None, trees: None },
                Layer { base: 0.74, amp: 7.0, f: 10.0, c: h(0x3a, 0x1d, 0x52), top: None, trees: Some((h(0x2a, 0x15, 0x40), h(0x2a, 0x15, 0x40))) },
                Layer { base: 0.88, amp: 3.0, f: 8.0, c: h(0x1d, 0x10, 0x38), top: None, trees: Some((h(0x15, 0x0a, 0x2a), h(0x15, 0x0a, 0x2a))) },
            ],
        },
        "day" => Palette {
            sky: vec![h(0x1f, 0x6f, 0xb5), h(0x7c, 0xc4, 0xf0)],
            stars: false,
            sun: (0.8, 0.15),
            sunc: h(255, 255, 255),
            sunc2: h(0xff, 0xf8, 0xc4),
            cloud: (255, 255, 255, 1.0),
            layers: vec![
                Layer { base: 0.6, amp: 3.0, f: 9.0, c: h(0x5a, 0xa8, 0x4b), top: Some(h(0x7f, 0xd0, 0x5e)), trees: Some((h(0x6b, 0x4a, 0x2a), h(0x2f, 0x7a, 0x3a))) },
                Layer { base: 0.85, amp: 2.0, f: 7.0, c: h(0x3f, 0x7f, 0x35), top: Some(h(0x5a, 0xb0, 0x48)), trees: None },
            ],
        },
        "desert" => Palette {
            sky: vec![h(0xd7, 0x7a, 0x2f), h(0xf6, 0xc5, 0x6a)],
            stars: false,
            sun: (0.2, 0.2),
            sunc: h(255, 255, 255),
            sunc2: h(0xff, 0xe9, 0xa0),
            cloud: (255, 255, 255, 0.6),
            layers: vec![
                Layer { base: 0.62, amp: 4.0, f: 12.0, c: h(0xc9, 0xa3, 0x5a), top: Some(h(0xe3, 0xc2, 0x77)), trees: None },
                Layer { base: 0.82, amp: 3.0, f: 8.0, c: h(0xa7, 0x80, 0x3f), top: Some(h(0xc9, 0xa3, 0x5a)), trees: None },
            ],
        },
        _ => Palette {
            // night
            sky: vec![h(0x0d, 0x1b, 0x3e), h(0x2c, 0x4d, 0x8f)],
            stars: true,
            sun: (0.15, 0.2),
            sunc: h(0xe8, 0xee, 0xfc),
            sunc2: h(255, 255, 255),
            cloud: (150, 170, 220, 0.4),
            layers: vec![
                Layer { base: 0.65, amp: 5.0, f: 11.0, c: h(0x2c, 0x6b, 0x6a), top: Some(h(0x43, 0xa3, 0x9b)), trees: Some((h(0x2a, 0x2a, 0x3a), h(0x1f, 0x5a, 0x52))) },
                Layer { base: 0.86, amp: 2.0, f: 8.0, c: h(0x1f, 0x4a, 0x52), top: Some(h(0x2c, 0x6b, 0x6a)), trees: None },
            ],
        },
    }
}

/// paletteFor(): same hash, same order as the old UI.
pub fn palette_for(key: &str) -> &'static str {
    const ORDER: [&str; 4] = ["day", "desert", "night", "sunset"];
    let mut hsh: u32 = 0;
    for ch in key.encode_utf16() {
        hsh = hsh.wrapping_mul(31).wrapping_add(ch as u32);
    }
    ORDER[(hsh % 4) as usize]
}

/// seed used by the old UI for instance cards: `id.length * 7 + 3`
pub fn seed_for(id: &str) -> u32 {
    id.encode_utf16().count() as u32 * 7 + 3
}

struct Rng(u32);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        self.0 as f64 / 4294967296.0
    }
}

struct Canvas {
    w: i32,
    h: i32,
    px: Vec<u8>,
}

impl Canvas {
    fn rect(&mut self, x: i32, y: i32, w: i32, hh: i32, c: Rgb, a: f64) {
        for yy in y.max(0)..(y + hh).min(self.h) {
            for xx in x.max(0)..(x + w).min(self.w) {
                let i = ((yy * self.w + xx) * 4) as usize;
                for (k, v) in [c.0, c.1, c.2].into_iter().enumerate() {
                    self.px[i + k] = (self.px[i + k] as f64 * (1.0 - a) + v as f64 * a).round() as u8;
                }
                self.px[i + 3] = 255;
            }
        }
    }
}

fn draw(key: &str, seed: u32, w: i32, hh: i32, clouds: u32) -> Vec<u8> {
    let p = palette(key);
    let mut c = Canvas { w, h: hh, px: vec![0; (w * hh * 4) as usize] };
    let mut r = Rng(seed);
    // sky gradient (vertical)
    let n = p.sky.len();
    for y in 0..hh {
        let t = (y as f64 + 0.5) / hh as f64;
        let col = if n == 1 {
            p.sky[0]
        } else {
            let f = t * (n - 1) as f64;
            let i = (f.floor() as usize).min(n - 2);
            let k = f - i as f64;
            let (a, b) = (p.sky[i], p.sky[i + 1]);
            ((a.0 as f64 + (b.0 as f64 - a.0 as f64) * k).round() as u8, (a.1 as f64 + (b.1 as f64 - a.1 as f64) * k).round() as u8, (a.2 as f64 + (b.2 as f64 - a.2 as f64) * k).round() as u8)
        };
        c.rect(0, y, w, 1, col, 1.0);
    }
    if p.stars {
        let mut i = 0.0;
        while i < (w * hh) as f64 / 70.0 {
            let a = 0.3 + r.next() * 0.6;
            let x = (r.next() * w as f64).floor() as i32;
            let y = (r.next() * hh as f64 * 0.5).floor() as i32;
            c.rect(x, y, 1, 1, (255, 255, 255), a);
            i += 1.0;
        }
    }
    let sx = (w as f64 * p.sun.0).floor() as i32;
    let sy = (hh as f64 * p.sun.1).floor() as i32;
    let s = 5.max(hh / 9);
    c.rect(sx, sy, s, s, p.sunc, 1.0);
    c.rect(sx + 1, sy + 1, s - 2, s - 2, p.sunc2, 1.0);
    for _ in 0..clouds {
        let cx = (r.next() * w as f64).floor() as i32;
        let cy = (hh as f64 * 0.1 + r.next() * hh as f64 * 0.25).floor() as i32;
        let cw = 8 + (r.next() * 14.0).floor() as i32;
        let col = (p.cloud.0, p.cloud.1, p.cloud.2);
        c.rect(cx, cy, cw, 2, col, p.cloud.3);
        c.rect(cx + 2, cy - 1, cw - 5, 1, col, p.cloud.3);
    }
    for l in &p.layers {
        let ph = r.next() * 10.0;
        let y_at = |i: i32| -> i32 {
            let i = i as f64;
            (hh as f64 * l.base + (i / l.f + ph).sin() * l.amp + (i / (l.f * 2.3) + ph * 2.0).sin() * l.amp * 0.6).floor() as i32
        };
        for i in 0..w {
            let y = y_at(i);
            c.rect(i, y, 1, hh - y, l.c, 1.0);
            if let Some(t) = l.top {
                c.rect(i, y, 1, 1.max(hh / 40), t, 1.0);
            }
        }
        if let Some((trunk, leaf)) = l.trees {
            let mut i = 0;
            while i < w {
                let y = y_at(i);
                let t = 2 + (r.next() * 3.0).floor() as i32;
                c.rect(i, y - t, 1, t, trunk, 1.0);
                c.rect(i - 1, y - t - 2, 3, 2, leaf, 1.0);
                c.rect(i - 2, y - t - 1, 5, 1, leaf, 1.0);
                i += 6 + (r.next() * 9.0).floor() as i32;
            }
        }
    }
    c.px
}

type Key = (String, u32, i32, i32, u32);
static CACHE: LazyLock<Mutex<HashMap<Key, Handle>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// A drawn scene for an instance id; cached so the canvas is built once.
pub fn scene(id: &str, w: i32, h: i32, clouds: u32) -> (Handle, (u32, u32)) {
    let key: Key = (id.to_string(), seed_for(id), w, h, clouds);
    let mut cache = CACHE.lock().unwrap();
    let hd = cache
        .entry(key)
        .or_insert_with(|| Handle::from_rgba(w as u32, h as u32, draw(palette_for(id), seed_for(id), w, h, clouds)))
        .clone();
    (hd, (w as u32, h as u32))
}

/// CSS `object-fit: cover` with optional SDF rounded corners so zero square corners bleed past rounded cards.
pub fn cover_rounded<'a, M: 'a>(hd: Handle, dims: (u32, u32), nearest: bool, radius: iced::border::Radius) -> Element<'a, M> {
    responsive(move |size| {
        let (iw, ih) = (dims.0 as f32, dims.1 as f32);
        let scale = (size.width / iw).max(size.height / ih).max(0.0001);
        let (vw, vh) = ((size.width / scale).min(iw), (size.height / scale).min(ih));
        let rect = Rectangle { x: ((iw - vw) / 2.0).max(0.0) as u32, y: ((ih - vh) / 2.0).max(0.0) as u32, width: vw.max(1.0) as u32, height: vh.max(1.0) as u32 };
        image(hd.clone())
            .crop(rect)
            .width(size.width)
            .height(size.height)
            .content_fit(ContentFit::Fill)
            .filter_method(if nearest { FilterMethod::Nearest } else { FilterMethod::Linear })
            .border_radius(radius)
            .into()
    })
    .into()
}
