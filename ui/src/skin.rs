//! Front view of a Minecraft skin (64x64 or old 64x32 layout), layers included, drawn into RGBA pixels.
#![allow(dead_code)]
use iced::widget::image::Handle;

/// Screen pixels per skin pixel.
const S: usize = 10;
const W: usize = 16;
const H: usize = 32;

struct Canvas {
    px: Vec<[u8; 4]>, // W x H, straight alpha
}

impl Canvas {
    fn new() -> Self {
        Canvas { px: vec![[0, 0, 0, 0]; W * H] }
    }
    /// Source-over blend of one pixel.
    fn blend(&mut self, x: usize, y: usize, s: [u8; 4]) {
        if x >= W || y >= H || s[3] == 0 {
            return;
        }
        let d = &mut self.px[y * W + x];
        let sa = s[3] as f32 / 255.0;
        let da = d[3] as f32 / 255.0;
        let oa = sa + da * (1.0 - sa);
        for i in 0..3 {
            let c = (s[i] as f32 * sa + d[i] as f32 * da * (1.0 - sa)) / oa.max(0.0001);
            d[i] = c.round() as u8;
        }
        d[3] = (oa * 255.0).round() as u8;
    }
    fn rect(&mut self, x: usize, y: usize, w: usize, h: usize, rgb: [u8; 3]) {
        for yy in y..y + h {
            for xx in x..x + w {
                self.blend(xx, yy, [rgb[0], rgb[1], rgb[2], 255]);
            }
        }
    }
    fn into_handle(self) -> Handle {
        let mut out = vec![0u8; W * S * H * S * 4];
        for y in 0..H * S {
            for x in 0..W * S {
                let p = self.px[(y / S) * W + x / S];
                let o = (y * W * S + x) * 4;
                out[o..o + 4].copy_from_slice(&p);
            }
        }
        Handle::from_rgba((W * S) as u32, (H * S) as u32, out)
    }
}

/// Copies a source rectangle of the skin to (dx, dy), optionally mirrored.
fn put(c: &mut Canvas, img: &image::RgbaImage, src: (u32, u32, u32, u32), dx: usize, dy: usize, flip: bool) {
    let (sx, sy, sw, sh) = src;
    for y in 0..sh {
        for x in 0..sw {
            let p = img.get_pixel(sx + x, sy + y).0;
            let tx = if flip { dx + (sw - 1 - x) as usize } else { dx + x as usize };
            c.blend(tx, dy + y as usize, p);
        }
    }
}

pub fn from_png(bytes: &[u8], slim: bool) -> Option<Handle> {
    let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png).ok()?.to_rgba8();
    if img.width() != 64 || (img.height() != 64 && img.height() != 32) {
        return None;
    }
    let modern = img.height() >= 64;
    let aw: u32 = if slim { 3 } else { 4 };
    let mut c = Canvas::new();
    // base layer
    put(&mut c, &img, (8, 8, 8, 8), 4, 0, false); // head
    put(&mut c, &img, (20, 20, 8, 12), 4, 8, false); // body
    put(&mut c, &img, (44, 20, aw, 12), if slim { 1 } else { 0 }, 8, false); // right arm
    put(&mut c, &img, (4, 20, 4, 12), 4, 20, false); // right leg
    if modern {
        put(&mut c, &img, (36, 52, aw, 12), 12, 8, false); // left arm
        put(&mut c, &img, (20, 52, 4, 12), 8, 20, false); // left leg
    } else {
        put(&mut c, &img, (44, 20, aw, 12), 12, 8, true);
        put(&mut c, &img, (4, 20, 4, 12), 8, 20, true);
    }
    // second layer: hat, jacket, sleeves, trousers
    put(&mut c, &img, (40, 8, 8, 8), 4, 0, false);
    if modern {
        put(&mut c, &img, (20, 36, 8, 12), 4, 8, false);
        put(&mut c, &img, (44, 36, aw, 12), if slim { 1 } else { 0 }, 8, false);
        put(&mut c, &img, (52, 52, aw, 12), 12, 8, false);
        put(&mut c, &img, (4, 36, 4, 12), 4, 20, false);
        put(&mut c, &img, (4, 52, 4, 12), 8, 20, false);
    }
    Some(c.into_handle())
}

/// Figure for accounts without a downloadable skin (offline accounts).
pub fn default_figure() -> Handle {
    let hex = |s: u32| [(s >> 16) as u8, (s >> 8) as u8, s as u8];
    let mut c = Canvas::new();
    c.rect(4, 20, 4, 12, hex(0x3b3f4a));
    c.rect(8, 20, 4, 12, hex(0x454a57));
    c.rect(4, 30, 4, 2, hex(0xff7a45));
    c.rect(8, 30, 4, 2, hex(0xff7a45));
    c.rect(4, 8, 8, 12, hex(0x1f6f4a));
    c.rect(4, 8, 8, 2, hex(0x2a8a5c));
    c.rect(4, 13, 8, 1, hex(0xe8f0ea));
    c.rect(0, 8, 4, 10, hex(0x1f6f4a));
    c.rect(12, 8, 4, 10, hex(0x1f6f4a));
    c.rect(0, 18, 4, 3, hex(0xf0c9a0));
    c.rect(12, 18, 4, 3, hex(0xf0c9a0));
    c.rect(4, 0, 8, 8, hex(0xf0c9a0));
    c.rect(4, 0, 8, 2, hex(0x15151c));
    c.rect(4, 0, 1, 5, hex(0x15151c));
    c.rect(11, 0, 1, 5, hex(0x15151c));
    c.rect(5, 3, 6, 2, hex(0xffd23f));
    c.rect(7, 6, 2, 1, hex(0xc47f5a));
    c.into_handle()
}
