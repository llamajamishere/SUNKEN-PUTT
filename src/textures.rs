//! Procedural textures generated once at startup: grass grain, sand dimples, water caustics.

use macroquad::prelude::*;

use crate::constants::*;

pub const GRAIN_SIZE: u16 = 128;
pub const SAND_SIZE: u16 = 256;
pub const CAUSTIC_SIZE: u16 = 128;

/// Small deterministic xorshift RNG so textures look identical every launch.
struct Rng(u32);

impl Rng {
    fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }

    fn next_f32(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 / (1u32 << 24) as f32
    }
}

pub struct ProceduralTextures {
    /// Tileable fine grass noise (white/black specks, <= 6% alpha).
    pub grass_grain: Texture2D,
    /// Disc of sand with dimple dots and a darker rim; drawn scaled to each bunker.
    pub sand: Texture2D,
    /// Tileable translucent caustic streaks.
    pub caustics: Texture2D,
}

impl ProceduralTextures {
    pub fn generate() -> Self {
        let grass_grain = Texture2D::from_image(&grass_grain_image());
        grass_grain.set_filter(FilterMode::Nearest);
        let sand = Texture2D::from_image(&sand_image());
        sand.set_filter(FilterMode::Linear);
        let caustics = Texture2D::from_image(&caustic_image());
        caustics.set_filter(FilterMode::Linear);
        ProceduralTextures { grass_grain, sand, caustics }
    }
}

pub fn grass_grain_image() -> Image {
    let n = GRAIN_SIZE as u32;
    let mut img = Image::gen_image_color(GRAIN_SIZE, GRAIN_SIZE, Color::new(0.0, 0.0, 0.0, 0.0));
    let mut rng = Rng(0x9E37_79B9);
    for y in 0..n {
        for x in 0..n {
            let v = rng.next_f32();
            let a = rng.next_f32() * 0.06;
            // Short vertical blades: brighten the pixel and its neighbour below.
            let c = if v > 0.5 { Color::new(1.0, 1.0, 0.9, a) } else { Color::new(0.0, 0.08, 0.02, a) };
            img.set_pixel(x, y, c);
        }
    }
    // Sparse longer blade streaks, wrapped so the tile stays seamless.
    for _ in 0..220 {
        let x = rng.next_u32() % n;
        let y = rng.next_u32() % n;
        let len = 2 + rng.next_u32() % 3;
        for k in 0..len {
            img.set_pixel(x, (y + k) % n, Color::new(0.85, 1.0, 0.75, 0.06));
        }
    }
    img
}

pub fn sand_image() -> Image {
    let n = SAND_SIZE as u32;
    let mut img = Image::gen_image_color(SAND_SIZE, SAND_SIZE, Color::new(0.0, 0.0, 0.0, 0.0));
    let base = hex(SAND);
    let rim = hex(SAND_RIM);
    let c = n as f32 * 0.5;
    let mut rng = Rng(0x1234_5678);
    for y in 0..n {
        for x in 0..n {
            let dx = x as f32 + 0.5 - c;
            let dy = y as f32 + 0.5 - c;
            let d = (dx * dx + dy * dy).sqrt() / c;
            if d > 1.0 {
                continue;
            }
            // Rim shadow band (stronger at the upper-left lip) and fine grain.
            let rim_t = ((d - 0.86) / 0.14).clamp(0.0, 1.0);
            let lip = ((-dx - dy) / (c * std::f32::consts::SQRT_2)).clamp(0.0, 1.0);
            let t = (rim_t * (0.55 + 0.45 * lip)).clamp(0.0, 1.0);
            let grain = (rng.next_f32() - 0.5) * 0.05;
            let mut col = Color::new(
                base.r + (rim.r - base.r) * t + grain,
                base.g + (rim.g - base.g) * t + grain,
                base.b + (rim.b - base.b) * t + grain,
                1.0,
            );
            // Anti-aliased edge.
            let edge = ((1.0 - d) * c).clamp(0.0, 1.0);
            col.a = edge;
            img.set_pixel(x, y, col);
        }
    }
    // Dimple dots: small darker pits with a light highlight below-right.
    for _ in 0..260 {
        let px = rng.next_f32() * n as f32;
        let py = rng.next_f32() * n as f32;
        let dx = px - c;
        let dy = py - c;
        if (dx * dx + dy * dy).sqrt() > c * 0.82 {
            continue;
        }
        let r = 1.6 + rng.next_f32() * 1.8;
        let ri = r.ceil() as i32 + 1;
        for oy in -ri..=ri {
            for ox in -ri..=ri {
                let x = px as i32 + ox;
                let y = py as i32 + oy;
                if x < 0 || y < 0 || x >= n as i32 || y >= n as i32 {
                    continue;
                }
                let dd = ((ox * ox + oy * oy) as f32).sqrt();
                let cur = img.get_pixel(x as u32, y as u32);
                if dd <= r {
                    let k = 0.10 * (1.0 - dd / r);
                    img.set_pixel(x as u32, y as u32, Color::new(cur.r - k, cur.g - k * 1.1, cur.b - k * 1.3, cur.a));
                } else if dd <= r + 1.0 && ox + oy > 0 {
                    img.set_pixel(x as u32, y as u32, Color::new(cur.r + 0.04, cur.g + 0.04, cur.b + 0.03, cur.a));
                }
            }
        }
    }
    img
}

pub fn caustic_image() -> Image {
    let n = CAUSTIC_SIZE as u32;
    let mut img = Image::gen_image_color(CAUSTIC_SIZE, CAUSTIC_SIZE, Color::new(0.0, 0.0, 0.0, 0.0));
    let tau = std::f32::consts::TAU;
    let rip = hex(WATER_RIPPLE);
    for y in 0..n {
        for x in 0..n {
            let u = x as f32 / n as f32;
            let v = y as f32 / n as f32;
            // Sum of integer-frequency sines => perfectly tileable interference pattern.
            let a = (tau * (2.0 * u + 1.0 * v) + 1.3 * (tau * 3.0 * v).sin()).sin();
            let b = (tau * (-u + 3.0 * v) + 1.1 * (tau * 2.0 * u).sin()).sin();
            let c = (tau * (3.0 * u - 2.0 * v)).sin();
            let s = (a + b + 0.6 * c) / 2.6;
            // Thin bright streaks where the field crosses zero.
            let streak = (1.0 - (s.abs() * 6.0)).clamp(0.0, 1.0);
            img.set_pixel(x, y, Color::new(rip.r, rip.g, rip.b, streak * streak * 0.55));
        }
    }
    img
}

/// Draws a texture tiled over `rect`, scrolled by `offset`, cropping tiles at the edges.
pub fn draw_tiled(tex: &Texture2D, rect: Rect, offset: Vec2, tint: Color) {
    let tw = tex.width();
    let th = tex.height();
    if tw <= 0.0 || th <= 0.0 || rect.w <= 0.0 || rect.h <= 0.0 {
        return;
    }
    let ox = offset.x.rem_euclid(tw);
    let oy = offset.y.rem_euclid(th);
    let mut y = rect.y - oy;
    while y < rect.y + rect.h {
        let mut x = rect.x - ox;
        while x < rect.x + rect.w {
            let x0 = x.max(rect.x);
            let y0 = y.max(rect.y);
            let x1 = (x + tw).min(rect.x + rect.w);
            let y1 = (y + th).min(rect.y + rect.h);
            if x1 > x0 && y1 > y0 {
                draw_texture_ex(
                    tex,
                    x0,
                    y0,
                    tint,
                    DrawTextureParams {
                        dest_size: Some(vec2(x1 - x0, y1 - y0)),
                        source: Some(Rect::new(x0 - x, y0 - y, x1 - x0, y1 - y0)),
                        ..Default::default()
                    },
                );
            }
            x += tw;
        }
        y += th;
    }
}
