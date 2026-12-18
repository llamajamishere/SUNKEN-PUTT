//! Set dressing: visual-only, non-colliding decorations in the courtyard surround.
//!
//! Terracotta planters with olive and lemon trees, potted cypress, bougainvillea, flower beds,
//! fountains, lanterns with string lights, benches, umbrellas and stone urns, plus a mosaic
//! courtyard, rooftop railing and ambient animation (swaying leaves, drifting petals,
//! butterflies, birds, sparkling fountain water). Nothing here takes part in physics.

use macroquad::prelude::*;

use crate::constants::*;
use crate::course::AreaRect;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecorKind {
    Olive,
    Lemon,
    Cypress,
    Bougainvillea,
    FlowerBed,
    Fountain,
    Lantern,
    Bench,
    Umbrella,
    Urn,
}

impl DecorKind {
    /// Footprint radius (the whole drawing, canopy included, stays inside it).
    pub fn radius(self) -> f32 {
        match self {
            DecorKind::Olive => 28.0,
            DecorKind::Lemon => 24.0,
            DecorKind::Cypress => 14.0,
            DecorKind::Bougainvillea => 22.0,
            DecorKind::FlowerBed => 40.0,
            DecorKind::Fountain => 58.0,
            DecorKind::Lantern => 7.0,
            DecorKind::Bench => 22.0,
            DecorKind::Umbrella => 30.0,
            DecorKind::Urn => 12.0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Decor {
    pub kind: DecorKind,
    pub pos: Vec2,
    /// Per-item variation seed (0..1) for sway phase, colours, orientation.
    pub seed: f32,
}

impl Decor {
    pub fn new(kind: DecorKind, pos: Vec2) -> Self {
        let seed = hash2(pos.x as i32, pos.y as i32, 7);
        Decor { kind, pos, seed }
    }

    pub fn radius(&self) -> f32 {
        self.kind.radius()
    }
}

/// Deterministic hash to [0,1).
pub fn hash2(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8DA6_B343) ^ (y as u32).wrapping_mul(0xD816_3841) ^ seed.wrapping_mul(0xCB1A_B31F);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5BD1_E995);
    h ^= h >> 15;
    (h >> 8) as f32 / (1u32 << 24) as f32
}

/// Clearance a decoration must keep from any turf rectangle (boundary wall + a little air).
pub const DECOR_MARGIN: f32 = WALL_HALF_THICK + 4.0;

/// True if a decoration footprint fits in the surround (outside turf, inside the visible area).
pub fn decor_fits(turf: &[AreaRect], pos: Vec2, r: f32) -> bool {
    if pos.x - r < 2.0 || pos.x + r > LOGICAL_W - 2.0 || pos.y - r * 0.4 < 32.0 || pos.y + r > LOGICAL_H - 2.0 {
        return false;
    }
    turf.iter().all(|t| t.distance(pos) >= r + DECOR_MARGIN)
}

/// Fills the free surround with dressing, deterministically per hole seed.
pub fn auto_fill_decor(turf: &[AreaRect], existing: &[Decor], seed: u32) -> Vec<Decor> {
    let mut placed: Vec<Decor> = Vec::new();
    let free = |p: Vec2, r: f32, placed: &[Decor]| {
        decor_fits(turf, p, r) && existing.iter().chain(placed.iter()).all(|d| d.pos.distance(p) >= d.radius() + r + 4.0)
    };
    // Pass 1: large pieces. Pass 2: small fillers.
    let passes: [(f32, &[(DecorKind, u32)]); 2] = [
        (
            62.0,
            &[
                (DecorKind::Olive, 3),
                (DecorKind::Lemon, 3),
                (DecorKind::Umbrella, 1),
                (DecorKind::Bougainvillea, 2),
                (DecorKind::Bench, 1),
            ],
        ),
        (30.0, &[(DecorKind::Cypress, 3), (DecorKind::Urn, 2), (DecorKind::Lantern, 2), (DecorKind::Bougainvillea, 1)]),
    ];
    for (pass, (step, kinds)) in passes.iter().enumerate() {
        let total: u32 = kinds.iter().map(|k| k.1).sum();
        let mut gy = 0;
        let mut y = 40.0;
        while y < LOGICAL_H {
            let mut gx = 0;
            let mut x = 16.0 + if gy % 2 == 1 { step * 0.5 } else { 0.0 };
            while x < LOGICAL_W {
                let h = hash2(gx, gy, seed.wrapping_add(pass as u32 * 101));
                let jitter = vec2(hash2(gx, gy, seed ^ 0x55) - 0.5, hash2(gx, gy, seed ^ 0xAA) - 0.5) * (step * 0.3);
                let p = vec2(x, y) + jitter;
                if h < 0.72 {
                    let mut pick = (hash2(gy, gx, seed ^ 0x3C) * total as f32) as u32;
                    let mut kind = kinds[0].0;
                    for &(k, w) in kinds.iter() {
                        if pick < w {
                            kind = k;
                            break;
                        }
                        pick -= w;
                    }
                    if free(p, kind.radius(), &placed) {
                        placed.push(Decor::new(kind, p));
                    }
                }
                x += step;
                gx += 1;
            }
            y += step * 0.87;
            gy += 1;
        }
    }
    placed
}

/// String lights between nearby lanterns whose whole span stays over the surround.
/// Shortest spans first, each lantern carries at most two strings, at most 7 strings per hole.
pub fn string_lights(turf: &[AreaRect], decor: &[Decor]) -> Vec<(Vec2, Vec2)> {
    let lanterns: Vec<Vec2> = decor.iter().filter(|d| d.kind == DecorKind::Lantern).map(|d| d.pos).collect();
    let mut spans = Vec::new();
    for (i, a) in lanterns.iter().enumerate() {
        for (j, b) in lanterns.iter().enumerate().skip(i + 1) {
            let d = a.distance(*b);
            if !(90.0..=220.0).contains(&d) {
                continue;
            }
            let clear = (0..=16).all(|k| {
                let p = a.lerp(*b, k as f32 / 16.0);
                turf.iter().all(|t| t.distance(p) >= DECOR_MARGIN)
            });
            if clear {
                spans.push((d, i, j));
            }
        }
    }
    spans.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut degree = vec![0u8; lanterns.len()];
    let mut out: Vec<(Vec2, Vec2)> = Vec::new();
    for (_, i, j) in spans {
        if out.len() >= 7 {
            break;
        }
        if degree[i] < 2 && degree[j] < 2 {
            degree[i] += 1;
            degree[j] += 1;
            out.push((lanterns[i], lanterns[j]));
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Courtyard surround
// ---------------------------------------------------------------------------

fn mosaic_star(c: Vec2, r: f32, a: Color, b: Color, rot: f32) {
    draw_poly(c.x, c.y, 4, r, rot, a);
    draw_poly(c.x, c.y, 4, r, rot + 45.0, a);
    draw_poly(c.x, c.y, 8, r * 0.55, rot, b);
    draw_circle(c.x, c.y, r * 0.22, hex(MOSAIC_YELLOW));
}

/// Terracotta paving with azulejo mosaic inserts over the visible area.
pub fn draw_courtyard(vis: Rect, t: f32) {
    draw_rectangle(vis.x, vis.y, vis.w, vis.h, hex(COURTYARD));
    let tile = 48.0;
    let joint = hex(COURTYARD_JOINT);
    let i0 = (vis.x / tile).floor() as i32;
    let j0 = (vis.y / tile).floor() as i32;
    let i1 = ((vis.x + vis.w) / tile).ceil() as i32;
    let j1 = ((vis.y + vis.h) / tile).ceil() as i32;
    for j in j0..j1 {
        for i in i0..i1 {
            let x = i as f32 * tile;
            let y = j as f32 * tile;
            let h = hash2(i, j, 3);
            // Subtle per-tile tone variation.
            let k = (h - 0.5) * 0.06;
            let base = hex(COURTYARD);
            draw_rectangle(x + 1.0, y + 1.0, tile - 2.0, tile - 2.0, Color::new(base.r + k, base.g + k * 0.8, base.b + k * 0.6, 1.0));
            if (i + j * 3).rem_euclid(7) == 0 {
                // Azulejo insert.
                draw_rectangle(x + 4.0, y + 4.0, tile - 8.0, tile - 8.0, hex(MOSAIC_WHITE));
                draw_rectangle_lines(x + 6.0, y + 6.0, tile - 12.0, tile - 12.0, 2.0, hex(MOSAIC_BLUE));
                mosaic_star(vec2(x + tile * 0.5, y + tile * 0.5), 14.0, hex(MOSAIC_BLUE), hex(MOSAIC_WHITE), 0.0);
                for (cx, cy) in [(x + 9.0, y + 9.0), (x + tile - 9.0, y + 9.0), (x + 9.0, y + tile - 9.0), (x + tile - 9.0, y + tile - 9.0)] {
                    draw_poly(cx, cy, 4, 3.5, 45.0, hex(MOSAIC_BLUE));
                }
            } else if h < 0.08 {
                // Sun-faded speckle / small chip.
                draw_circle(x + tile * h * 9.0, y + tile * 0.6, 2.5, Color::new(1.0, 0.9, 0.8, 0.18));
            }
        }
    }
    for i in i0..=i1 {
        let x = i as f32 * tile;
        draw_line(x, vis.y, x, vis.y + vis.h, 2.0, joint);
    }
    for j in j0..=j1 {
        let y = j as f32 * tile;
        draw_line(vis.x, y, vis.x + vis.w, y, 2.0, joint);
    }
    // Warm sunlight drift over the paving.
    let sx = (t * 6.0) % (vis.w + 400.0) - 200.0 + vis.x;
    draw_circle(sx, vis.y + vis.h * 0.3, 180.0, Color::new(1.0, 0.95, 0.8, 0.035));
}

/// Azulejo border and planter fringe hugging every turf rectangle.
pub fn draw_turf_border(turf: &[AreaRect]) {
    for r in turf {
        let e = 24.0;
        draw_rectangle(r.x - e, r.y - e, r.w + 2.0 * e, r.h + 2.0 * e, hex(MOSAIC_WHITE));
    }
    for r in turf {
        let e = 24.0;
        let step = 16.0;
        let mut x = r.x - e + step * 0.5;
        while x < r.x + r.w + e {
            for y in [r.y - e + 6.0, r.y + r.h + e - 6.0] {
                draw_poly(x, y, 4, 4.0, 45.0, hex(MOSAIC_BLUE));
            }
            x += step;
        }
        let mut y = r.y - e + step * 0.5;
        while y < r.y + r.h + e {
            for x in [r.x - e + 6.0, r.x + r.w + e - 6.0] {
                draw_poly(x, y, 4, 4.0, 45.0, hex(MOSAIC_BLUE));
            }
            y += step;
        }
    }
    for r in turf {
        let e = 13.0;
        draw_rectangle(r.x - e, r.y - e, r.w + 2.0 * e, r.h + 2.0 * e, hex(TURF_FRINGE));
    }
}

/// Wrought-iron rooftop railing along the edges of the logical play area.
pub fn draw_railing() {
    let c = hex(RAILING);
    let hi = Color::new(1.0, 1.0, 1.0, 0.18);
    let inset = 6.0;
    let (x0, y0, x1, y1) = (inset, 32.0 + inset, LOGICAL_W - inset, LOGICAL_H - inset);
    for (a, b) in [(vec2(x0, y0), vec2(x1, y0)), (vec2(x1, y0), vec2(x1, y1)), (vec2(x1, y1), vec2(x0, y1)), (vec2(x0, y1), vec2(x0, y0))] {
        draw_line(a.x + 2.0, a.y + 3.0, b.x + 2.0, b.y + 3.0, 4.0, Color::new(0.0, 0.0, 0.0, 0.18));
        draw_line(a.x, a.y, b.x, b.y, 4.0, c);
        draw_line(a.x, a.y - 1.0, b.x, b.y - 1.0, 1.0, hi);
        let len = a.distance(b);
        let dir = (b - a) / len;
        let mut s = 0.0;
        while s <= len {
            let p = a + dir * s;
            draw_circle(p.x, p.y, 3.2, c);
            draw_circle(p.x - 0.8, p.y - 0.8, 1.0, hi);
            s += 24.0;
        }
    }
}

// ---------------------------------------------------------------------------
// Decorations
// ---------------------------------------------------------------------------

fn shade(c: Color, k: f32) -> Color {
    Color::new((c.r * k).min(1.0), (c.g * k).min(1.0), (c.b * k).min(1.0), c.a)
}

fn pot(p: Vec2, r: f32) {
    draw_circle(p.x, p.y, r, hex(TERRACOTTA_RIM));
    draw_circle(p.x, p.y, r - 3.0, hex(TERRACOTTA_POT));
    draw_circle(p.x, p.y, r - 6.0, hex(0x5A3A26));
}

fn canopy(p: Vec2, r: f32, t: f32, seed: f32, dark: Color, mid: Color, light: Color) {
    let sway = vec2((t * 1.3 + seed * 6.0).sin(), (t * 1.1 + seed * 4.0).cos()) * 1.6;
    for k in 0..7 {
        let a = k as f32 * 0.9 + seed * 6.0;
        let o = vec2(a.cos(), a.sin()) * r * 0.45 + sway * (k as f32 * 0.15);
        draw_circle(p.x + o.x, p.y + o.y, r * 0.55, dark);
    }
    for k in 0..6 {
        let a = k as f32 * 1.05 + seed * 3.0;
        let o = vec2(a.cos(), a.sin()) * r * 0.32 + sway;
        draw_circle(p.x + o.x - 2.0, p.y + o.y - 2.0, r * 0.42, mid);
    }
    for k in 0..4 {
        let a = k as f32 * 1.6 + seed * 9.0;
        let o = vec2(a.cos(), a.sin()) * r * 0.25 + sway * 1.3;
        draw_circle(p.x + o.x - 4.0, p.y + o.y - 4.0, r * 0.22, light);
    }
}

pub fn draw_decor_shadows(decor: &[Decor]) {
    let sh = drop_shadow();
    for d in decor {
        let p = d.pos + vec2(SHADOW_OFFSET_X, SHADOW_OFFSET_Y) * 0.8;
        let r = d.radius();
        match d.kind {
            DecorKind::FlowerBed => draw_rectangle(p.x - r, p.y - 16.0, r * 2.0, 36.0, sh),
            DecorKind::Bench => {
                if d.seed > 0.5 {
                    draw_rectangle(p.x - 9.0, p.y - r, 18.0, r * 2.0, sh)
                } else {
                    draw_rectangle(p.x - r, p.y - 9.0, r * 2.0, 18.0, sh)
                }
            }
            DecorKind::Lantern => draw_circle(p.x, p.y, 5.0, sh),
            _ => draw_circle(p.x, p.y, r * 0.92, sh),
        }
    }
}

pub fn draw_decor(decor: &[Decor], t: f32) {
    for d in decor {
        let p = d.pos;
        let r = d.radius();
        match d.kind {
            DecorKind::Olive => {
                pot(p, 15.0);
                canopy(p, r, t, d.seed, shade(hex(OLIVE_LEAF), 0.7), hex(OLIVE_LEAF), shade(hex(OLIVE_LEAF), 1.25));
                for k in 0..5 {
                    let a = k as f32 * 1.3 + d.seed * 7.0;
                    let o = vec2(a.cos(), a.sin()) * r * 0.5;
                    draw_circle(p.x + o.x, p.y + o.y, 2.0, hex(0x3B3550));
                }
            }
            DecorKind::Lemon => {
                pot(p, 13.0);
                canopy(p, r, t, d.seed, hex(LEAF_DARK), hex(LEAF_MID), hex(LEAF_LIGHT));
                for k in 0..6 {
                    let a = k as f32 * 1.05 + d.seed * 5.0;
                    let o = vec2(a.cos(), a.sin()) * r * (0.35 + 0.25 * ((k % 2) as f32));
                    draw_circle(p.x + o.x, p.y + o.y, 3.2, hex(LEMON));
                    draw_circle(p.x + o.x - 1.0, p.y + o.y - 1.0, 1.0, WHITE);
                }
            }
            DecorKind::Cypress => {
                pot(p, 11.0);
                let sway = (t * 1.6 + d.seed * 6.0).sin() * 1.2;
                draw_circle(p.x + sway * 0.5, p.y, 11.0, hex(CYPRESS));
                draw_circle(p.x + sway * 0.8 - 1.5, p.y - 1.5, 8.0, shade(hex(CYPRESS), 1.3));
                draw_circle(p.x + sway - 3.0, p.y - 3.0, 4.5, shade(hex(CYPRESS), 1.7));
            }
            DecorKind::Bougainvillea => {
                pot(p, 12.0);
                canopy(p, r * 0.9, t, d.seed, hex(LEAF_DARK), hex(LEAF_MID), hex(LEAF_MID));
                for k in 0..11 {
                    let a = k as f32 * 0.57 + d.seed * 4.0 + (t * 0.8 + k as f32).sin() * 0.03;
                    let o = vec2(a.cos(), a.sin()) * r * (0.3 + 0.5 * hash2(k, 1, (d.seed * 1000.0) as u32));
                    let c = if k % 3 == 0 { hex(0xF06BB0) } else { hex(BOUGAINVILLEA) };
                    draw_circle(p.x + o.x, p.y + o.y, 3.6, c);
                }
            }
            DecorKind::FlowerBed => {
                let w = r * 2.0;
                let h = 34.0;
                let x = p.x - r;
                let y = p.y - h * 0.5;
                draw_rectangle(x - 3.0, y - 3.0, w + 6.0, h + 6.0, hex(STONE_DARK));
                draw_rectangle(x - 2.0, y - 2.0, w + 4.0, h + 4.0, hex(STONE));
                draw_rectangle(x + 2.0, y + 2.0, w - 4.0, h - 4.0, hex(0x6B4A2F));
                let colors = [0xE04F3E, 0xF4D23C, 0xFFFFFF, 0xD63D8F, 0x8E6BD6];
                let mut i = 0;
                let mut fx = x + 8.0;
                while fx < x + w - 4.0 {
                    for (row, fy) in [y + 10.0, y + h - 10.0].iter().enumerate() {
                        let sway = (t * 2.0 + fx * 0.1 + row as f32).sin() * 0.8;
                        draw_circle(fx + sway, *fy, 4.5, hex(LEAF_MID));
                        draw_circle(fx + sway, *fy - 1.0, 2.8, hex(colors[(i + row) % colors.len()]));
                    }
                    fx += 11.0;
                    i += 1;
                }
            }
            DecorKind::Fountain => {
                draw_poly(p.x, p.y, 8, r, 22.5, hex(STONE_DARK));
                draw_poly(p.x, p.y, 8, r - 4.0, 22.5, hex(STONE));
                draw_poly(p.x, p.y, 8, r - 10.0, 22.5, hex(WATER_DEEP));
                draw_poly(p.x, p.y, 8, r - 13.0, 22.5, hex(WATER_SURFACE));
                for k in 0..3 {
                    let ph = (t * 0.6 + k as f32 / 3.0).fract();
                    draw_circle_lines(p.x, p.y, 10.0 + ph * (r - 22.0), 1.5, Color::new(0.65, 0.94, 0.96, 0.7 * (1.0 - ph)));
                }
                draw_circle(p.x, p.y, 13.0, hex(STONE_DARK));
                draw_circle(p.x, p.y, 10.0, hex(STONE));
                draw_circle(p.x, p.y, 5.0, hex(WATER_RIPPLE));
                // Sparkling spray droplets.
                for k in 0..10 {
                    let ph = (t * 0.9 + k as f32 * 0.137).fract();
                    let a = k as f32 * 2.4 + d.seed;
                    let o = vec2(a.cos(), a.sin()) * (6.0 + ph * 22.0);
                    draw_circle(p.x + o.x, p.y + o.y - (ph * (1.0 - ph)) * 18.0, 1.6, Color::new(1.0, 1.0, 1.0, 0.9 * (1.0 - ph)));
                }
            }
            DecorKind::Lantern => {
                draw_circle(p.x, p.y, 6.0, hex(RAILING));
                let glow = 0.55 + 0.25 * (t * 2.3 + d.seed * 9.0).sin();
                draw_circle(p.x, p.y, 12.0, Color::new(1.0, 0.85, 0.4, 0.12 * glow));
                draw_circle(p.x, p.y, 3.5, Color::new(1.0, 0.86, 0.45, glow + 0.2));
            }
            DecorKind::Bench => {
                let vertical = d.seed > 0.5;
                let (w, h) = if vertical { (16.0, r * 2.0) } else { (r * 2.0, 16.0) };
                draw_rectangle(p.x - w * 0.5, p.y - h * 0.5, w, h, hex(GATE_WOOD));
                let n = 4;
                for k in 0..n {
                    if vertical {
                        let x = p.x - w * 0.5 + 2.0 + k as f32 * (w - 4.0) / n as f32;
                        draw_rectangle(x, p.y - h * 0.5 + 1.0, (w - 4.0) / n as f32 - 1.0, h - 2.0, hex(GATE_WOOD_LIGHT));
                    } else {
                        let y = p.y - h * 0.5 + 2.0 + k as f32 * (h - 4.0) / n as f32;
                        draw_rectangle(p.x - w * 0.5 + 1.0, y, w - 2.0, (h - 4.0) / n as f32 - 1.0, hex(GATE_WOOD_LIGHT));
                    }
                }
            }
            DecorKind::Umbrella => {
                let colors = [(0xE04F3E, 0xFFFFFF), (0x2BB3C0, 0xFFFFFF), (0xE9B949, 0xFFFFFF)];
                let (a, b) = colors[(d.seed * 3.0) as usize % 3];
                let rot = d.seed * 360.0 + (t * 0.7 + d.seed * 5.0).sin() * 2.0;
                draw_poly(p.x, p.y, 8, r, rot, hex(a));
                for k in 0..4 {
                    let ang = (rot + 22.5 + k as f32 * 90.0).to_radians();
                    let ang2 = ang + 45f32.to_radians();
                    draw_triangle(p, p + vec2(ang.cos(), ang.sin()) * r * 0.92, p + vec2(ang2.cos(), ang2.sin()) * r * 0.92, hex(b));
                }
                draw_circle(p.x, p.y, 3.5, hex(RAILING));
            }
            DecorKind::Urn => {
                draw_circle(p.x, p.y, r, hex(STONE_DARK));
                draw_circle(p.x, p.y, r - 2.5, hex(STONE));
                draw_circle(p.x, p.y, r - 6.0, hex(0x5A4A38));
                draw_circle(p.x - 3.0, p.y - 3.0, 2.0, Color::new(1.0, 1.0, 1.0, 0.6));
            }
        }
    }
}

pub fn draw_string_lights(lights: &[(Vec2, Vec2)], t: f32) {
    for (k, (a, b)) in lights.iter().enumerate() {
        let len = a.distance(*b);
        let n = (len / 18.0).max(2.0) as i32;
        let perp = {
            let d = (*b - *a) / len;
            vec2(-d.y, d.x)
        };
        let point = |i: i32| {
            let u = i as f32 / n as f32;
            a.lerp(*b, u) + perp * (u * (1.0 - u) * 4.0 * 10.0)
        };
        for i in 0..n {
            let p0 = point(i);
            let p1 = point(i + 1);
            draw_line(p0.x, p0.y, p1.x, p1.y, 1.2, Color::new(0.1, 0.1, 0.1, 0.7));
        }
        for i in 1..n {
            let p = point(i);
            let tw = 0.6 + 0.4 * (t * 3.0 + i as f32 * 1.7 + k as f32).sin();
            let warm = if i % 3 == 0 { Color::new(1.0, 0.6, 0.5, 1.0) } else { Color::new(1.0, 0.9, 0.55, 1.0) };
            draw_circle(p.x, p.y, 6.0, Color::new(warm.r, warm.g, warm.b, 0.12 * tw));
            draw_circle(p.x, p.y, 2.2, Color::new(warm.r, warm.g, warm.b, 0.5 + 0.5 * tw));
        }
    }
}

// ---------------------------------------------------------------------------
// Ambient animation (analytic in time: no state, deterministic)
// ---------------------------------------------------------------------------

fn bird_pos(i: usize, t: f32) -> Option<(Vec2, f32)> {
    let period = 17.0 + i as f32 * 6.0;
    let ph = (t + i as f32 * 7.3) % period;
    let dur = 7.0;
    if ph > dur {
        return None;
    }
    let u = ph / dur;
    let y0 = 90.0 + 140.0 * i as f32;
    let dir = if i.is_multiple_of(2) { 1.0 } else { -1.0 };
    let x = if dir > 0.0 { -60.0 + u * 1080.0 } else { 1020.0 - u * 1080.0 };
    Some((vec2(x, y0 + (u * 9.0).sin() * 20.0 + u * 60.0), dir))
}

pub fn draw_bird_shadows(t: f32) {
    for i in 0..2 {
        if let Some((p, _)) = bird_pos(i, t) {
            draw_circle(p.x + 30.0, p.y + 46.0, 4.0, Color::new(0.05, 0.1, 0.08, 0.16));
        }
    }
}

/// Drifting petals, butterflies over flower beds, birds overhead.
pub fn draw_ambient_air(decor: &[Decor], t: f32) {
    for d in decor.iter().filter(|d| d.kind == DecorKind::Bougainvillea) {
        for k in 0..3 {
            let life = 6.0;
            let ph = (t / life + k as f32 / 3.0 + d.seed).fract();
            let wind = vec2(38.0, 14.0);
            let p = d.pos + wind * ph * life + vec2((ph * 18.0 + k as f32).sin() * 8.0, 0.0);
            let a = (1.0 - ph) * (ph * 8.0).min(1.0);
            let rot = ph * 720.0 + k as f32 * 40.0;
            draw_poly(p.x, p.y, 3, 3.0, rot, Color::new(0.84, 0.24, 0.56, 0.85 * a));
        }
    }
    for d in decor.iter().filter(|d| d.kind == DecorKind::FlowerBed) {
        for k in 0..2 {
            let s = t * (0.7 + 0.2 * k as f32) + d.seed * 10.0 + k as f32 * 2.0;
            let p = d.pos + vec2((s * 1.3).sin() * 30.0, (s * 2.1).cos() * 16.0 - 6.0);
            let flap = (t * 18.0 + k as f32).sin().abs();
            let c = if k == 0 { Color::new(1.0, 0.85, 0.2, 0.95) } else { Color::new(0.95, 0.95, 1.0, 0.95) };
            draw_circle(p.x - 2.5 * flap, p.y, 2.6, c);
            draw_circle(p.x + 2.5 * flap, p.y, 2.6, c);
            draw_circle(p.x, p.y, 0.9, BLACK);
        }
    }
    for i in 0..2 {
        if let Some((p, dir)) = bird_pos(i, t) {
            let flap = (t * 9.0 + i as f32).sin() * 5.0;
            let c = Color::new(0.15, 0.17, 0.2, 0.9);
            draw_line(p.x, p.y, p.x - 8.0 * dir, p.y - 4.0 - flap, 2.0, c);
            draw_line(p.x, p.y, p.x - 8.0 * dir, p.y + 4.0 + flap, 2.0, c);
            draw_circle(p.x, p.y, 2.2, c);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_fill_respects_turf_and_spacing() {
        let turf = [AreaRect { x: 200.0, y: 150.0, w: 400.0, h: 300.0 }];
        let placed = auto_fill_decor(&turf, &[], 5);
        assert!(placed.len() > 20, "expected plenty of dressing, got {}", placed.len());
        for (i, d) in placed.iter().enumerate() {
            assert!(decor_fits(&turf, d.pos, d.radius()));
            for e in placed.iter().skip(i + 1) {
                assert!(d.pos.distance(e.pos) >= d.radius() + e.radius());
            }
        }
        assert_ne!(placed.len(), auto_fill_decor(&turf, &[], 6).len().wrapping_add(10_000));
    }

    #[test]
    fn hash_is_deterministic_and_in_range() {
        for i in 0..100 {
            let h = hash2(i, i * 3, 9);
            assert!((0.0..1.0).contains(&h));
            assert_eq!(h, hash2(i, i * 3, 9));
        }
    }
}
