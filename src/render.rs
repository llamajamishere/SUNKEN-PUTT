//! Rendering in the exact 9-layer order inside a letterboxed 960x600 logical space.
//!
//! 1 courtyard, railing, turf & set dressing  2 water + bridges
//! 3 floor surfaces: sand, boost pads, glazed slopes, ice tiles, portal archways, mover tracks
//! 4 cup & flag  5 drop shadows  6 extruded walls, marble blocks, brass bumpers
//! 7 moving obstacles (sliders, windmills, oscillating bumpers, gate flaps)
//! 8 trail, aiming aids, ball  9 ambient air, string lights, particles, callouts, HUD, menus

use macroquad::prelude::*;

use crate::constants::*;
use crate::course::{AreaRect, Block, Course, Gate, Portal, Slope};
use crate::decor;
use crate::physics;
use crate::textures::draw_tiled;
use crate::{Game, GameState, Overlay, ParticleKind};

// ---------------------------------------------------------------------------
// Viewport mapping
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub scale: f32,
    pub offset_x: f32,
    pub offset_y: f32,
    pub screen_w: f32,
    pub screen_h: f32,
}

impl Viewport {
    /// Computes the uniform scale and centring offsets for the current window size.
    pub fn compute(screen_w: f32, screen_h: f32) -> Self {
        let sw = screen_w.max(1.0);
        let sh = screen_h.max(1.0);
        let scale = (sw / LOGICAL_W).min(sh / LOGICAL_H);
        Viewport {
            scale,
            offset_x: (sw - LOGICAL_W * scale) * 0.5,
            offset_y: (sh - LOGICAL_H * scale) * 0.5,
            screen_w: sw,
            screen_h: sh,
        }
    }

    pub fn screen_to_world(&self, p: Vec2) -> Vec2 {
        vec2((p.x - self.offset_x) / self.scale, (p.y - self.offset_y) / self.scale)
    }

    #[cfg(test)]
    pub fn world_to_screen(&self, p: Vec2) -> Vec2 {
        vec2(p.x * self.scale + self.offset_x, p.y * self.scale + self.offset_y)
    }

    /// Whole window expressed in logical coordinates (includes letterbox margins).
    pub fn visible_world(&self) -> Rect {
        Rect::new(
            -self.offset_x / self.scale,
            -self.offset_y / self.scale,
            self.screen_w / self.scale,
            self.screen_h / self.scale,
        )
    }

    fn camera(&self, shake: Vec2) -> Camera2D {
        let r = self.visible_world();
        Camera2D {
            target: vec2(r.x + r.w * 0.5, r.y + r.h * 0.5) - shake,
            zoom: vec2(2.0 / r.w, 2.0 / r.h),
            ..Default::default()
        }
    }
}

// ---------------------------------------------------------------------------
// UI layout (shared by input and drawing)
// ---------------------------------------------------------------------------

pub mod layout {
    use macroquad::prelude::*;

    fn centered(cx: f32, cy: f32, w: f32, h: f32) -> Rect {
        Rect::new(cx - w * 0.5, cy - h * 0.5, w, h)
    }

    pub fn title_play() -> Rect {
        centered(480.0, 360.0, 240.0, 56.0)
    }
    pub fn title_courses() -> Rect {
        centered(480.0, 430.0, 240.0, 48.0)
    }
    pub fn course_card(i: usize) -> Rect {
        let col = (i % 3) as f32;
        let row = (i / 3) as f32;
        Rect::new(140.0 + col * 236.0, 140.0 + row * 104.0, 220.0, 92.0)
    }
    pub fn course_back() -> Rect {
        centered(480.0, 492.0, 180.0, 44.0)
    }
    pub fn pause_resume() -> Rect {
        centered(480.0, 250.0, 240.0, 46.0)
    }
    pub fn pause_restart() -> Rect {
        centered(480.0, 306.0, 240.0, 46.0)
    }
    pub fn pause_courses() -> Rect {
        centered(480.0, 362.0, 240.0, 46.0)
    }
    pub fn pause_menu() -> Rect {
        centered(480.0, 418.0, 240.0, 46.0)
    }
    pub fn next_hole() -> Rect {
        centered(480.0, 372.0, 220.0, 48.0)
    }
    pub fn play_again() -> Rect {
        centered(400.0, 528.0, 200.0, 46.0)
    }
    pub fn summary_menu() -> Rect {
        centered(620.0, 528.0, 160.0, 46.0)
    }
}

// ---------------------------------------------------------------------------
// Primitive helpers
// ---------------------------------------------------------------------------

fn capsule(a: Vec2, b: Vec2, r: f32, c: Color) {
    if a.distance_squared(b) > 1e-6 {
        draw_line(a.x, a.y, b.x, b.y, r * 2.0, c);
    }
    draw_circle(a.x, a.y, r, c);
    draw_circle(b.x, b.y, r, c);
}

fn rounded_rect(r: Rect, rad: f32, c: Color) {
    let rad = rad.min(r.w * 0.5).min(r.h * 0.5);
    draw_rectangle(r.x + rad, r.y, r.w - 2.0 * rad, r.h, c);
    draw_rectangle(r.x, r.y + rad, rad, r.h - 2.0 * rad, c);
    draw_rectangle(r.x + r.w - rad, r.y + rad, rad, r.h - 2.0 * rad, c);
    for (x, y) in [
        (r.x + rad, r.y + rad),
        (r.x + r.w - rad, r.y + rad),
        (r.x + rad, r.y + r.h - rad),
        (r.x + r.w - rad, r.y + r.h - rad),
    ] {
        draw_circle(x, y, rad, c);
    }
}

/// Crisp text in logical units: rasterised at the real on-screen pixel size.
struct Text {
    scale: f32,
}

impl Text {
    fn params(&self, size: f32, color: Color) -> TextParams<'static> {
        let px = (size * self.scale).round().clamp(1.0, 400.0);
        TextParams {
            font: None,
            font_size: px as u16,
            font_scale: size / px,
            color,
            ..Default::default()
        }
    }

    fn width(&self, s: &str, size: f32) -> f32 {
        let px = (size * self.scale).round().clamp(1.0, 400.0);
        measure_text(s, None, px as u16, size / px).width
    }

    fn left(&self, s: &str, x: f32, y: f32, size: f32, color: Color) {
        draw_text_ex(s, x, y, self.params(size, color));
    }

    fn center(&self, s: &str, cx: f32, y: f32, size: f32, color: Color) {
        let w = self.width(s, size);
        self.left(s, cx - w * 0.5, y, size, color);
    }

    fn right(&self, s: &str, rx: f32, y: f32, size: f32, color: Color) {
        let w = self.width(s, size);
        self.left(s, rx - w, y, size, color);
    }

    fn center_shadow(&self, s: &str, cx: f32, y: f32, size: f32, color: Color) {
        let sh = Color::new(0.0, 0.0, 0.0, 0.35 * color.a);
        self.center(s, cx + size * 0.05, y + size * 0.07, size, sh);
        self.center(s, cx, y, size, color);
    }
}

fn button(t: &Text, r: Rect, label: &str, mouse: Vec2, primary: bool) {
    let hover = r.contains(mouse);
    let lift = if hover { -2.0 } else { 0.0 };
    let (face, edge, txt) = if primary {
        (hex(UI_ACCENT), hex(0xA8382B), WHITE)
    } else {
        (hex(UI_PANEL), hex(WALL_OUTLINE), hex(UI_TEXT_DARK))
    };
    rounded_rect(Rect::new(r.x + 3.0, r.y + 6.0, r.w, r.h), 12.0, drop_shadow());
    rounded_rect(Rect::new(r.x, r.y + 4.0 + lift, r.w, r.h), 12.0, edge);
    let face = if hover { Color::new((face.r + 0.06).min(1.0), (face.g + 0.06).min(1.0), (face.b + 0.06).min(1.0), 1.0) } else { face };
    rounded_rect(Rect::new(r.x, r.y + lift, r.w, r.h), 12.0, face);
    let size = (r.h * 0.48).min(26.0);
    t.center(label, r.x + r.w * 0.5, r.y + lift + r.h * 0.5 + size * 0.36, size, txt);
}

fn panel(r: Rect) {
    rounded_rect(Rect::new(r.x + 6.0, r.y + 8.0, r.w, r.h), 18.0, drop_shadow());
    rounded_rect(r, 18.0, hex(WALL_OUTLINE));
    rounded_rect(Rect::new(r.x + 3.0, r.y + 3.0, r.w - 6.0, r.h - 6.0), 16.0, hex(UI_PANEL));
}

// ---------------------------------------------------------------------------
// New obstacle drawing helpers
// ---------------------------------------------------------------------------

fn quad(c: [Vec2; 4], col: Color) {
    draw_triangle(c[0], c[1], c[2], col);
    draw_triangle(c[0], c[2], c[3], col);
}

fn chevron(p: Vec2, d: Vec2, size: f32, thick: f32, col: Color) {
    let perp = vec2(-d.y, d.x);
    let tip = p + d * size * 0.6;
    let back = p - d * size * 0.4;
    let l = back + perp * size * 0.7;
    let r = back - perp * size * 0.7;
    draw_line(l.x, l.y, tip.x, tip.y, thick, col);
    draw_line(r.x, r.y, tip.x, tip.y, thick, col);
}

/// Glazed blue tiles with drift chevrons that crawl along the slope direction.
fn draw_slope(s: &Slope, t: f32) {
    let r = s.rect;
    draw_rectangle(r.x - 3.0, r.y - 3.0, r.w + 6.0, r.h + 6.0, hex(STONE_DARK));
    draw_rectangle(r.x, r.y, r.w, r.h, hex(SLOPE_TILE));
    let tile = 20.0;
    let grout = Color::new(1.0, 1.0, 1.0, 0.16);
    let mut x = r.x + tile;
    while x < r.x + r.w - 1.0 {
        draw_line(x, r.y, x, r.y + r.h, 1.0, grout);
        x += tile;
    }
    let mut y = r.y + tile;
    while y < r.y + r.h - 1.0 {
        draw_line(r.x, y, r.x + r.w, y, 1.0, grout);
        y += tile;
    }
    // Glaze shine on the "high" side of the slope.
    let hi = Color::new(1.0, 1.0, 1.0, 0.18);
    let d = s.dir;
    if d.x.abs() > d.y.abs() {
        let sx = if d.x > 0.0 { r.x } else { r.x + r.w - 10.0 };
        draw_rectangle(sx, r.y, 10.0, r.h, hi);
    } else {
        let sy = if d.y > 0.0 { r.y } else { r.y + r.h - 10.0 };
        draw_rectangle(r.x, sy, r.w, 10.0, hi);
    }
    // Chevrons wrap around inside the rect and fade near the edges.
    let spacing = 40.0;
    let phase = (t * 26.0) % spacing;
    let nx = (r.w / spacing).ceil() as i32;
    let ny = (r.h / spacing).ceil() as i32;
    for i in 0..nx {
        for j in 0..ny {
            let base = vec2(spacing * (i as f32 + 0.5), spacing * (j as f32 + 0.5)) + d * phase;
            let lp = vec2(base.x.rem_euclid(nx as f32 * spacing), base.y.rem_euclid(ny as f32 * spacing));
            if lp.x > r.w || lp.y > r.h {
                continue;
            }
            let edge = lp.x.min(r.w - lp.x).min(lp.y).min(r.h - lp.y);
            let a = (edge / 14.0).clamp(0.0, 1.0) * 0.85;
            if a > 0.02 {
                chevron(vec2(r.x, r.y) + lp, d, 14.0, 3.0, with_alpha(hex(SLOPE_ARROW), a));
            }
        }
    }
}

/// Polished ice tiles with a sheen wave travelling diagonally across them.
fn draw_ice(r: &AreaRect, t: f32) {
    draw_rectangle(r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0, hex(0x9CC9D6));
    draw_rectangle(r.x, r.y, r.w, r.h, hex(ICE_TILE));
    let tile = 30.0;
    let nx = (r.w / tile).ceil() as i32;
    let ny = (r.h / tile).ceil() as i32;
    for i in 0..nx {
        for j in 0..ny {
            let x0 = r.x + i as f32 * tile;
            let y0 = r.y + j as f32 * tile;
            let w = tile.min(r.x + r.w - x0);
            let h = tile.min(r.y + r.h - y0);
            if (i + j) % 2 == 0 {
                draw_rectangle(x0, y0, w, h, Color::new(0.75, 0.9, 0.95, 0.35));
            }
            let wave = (t * 1.6 - (i + j) as f32 * 0.55).sin().max(0.0);
            if w > 12.0 && h > 12.0 {
                let a = 0.15 + 0.6 * wave;
                draw_line(x0 + 5.0, y0 + h - 7.0, x0 + w - 7.0, y0 + 5.0, 2.0, with_alpha(hex(ICE_GLINT), a));
                draw_line(x0 + 11.0, y0 + h - 5.0, x0 + w - 5.0, y0 + 11.0, 1.0, with_alpha(hex(ICE_GLINT), a * 0.6));
            }
            // Occasional star glint.
            let g = (t * 0.9 + decor::hash2(i, j, 7) * 6.0).fract();
            if g < 0.12 && w > 16.0 && h > 16.0 {
                let k = 1.0 - (g / 0.12 - 0.5).abs() * 2.0;
                let c = vec2(x0 + w * 0.5, y0 + h * 0.5);
                let s = 5.0 * k;
                draw_line(c.x - s, c.y, c.x + s, c.y, 1.5, WHITE);
                draw_line(c.x, c.y - s, c.x, c.y + s, 1.5, WHITE);
            }
        }
    }
    let mut x = r.x + tile;
    while x < r.x + r.w - 1.0 {
        draw_line(x, r.y, x, r.y + r.h, 1.0, Color::new(0.5, 0.7, 0.8, 0.45));
        x += tile;
    }
    let mut y = r.y + tile;
    while y < r.y + r.h - 1.0 {
        draw_line(r.x, y, r.x + r.w, y, 1.0, Color::new(0.5, 0.7, 0.8, 0.45));
        y += tile;
    }
}

/// Stone archway ring with a rotating coloured swirl (entry) and a smaller marked exit ring.
fn draw_portal(p: &Portal, t: f32, flash: f32) {
    let col = hex(p.color);
    let r = PORTAL_RADIUS;
    // Entry.
    let e = p.entry;
    let glow = 0.25 + 0.25 * (t * 3.0).sin().abs() + 0.5 * flash;
    draw_circle(e.x, e.y, r + 12.0 + 6.0 * flash, with_alpha(col, 0.18 * glow));
    draw_circle(e.x, e.y + 3.0, r + 6.0, hex(STONE_DARK));
    draw_circle(e.x, e.y, r + 6.0, hex(PORTAL_STONE));
    for k in 0..8 {
        let a = k as f32 * std::f32::consts::TAU / 8.0;
        let q = e + vec2(a.cos(), a.sin()) * (r + 3.0);
        draw_circle(q.x, q.y, 1.6, hex(STONE_DARK));
    }
    draw_circle(e.x, e.y, r, Color::new(col.r * 0.35, col.g * 0.35, col.b * 0.35, 1.0));
    let light = Color::new((col.r + 0.35).min(1.0), (col.g + 0.35).min(1.0), (col.b + 0.35).min(1.0), 0.9);
    for k in 0..3 {
        let rot = t * 160.0 + k as f32 * 120.0;
        draw_arc(e.x, e.y, 24, r * 0.75, rot, 3.0, 110.0, light);
        draw_arc(e.x, e.y, 24, r * 0.4, -rot * 1.3 + 30.0, 2.5, 90.0, with_alpha(col, 0.95));
    }
    draw_circle(e.x, e.y, 3.0 + 1.5 * (t * 6.0).sin().abs(), WHITE);
    // Exit.
    let x = p.exit;
    let rx = r * 0.75;
    draw_circle(x.x, x.y, rx + 8.0 + 6.0 * flash, with_alpha(col, 0.15 * glow));
    draw_circle_lines(x.x, x.y, rx + 3.0, 4.0, hex(PORTAL_STONE));
    draw_circle_lines(x.x, x.y, rx - 1.0, 2.0, with_alpha(col, 0.9));
    let pulse = (t * 2.0).fract();
    draw_circle_lines(x.x, x.y, rx * (0.3 + 0.7 * pulse), 1.5, with_alpha(col, 0.8 * (1.0 - pulse)));
    chevron(x + p.exit_dir * (rx + 14.0), p.exit_dir, 12.0, 3.0, with_alpha(col, 0.9));
}

fn gate_unit(g: &Gate) -> (Vec2, f32) {
    let d = g.b - g.a;
    let len = d.length();
    (d / len.max(1e-6), len)
}

fn draw_block_extruded(b: &Block) {
    let c = b.corners();
    let mut k = 1.5;
    while k <= WALL_FRONT_DEPTH {
        quad(c.map(|p| p + vec2(0.0, k)), hex(MARBLE_FRONT));
        k += 1.5;
    }
    // Front-face bottom edge.
    let bottom = c.map(|p| p + vec2(0.0, WALL_FRONT_DEPTH));
    for i in 0..4 {
        let (a, e) = (bottom[i], bottom[(i + 1) % 4]);
        draw_line(a.x, a.y, e.x, e.y, 1.5, with_alpha(hex(WALL_OUTLINE), 0.8));
    }
    quad(c, hex(MARBLE));
    // Veins.
    let h = b.half;
    let vein = with_alpha(hex(MARBLE_VEIN), 0.9);
    let seeds = [(-0.85, 0.3, -0.2, -0.5), (-0.1, 0.6, 0.7, -0.1), (0.35, -0.6, 0.9, 0.45)];
    for (x0, y0, x1, y1) in seeds {
        let p0 = b.to_world(vec2(h.x * x0, h.y * y0));
        let p1 = b.to_world(vec2(h.x * x1, h.y * y1));
        draw_line(p0.x, p0.y, p1.x, p1.y, 1.2, vein);
    }
    // Top bevel highlight + outline.
    for i in 0..4 {
        let (a, e) = (c[i], c[(i + 1) % 4]);
        draw_line(a.x, a.y, e.x, e.y, 2.0, hex(WALL_OUTLINE));
    }
    let hl = Color::new(1.0, 1.0, 1.0, 0.55);
    let inner = [b.to_world(vec2(-h.x + 2.5, -h.y + 2.5)), b.to_world(vec2(h.x - 2.5, -h.y + 2.5))];
    draw_line(inner[0].x, inner[0].y, inner[1].x, inner[1].y, 1.5, hl);
}

fn draw_brass(pos: Vec2, r: f32) {
    draw_circle(pos.x, pos.y + 3.0, r, hex(BUMPER_RIM));
    draw_circle(pos.x, pos.y, r, hex(BUMPER_RIM));
    draw_circle(pos.x, pos.y, r - 3.0, hex(BUMPER_BRASS));
    draw_circle(pos.x - r * 0.18, pos.y - r * 0.2, r * 0.55, hex(BUMPER_HIGHLIGHT));
    draw_circle(pos.x, pos.y, r * 0.38, hex(BUMPER_BRASS));
    draw_circle(pos.x - r * 0.35, pos.y - r * 0.4, r * 0.14, WHITE);
    draw_circle_lines(pos.x, pos.y, r - 1.5, 1.5, with_alpha(hex(BUMPER_RIM), 0.8));
}

fn mover_scale(g: &Game, i: usize) -> f32 {
    let a = g.mover_anim.get(i).copied().unwrap_or(0.0);
    1.0 + (BUMPER_SPRING_SCALE - 1.0) * a * (a * 9.0).cos().abs()
}

/// Saloon-style double flap hinged at both posts, swinging open toward `allow`.
fn gate_leaves(g: &Gate, swing: f32, t: f32) -> [(Vec2, Vec2); 2] {
    let (u, len) = gate_unit(g);
    let theta = swing * 1.25 + (t * 2.2).sin() * 0.03;
    let half = len * 0.5 - 2.0;
    let d1 = u * theta.cos() + g.allow * theta.sin();
    let d2 = -u * theta.cos() + g.allow * theta.sin();
    [(g.a, g.a + d1 * half), (g.b, g.b + d2 * half)]
}

// ---------------------------------------------------------------------------
// Frame
// ---------------------------------------------------------------------------

pub fn draw_frame(g: &Game, vp: &Viewport) {
    clear_background(hex(COURTYARD));
    let shake = if g.shake > 0.0 {
        let k = (g.shake / 0.2).min(1.0) * SCREEN_SHAKE_PX;
        vec2(rand::gen_range(-k, k), rand::gen_range(-k, k))
    } else {
        Vec2::ZERO
    };
    set_camera(&vp.camera(shake));
    let t = Text { scale: vp.scale };
    let c = g.course();

    layer1_courtyard_turf(g, vp, c);
    layer2_water_bridges(g, c);
    layer3_sand_boost(g, c);
    layer4_cup_flag(g, c);
    layer5_shadows(g, c);
    layer6_walls(g, c);
    layer7_moving(g, c);
    layer8_aim_ball(g, c);
    layer9_fx_ui(g, c, &t);

    set_default_camera();
}

// 1 ------------------------------------------------------------------------
fn layer1_courtyard_turf(g: &Game, vp: &Viewport, c: &Course) {
    // Terracotta courtyard with azulejo inserts (fills the letterbox too), rooftop railing.
    decor::draw_courtyard(vp.visible_world(), g.time);
    decor::draw_railing();
    // Mosaic border and planter fringe hugging the turf outline.
    decor::draw_turf_border(&c.turf);

    // Turf with globally aligned mowing stripes, clipped to each turf rectangle.
    let stripe = hex(TURF_STRIPE);
    let w: f32 = 55.0;
    for r in &c.turf {
        draw_rectangle(r.x, r.y, r.w, r.h, hex(TURF_PRIMARY));
        let first = ((r.x - 40.0) / w).floor() as i32;
        let mut i = first;
        loop {
            let sx = 40.0 + i as f32 * w;
            if sx >= r.x + r.w {
                break;
            }
            if i.rem_euclid(2) == 1 {
                let x0 = sx.max(r.x);
                let x1 = (sx + w).min(r.x + r.w);
                if x1 > x0 {
                    draw_rectangle(x0, r.y, x1 - x0, r.h, stripe);
                }
            }
            i += 1;
        }
        draw_tiled(&g.tex.grass_grain, Rect::new(r.x, r.y, r.w, r.h), Vec2::ZERO, WHITE);
    }

    // Set dressing (non-colliding) with its own soft shadows, all in the base layer.
    decor::draw_decor_shadows(&c.decor);
    decor::draw_decor(&c.decor, g.time);
}

// 2 ------------------------------------------------------------------------
fn layer2_water_bridges(g: &Game, c: &Course) {
    let t = g.time;
    for w in &c.waters {
        draw_rectangle(w.x, w.y, w.w, w.h, hex(WATER_DEEP));
        let inset = 5.0;
        let r = Rect::new(w.x + inset, w.y + inset, w.w - inset * 2.0, w.h - inset * 2.0);
        draw_rectangle(r.x, r.y, r.w, r.h, hex(WATER_SURFACE));
        // Two caustic layers scrolling in different directions.
        draw_tiled(&g.tex.caustics, r, vec2(t * 14.0, t * 6.0), WHITE);
        draw_tiled(&g.tex.caustics, r, vec2(-t * 9.0 + 40.0, t * 11.0 + 64.0), Color::new(1.0, 1.0, 1.0, 0.5));
        // Animated ripple lines.
        let rip = with_alpha(hex(WATER_RIPPLE), 0.35);
        let mut yy = r.y + 14.0;
        let mut k = 0.0;
        while yy < r.y + r.h - 6.0 {
            let seg = 18.0;
            let mut xx = r.x + ((t * 20.0 + k * 37.0) % (seg * 3.0)) - seg * 3.0;
            while xx < r.x + r.w {
                let x0 = xx.max(r.x + 2.0);
                let x1 = (xx + seg).min(r.x + r.w - 2.0);
                if x1 > x0 {
                    let wob = (t * 2.0 + xx * 0.05 + k).sin() * 1.5;
                    draw_line(x0, yy + wob, x1, yy + wob, 1.5, rip);
                }
                xx += seg * 3.0;
            }
            yy += 22.0;
            k += 1.0;
        }
    }
    for b in &c.bridges {
        // Shadow cast onto the water, deck, planks and rails.
        draw_rectangle(b.x + 3.0, b.y + 5.0, b.w, b.h, Color::new(0.0, 0.1, 0.1, 0.25));
        draw_rectangle(b.x, b.y, b.w, b.h, hex(BRIDGE));
        let line = with_alpha(hex(WALL_OUTLINE), 0.8);
        if b.w >= b.h {
            let mut x = b.x + 12.0;
            while x < b.x + b.w - 2.0 {
                draw_line(x, b.y + 4.0, x, b.y + b.h - 4.0, 1.5, line);
                x += 12.0;
            }
            draw_rectangle(b.x, b.y, b.w, 4.0, hex(WALL_OUTLINE));
            draw_rectangle(b.x, b.y + b.h - 4.0, b.w, 4.0, hex(WALL_OUTLINE));
        } else {
            let mut y = b.y + 12.0;
            while y < b.y + b.h - 2.0 {
                draw_line(b.x + 4.0, y, b.x + b.w - 4.0, y, 1.5, line);
                y += 12.0;
            }
            draw_rectangle(b.x, b.y, 4.0, b.h, hex(WALL_OUTLINE));
            draw_rectangle(b.x + b.w - 4.0, b.y, 4.0, b.h, hex(WALL_OUTLINE));
        }
    }
}

// 3 ------------------------------------------------------------------------
fn layer3_sand_boost(g: &Game, c: &Course) {
    for s in &c.sands {
        draw_texture_ex(
            &g.tex.sand,
            s.pos.x - s.r,
            s.pos.y - s.r,
            WHITE,
            DrawTextureParams { dest_size: Some(vec2(s.r * 2.0, s.r * 2.0)), ..Default::default() },
        );
    }
    for b in &c.boosts {
        let r = Rect::new(b.rect.x, b.rect.y, b.rect.w, b.rect.h);
        rounded_rect(Rect::new(r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0), 8.0, hex(0xC94A30));
        rounded_rect(r, 7.0, hex(BOOST_PAD));
        // Animated chevrons travelling along the boost direction.
        let d = b.dir;
        let perp = vec2(-d.y, d.x);
        let center = vec2(r.x + r.w * 0.5, r.y + r.h * 0.5);
        let along = (r.w * d.x.abs() + r.h * d.y.abs()) * 0.5;
        let across = (r.w * d.y.abs() + r.h * d.x.abs()) * 0.5;
        let spacing = 26.0;
        let phase = (g.time * 55.0) % spacing;
        let arm = (across * 0.55).min(18.0);
        let mut s = -along - spacing + phase;
        while s < along {
            let head = s + arm * 0.6;
            if s - arm * 0.1 > -along + 4.0 && head < along - 4.0 {
                let edge = 1.0 - (s.abs() / along).powi(2);
                let col = with_alpha(hex(BOOST_CHEVRON), (0.25 + 0.75 * edge).clamp(0.0, 1.0));
                let tip = center + d * head;
                let back = center + d * s;
                let l = back + perp * arm;
                let rr = back - perp * arm;
                draw_line(l.x, l.y, tip.x, tip.y, 4.0, col);
                draw_line(rr.x, rr.y, tip.x, tip.y, 4.0, col);
            }
            s += spacing;
        }
    }
    for sl in &c.slopes {
        draw_slope(sl, g.time);
    }
    for r in &c.ices {
        draw_ice(r, g.time);
    }
    // Brass track grooves the oscillating bumpers ride along.
    for m in &c.movers {
        draw_line(m.a.x, m.a.y, m.b.x, m.b.y, 8.0, Color::new(0.1, 0.12, 0.1, 0.18));
        let len = m.a.distance(m.b);
        let d = (m.b - m.a) / len.max(1e-6);
        let mut s = 0.0;
        while s < len {
            let p0 = m.a + d * s;
            let p1 = m.a + d * (s + 8.0).min(len);
            draw_line(p0.x, p0.y, p1.x, p1.y, 2.0, with_alpha(hex(BUMPER_RIM), 0.55));
            s += 16.0;
        }
        for e in [m.a, m.b] {
            draw_circle(e.x, e.y, 5.0, with_alpha(hex(BUMPER_RIM), 0.7));
        }
    }
    // Painted floor arrows showing which way each one-way gate opens.
    for gt in &c.gates {
        let mid = (gt.a + gt.b) * 0.5;
        for k in [-1.0f32, 1.0] {
            let p = mid + gt.allow * (k * 26.0 - 4.0);
            chevron(p, gt.allow, 16.0, 4.0, with_alpha(hex(GATE_WOOD), 0.8));
        }
    }
    for p in &c.portals {
        draw_portal(p, g.time, g.portal_flash);
    }
}

// 4 ------------------------------------------------------------------------
fn layer4_cup_flag(g: &Game, c: &Course) {
    let cup = c.cup;
    draw_circle(cup.x, cup.y, HOLE_RADIUS + 3.0, Color::new(1.0, 1.0, 1.0, 0.55));
    draw_circle(cup.x, cup.y, HOLE_RADIUS + 1.0, hex(0x5E6B63));
    draw_circle(cup.x, cup.y, HOLE_RADIUS, hex(0x0C1A13));
    draw_circle(cup.x + 2.0, cup.y + 3.0, HOLE_RADIUS - 4.0, hex(0x050C08));

    let a = g.flag_alpha;
    let pole_top = cup + vec2(0.0, -58.0);
    draw_line(cup.x, cup.y, pole_top.x, pole_top.y, 3.0, with_alpha(hex(FLAG_POLE), a));
    draw_circle(pole_top.x, pole_top.y, 2.5, with_alpha(hex(0xF7D774), a));
    // Waving pennant as a strip of triangles.
    let segs = 10;
    let len = 36.0;
    let height = 22.0;
    let col = with_alpha(hex(FLAG_PENNANT), a);
    let col_dark = with_alpha(hex(0xB83A2C), a);
    let mut prev_top = pole_top + vec2(0.0, 2.0);
    let mut prev_bot = pole_top + vec2(0.0, 2.0 + height);
    for i in 1..=segs {
        let u = i as f32 / segs as f32;
        let wave = (g.time * 6.0 - u * 5.0).sin() * 3.5 * u;
        let h = height * (1.0 - u * 0.85);
        let mid = pole_top.y + 2.0 + height * 0.5 + wave;
        let top = vec2(pole_top.x + u * len, mid - h * 0.5);
        let bot = vec2(pole_top.x + u * len, mid + h * 0.5);
        let shade = if (g.time * 6.0 - u * 5.0).cos() > 0.0 { col } else { col_dark };
        draw_triangle(prev_top, prev_bot, top, shade);
        draw_triangle(prev_bot, bot, top, shade);
        prev_top = top;
        prev_bot = bot;
    }
}

fn ball_visible(g: &Game) -> bool {
    g.water_timer.is_none() && g.state != GameState::Summary
}

fn ball_draw_scale(g: &Game) -> f32 {
    let p = (g.pop_timer / 0.3).clamp(0.0, 1.0);
    // Pop-in with a small overshoot.
    let pop = if p < 1.0 { 1.0 - (1.0 - p).powi(3) + (p * std::f32::consts::PI).sin() * 0.15 } else { 1.0 };
    pop * g.ball_scale
}

// 5 ------------------------------------------------------------------------
fn layer5_shadows(g: &Game, c: &Course) {
    let sh = drop_shadow();
    let o = vec2(SHADOW_OFFSET_X, SHADOW_OFFSET_Y);
    for w in &c.walls {
        capsule(w.a + o + vec2(0.0, WALL_FRONT_DEPTH * 0.5), w.b + o + vec2(0.0, WALL_FRONT_DEPTH * 0.5), WALL_HALF_THICK, sh);
    }
    for (i, b) in c.bumpers.iter().enumerate() {
        let s = bumper_scale(g, i);
        draw_circle(b.pos.x + o.x, b.pos.y + o.y, b.r * s, sh);
    }
    for s in &c.sliders {
        let (a, b, r) = s.capsule(g.time);
        capsule(a + o, b + o, r, sh);
    }
    for m in &c.windmills {
        for (a, b, r) in m.blades(g.time) {
            capsule(a + o, b + o, r, sh);
        }
        draw_circle(m.pos.x + o.x, m.pos.y + o.y, m.thick * 0.85, sh);
    }
    for b in &c.blocks {
        quad(b.corners().map(|p| p + o + vec2(0.0, WALL_FRONT_DEPTH * 0.5)), sh);
    }
    for (i, m) in c.movers.iter().enumerate() {
        let p = m.pos(g.time);
        draw_circle(p.x + o.x, p.y + o.y, m.r * mover_scale(g, i), sh);
    }
    for (i, gt) in c.gates.iter().enumerate() {
        let swing = g.gate_anim.get(i).copied().unwrap_or(0.0);
        for (a, b) in gate_leaves(gt, swing, g.time) {
            capsule(a + o * 0.6, b + o * 0.6, GATE_HALF_THICK, sh);
        }
    }
    decor::draw_bird_shadows(g.time);
    if ball_visible(g) {
        let s = ball_draw_scale(g);
        if s > 0.01 {
            draw_circle(g.ball.pos.x + o.x * 0.6, g.ball.pos.y + o.y * 0.6, BALL_RADIUS * s, sh);
        }
    }
}

fn bumper_scale(g: &Game, i: usize) -> f32 {
    let a = g.bumper_anim.get(i).copied().unwrap_or(0.0);
    // Spring: overshoot to 1.18 then settle.
    1.0 + (BUMPER_SPRING_SCALE - 1.0) * a * (a * 9.0).cos().abs()
}

// 6 ------------------------------------------------------------------------
fn layer6_walls(g: &Game, c: &Course) {
    let front = hex(WALL_FRONT);
    for w in &c.walls {
        let mut k = 1.0;
        while k <= WALL_FRONT_DEPTH {
            let d = vec2(0.0, k);
            capsule(w.a + d, w.b + d, WALL_HALF_THICK, front);
            k += 1.5;
        }
        let d = vec2(0.0, WALL_FRONT_DEPTH);
        capsule(w.a + d, w.b + d, WALL_HALF_THICK, front);
    }
    // Bottom shading line of the front faces.
    for w in &c.walls {
        let d = vec2(0.0, WALL_FRONT_DEPTH + WALL_HALF_THICK - 1.0);
        if (w.b.x - w.a.x).abs() > 1.0 {
            draw_line(w.a.x, w.a.y + d.y, w.b.x, w.b.y + d.y, 2.0, with_alpha(hex(WALL_OUTLINE), 0.9));
        }
    }
    let outline = hex(WALL_OUTLINE);
    let top = hex(WALL_TOP);
    for w in &c.walls {
        capsule(w.a, w.b, WALL_HALF_THICK, outline);
    }
    for w in &c.walls {
        capsule(w.a, w.b, WALL_HALF_THICK - 1.6, top);
    }

    // Brass bumpers (static solids) with spring scale.
    for (i, b) in c.bumpers.iter().enumerate() {
        let s = bumper_scale(g, i);
        let r = b.r * s;
        draw_circle(b.pos.x, b.pos.y + 3.0, r, hex(BUMPER_RIM));
        draw_circle(b.pos.x, b.pos.y, r, hex(BUMPER_RIM));
        draw_circle(b.pos.x, b.pos.y, r - 3.0, hex(BUMPER_BRASS));
        draw_circle(b.pos.x - r * 0.18, b.pos.y - r * 0.2, r * 0.55, hex(BUMPER_HIGHLIGHT));
        draw_circle(b.pos.x, b.pos.y, r * 0.38, hex(BUMPER_BRASS));
        draw_circle(b.pos.x - r * 0.35, b.pos.y - r * 0.4, r * 0.14, WHITE);
        draw_circle_lines(b.pos.x, b.pos.y, r - 1.5, 1.5, with_alpha(hex(BUMPER_RIM), 0.8));
    }
    for b in &c.blocks {
        draw_block_extruded(b);
    }
}

// 7 ------------------------------------------------------------------------
fn layer7_moving(g: &Game, c: &Course) {
    let t = g.time;
    for s in &c.sliders {
        let (a, b, r) = s.capsule(t);
        for k in 1..=4 {
            let d = vec2(0.0, k as f32 * 2.0);
            capsule(a + d, b + d, r, hex(WALL_FRONT));
        }
        capsule(a, b, r, hex(WALL_OUTLINE));
        capsule(a, b, r - 1.6, hex(0xEDE3CF));
        // Limestone block joints.
        let y0 = a.y - r;
        let y1 = b.y + r;
        let mut y = y0 + 22.0;
        while y < y1 - 8.0 {
            draw_line(a.x - r + 3.0, y, a.x + r - 3.0, y, 1.2, with_alpha(hex(WALL_OUTLINE), 0.9));
            y += 22.0;
        }
        draw_line(a.x - r * 0.4, y0 + 6.0, a.x - r * 0.4, y1 - 6.0, 1.0, Color::new(1.0, 1.0, 1.0, 0.5));
    }
    for m in &c.windmills {
        let blades = m.blades(t);
        let depth = vec2(0.0, 6.0);
        for (a, b, r) in blades {
            capsule(a + depth, b + depth, r, hex(WALL_FRONT));
        }
        for (a, b, r) in blades {
            capsule(a, b, r, hex(WALL_OUTLINE));
            capsule(a, b, r - 1.6, hex(WALL_TOP));
            let dir = (b - a).normalize_or_zero();
            let s0 = a + dir * 22.0;
            let s1 = b - dir * 4.0;
            draw_line(s0.x, s0.y, s1.x, s1.y, r * 0.7, hex(FLAG_PENNANT));
        }
        // Hub cap with extruded depth.
        let hr = m.thick * 0.85;
        draw_circle(m.pos.x, m.pos.y + 4.0, hr, hex(BUMPER_RIM));
        draw_circle(m.pos.x, m.pos.y, hr, hex(BUMPER_BRASS));
        draw_circle(m.pos.x - 2.0, m.pos.y - 2.0, hr * 0.55, hex(BUMPER_HIGHLIGHT));
        draw_circle(m.pos.x, m.pos.y, 2.5, hex(BUMPER_RIM));
    }
    for (i, m) in c.movers.iter().enumerate() {
        let p = m.pos(t);
        let r = m.r * mover_scale(g, i);
        draw_brass(p, r);
        // Engraved ring marks it as a moving piece.
        draw_circle_lines(p.x, p.y, r * 0.7, 1.2, with_alpha(hex(BUMPER_RIM), 0.7));
    }
    for (i, gt) in c.gates.iter().enumerate() {
        let swing = g.gate_anim.get(i).copied().unwrap_or(0.0);
        for (a, b) in gate_leaves(gt, swing, t) {
            capsule(a + vec2(0.0, 3.0), b + vec2(0.0, 3.0), GATE_HALF_THICK, hex(WALL_OUTLINE));
            capsule(a, b, GATE_HALF_THICK, hex(GATE_WOOD));
            capsule(a, b, GATE_HALF_THICK - 2.0, hex(GATE_WOOD_LIGHT));
            let d = (b - a).normalize_or_zero();
            let mut s = 10.0;
            while s < a.distance(b) - 4.0 {
                let q = a + d * s;
                let n = vec2(-d.y, d.x) * (GATE_HALF_THICK - 1.0);
                draw_line(q.x - n.x, q.y - n.y, q.x + n.x, q.y + n.y, 1.0, hex(GATE_WOOD));
                s += 10.0;
            }
        }
        // Stone posts.
        for p in [gt.a, gt.b] {
            draw_circle(p.x, p.y + 4.0, WALL_HALF_THICK, hex(WALL_FRONT));
            draw_circle(p.x, p.y, WALL_HALF_THICK, hex(WALL_OUTLINE));
            draw_circle(p.x, p.y, WALL_HALF_THICK - 2.0, hex(STONE));
            draw_circle(p.x - 2.0, p.y - 2.0, 2.0, hex(GATE_WOOD_LIGHT));
        }
    }
}

// 8 ------------------------------------------------------------------------
fn power_color(ratio: f32) -> Color {
    if ratio < 0.40 {
        hex(POWER_GREEN)
    } else if ratio < 0.75 {
        hex(POWER_YELLOW)
    } else {
        hex(POWER_CORAL)
    }
}

fn dotted_polyline(pts: &[Vec2], spacing: f32, color: Color) {
    let mut carry = 0.0;
    let total: f32 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
    let mut travelled = 0.0;
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let len = a.distance(b);
        if len < 1e-3 {
            continue;
        }
        let dir = (b - a) / len;
        let mut s = carry;
        while s <= len {
            let p = a + dir * s;
            let fade = 1.0 - 0.6 * ((travelled + s) / total.max(1.0));
            draw_circle(p.x, p.y, 2.2, with_alpha(color, color.a * fade));
            s += spacing;
        }
        carry = s - len;
        travelled += len;
    }
}

fn layer8_aim_ball(g: &Game, c: &Course) {
    // Fading 10-dot trail.
    let n = g.trail.len();
    for (i, p) in g.trail.iter().enumerate() {
        let k = (i + 1) as f32 / n.max(1) as f32;
        draw_circle(p.x, p.y, 2.0 + 4.0 * k, Color::new(1.0, 1.0, 1.0, 0.45 * k));
    }

    let ball = g.ball.pos;
    let aiming = g.state == GameState::Aiming && g.overlay == Overlay::None;
    if aiming {
        // Previous-shot tick at 25% alpha (direction ray + tick on the power ring).
        if let Some((dir, ratio)) = g.prev_shot {
            let col = Color::new(1.0, 1.0, 1.0, 0.25);
            let ring_r = 26.0;
            let a0 = ball + dir * (BALL_RADIUS + 4.0);
            let a1 = ball + dir * (BALL_RADIUS + 22.0 + 90.0 * ratio);
            draw_line(a0.x, a0.y, a1.x, a1.y, 2.0, col);
            let perp = vec2(-dir.y, dir.x);
            draw_line(a1.x - perp.x * 6.0, a1.y - perp.y * 6.0, a1.x + perp.x * 6.0, a1.y + perp.y * 6.0, 2.0, col);
            let ang = -std::f32::consts::FRAC_PI_2 + ratio * std::f32::consts::TAU;
            let rd = vec2(ang.cos(), ang.sin());
            let p0 = ball + rd * (ring_r - 6.0);
            let p1 = ball + rd * (ring_r + 6.0);
            draw_line(p0.x, p0.y, p1.x, p1.y, 2.5, col);
        }
        if g.dragging {
            let pull = g.drag_start - g.drag_current;
            let dist = pull.length();
            if dist < CANCEL_DEADZONE {
                draw_circle_lines(ball.x, ball.y, 26.0, 2.0, Color::new(1.0, 1.0, 1.0, 0.35));
            } else {
                let dir = pull / dist;
                let clamped = dist.min(MAX_DRAG_DIST);
                let ratio = clamped / MAX_DRAG_DIST;
                let col = power_color(ratio);
                // Pull-back band behind the ball.
                let back = ball - dir * clamped;
                draw_line(ball.x, ball.y, back.x, back.y, 3.0, with_alpha(col, 0.55));
                draw_circle(back.x, back.y, 5.0, with_alpha(col, 0.8));
                draw_circle_lines(back.x, back.y, 5.0, 1.5, with_alpha(WHITE, 0.8));
                // 1-bounce circle-cast preview.
                let speed = ratio * MAX_POWER;
                let length = physics::predicted_distance(speed).min(720.0);
                let path = physics::preview_path(c, g.time, ball, dir, length);
                dotted_polyline(&path, 12.0, Color::new(1.0, 1.0, 1.0, 0.9));
                if path.len() == 3 {
                    let hit = path[1];
                    draw_circle_lines(hit.x, hit.y, BALL_RADIUS, 1.5, Color::new(1.0, 1.0, 1.0, 0.5));
                }
                // Power ring arc.
                let ring_r = 26.0;
                draw_circle_lines(ball.x, ball.y, ring_r, 5.0, Color::new(0.0, 0.0, 0.0, 0.25));
                draw_arc(ball.x, ball.y, 48, ring_r - 2.5, -90.0, 5.0, 360.0 * ratio, col);
            }
        }
    }

    if ball_visible(g) {
        let s = ball_draw_scale(g);
        if s > 0.01 {
            let r = BALL_RADIUS * s;
            draw_circle(ball.x, ball.y, r + 0.8, Color::new(0.1, 0.15, 0.12, 0.35));
            draw_circle(ball.x, ball.y, r, hex(BALL_SHADE));
            draw_circle(ball.x - r * 0.12, ball.y - r * 0.14, r * 0.84, hex(BALL));
            // Dimples hint and specular dot.
            for k in 0..5 {
                let a = k as f32 * 1.256 + 0.4;
                let p = ball + vec2(a.cos(), a.sin()) * r * 0.5;
                draw_circle(p.x, p.y, r * 0.08, Color::new(0.75, 0.8, 0.86, 0.6));
            }
            draw_circle(ball.x - r * 0.38, ball.y - r * 0.42, r * 0.22, Color::new(1.0, 1.0, 1.0, 1.0));
            draw_circle_lines(ball.x - r * 0.38, ball.y - r * 0.42, r * 0.26, 0.8, Color::new(0.85, 0.9, 0.95, 0.7));
        }
    }
}

// 9 ------------------------------------------------------------------------
fn layer9_fx_ui(g: &Game, c: &Course, t: &Text) {
    // Ambient air above the course: string lights, drifting petals, butterflies, birds.
    if let Some(lights) = g.lights.get(g.hole) {
        decor::draw_string_lights(lights, g.time);
    }
    decor::draw_ambient_air(&c.decor, g.time);
    for p in &g.particles {
        let k = (p.life / p.max_life).clamp(0.0, 1.0);
        match p.kind {
            ParticleKind::Confetti => {
                let w = p.size;
                let h = p.size * 0.55 * p.rot.cos().abs().max(0.15);
                draw_rectangle_ex(
                    p.pos.x,
                    p.pos.y,
                    w,
                    h,
                    DrawRectangleParams { offset: vec2(0.5, 0.5), rotation: p.rot, color: with_alpha(p.color, k.min(0.3) / 0.3) },
                );
            }
            ParticleKind::Droplet => draw_circle(p.pos.x, p.pos.y, p.size * (0.5 + 0.5 * k), with_alpha(p.color, k)),
            ParticleKind::Dust => draw_circle(p.pos.x, p.pos.y, p.size * (1.5 - 0.5 * k), with_alpha(p.color, 0.7 * k)),
            ParticleKind::Spark => {
                let tail = p.pos - p.vel.normalize_or_zero() * 6.0 * k;
                draw_line(tail.x, tail.y, p.pos.x, p.pos.y, p.size, with_alpha(p.color, k));
            }
            ParticleKind::Streak => {
                let tail = p.pos - p.vel * 0.06;
                draw_line(tail.x, tail.y, p.pos.x, p.pos.y, p.size, Color::new(1.0, 1.0, 1.0, 0.8 * k));
            }
            ParticleKind::Ring => draw_circle_lines(p.pos.x, p.pos.y, p.size, 2.0, with_alpha(p.color, 0.8 * k)),
        }
    }
    for co in &g.callouts {
        let k = (co.life / co.max_life).clamp(0.0, 1.0);
        let pop = 1.0 + 0.25 * (1.0 - ((1.0 - k) * 12.0).min(1.0));
        let size = 22.0 * pop;
        t.center(&co.text, co.pos.x + 1.5, co.pos.y + 2.0, size, Color::new(0.05, 0.1, 0.08, 0.6 * k));
        t.center(&co.text, co.pos.x, co.pos.y, size, with_alpha(co.color, k));
    }

    match g.state {
        GameState::Title => draw_title(g, t),
        GameState::Summary => draw_summary(g, t),
        _ => {
            draw_hud(g, c, t);
            if g.state == GameState::Holed {
                draw_holed_banner(g, c, t);
            }
        }
    }

    match g.overlay {
        Overlay::Paused => draw_pause(g, t),
        Overlay::CourseSelect => draw_course_select(g, t),
        Overlay::None => {}
    }
}

fn draw_hud(g: &Game, c: &Course, t: &Text) {
    draw_rectangle(0.0, 0.0, LOGICAL_W, 30.0, with_alpha(hex(UI_DARK), 0.82));
    draw_line(0.0, 30.0, LOGICAL_W, 30.0, 2.0, with_alpha(hex(BUMPER_BRASS), 0.8));
    let white = hex(UI_PANEL);
    t.left(&format!("HOLE {}/{}  {}", g.hole + 1, g.courses.len(), c.name), 14.0, 21.0, 18.0, white);
    t.center(
        &format!("PAR {}   STROKES {}", c.par, g.strokes[g.hole]),
        520.0,
        21.0,
        18.0,
        hex(BUMPER_HIGHLIGHT),
    );
    let total = g.total_strokes() as i32;
    let played_par: i32 = g
        .courses
        .iter()
        .enumerate()
        .filter(|(i, _)| g.completed[*i])
        .map(|(_, h)| h.par as i32)
        .sum();
    let done: i32 = g.strokes.iter().enumerate().filter(|(i, _)| g.completed[*i]).map(|(_, s)| *s as i32).sum();
    let vs = done - played_par;
    let vs_txt = if vs > 0 { format!("+{vs}") } else if vs == 0 { "E".to_string() } else { vs.to_string() };
    let sound = if g.audio.muted { "MUTED" } else { "SOUND" };
    t.right(&format!("TOTAL {total} ({vs_txt})   [M] {sound}"), 946.0, 21.0, 18.0, white);
    // Bottom hint strip.
    draw_rectangle(0.0, 578.0, LOGICAL_W, 22.0, with_alpha(hex(UI_DARK), 0.7));
    t.center(
        "Drag anywhere to aim  -  R restart  -  M mute  -  P/Esc pause  -  N next hole",
        480.0,
        592.0,
        14.0,
        Color::new(1.0, 0.97, 0.92, 0.75),
    );
}

fn draw_title(g: &Game, t: &Text) {
    draw_rectangle(0.0, 0.0, LOGICAL_W, LOGICAL_H, Color::new(0.04, 0.12, 0.09, 0.38));
    let bob = (g.time * 1.6).sin() * 4.0;
    t.center_shadow("SUNKEN PUTT", 480.0, 210.0 + bob, 92.0, hex(UI_PANEL));
    t.center(
        &format!("Mediterranean Rooftop Mini Golf  -  {} holes  -  Par {}", g.courses.len(), g.total_par()),
        480.0,
        262.0,
        22.0,
        hex(BUMPER_HIGHLIGHT),
    );
    button(t, layout::title_play(), "PLAY", g.mouse, true);
    button(t, layout::title_courses(), "COURSE SELECT", g.mouse, false);
    let best = match g.save.data.best_total {
        Some(b) => format!("Best round: {b}"),
        None => "Best round: -".to_string(),
    };
    t.center(&best, 480.0, 500.0, 20.0, hex(UI_PANEL));
    t.center(
        "Drag back & release to putt  -  R restart  -  M mute  -  P/Esc pause  -  N skip",
        480.0,
        540.0,
        16.0,
        Color::new(1.0, 0.97, 0.92, 0.8),
    );
}

fn draw_course_select(g: &Game, t: &Text) {
    draw_rectangle(0.0, 0.0, LOGICAL_W, LOGICAL_H, Color::new(0.03, 0.08, 0.06, 0.55));
    panel(Rect::new(110.0, 70.0, 740.0, 460.0));
    t.center("COURSE SELECT", 480.0, 118.0, 34.0, hex(UI_TEXT_DARK));
    for (i, c) in g.courses.iter().enumerate() {
        let r = layout::course_card(i);
        let hover = r.contains(g.mouse);
        let current = g.state != GameState::Title && i == g.hole;
        let face = if hover { hex(0xFFF8EA) } else { hex(0xEAE2D2) };
        rounded_rect(Rect::new(r.x, r.y + 3.0, r.w, r.h), 10.0, hex(WALL_OUTLINE));
        rounded_rect(r, 10.0, face);
        if current {
            draw_rectangle(r.x + 6.0, r.y + 8.0, 4.0, r.h - 16.0, hex(UI_ACCENT));
        }
        t.left(&format!("HOLE {}", i + 1), r.x + 16.0, r.y + 26.0, 20.0, hex(UI_ACCENT));
        draw_minimap(c, vec2(r.x + r.w - 58.0, r.y + 7.0), 0.05);
        t.left(c.name, r.x + 16.0, r.y + 57.0, 18.0, hex(UI_TEXT_DARK));
        let best = g.save.best_for(i).map(|b| b.to_string()).unwrap_or_else(|| "-".to_string());
        t.left(&format!("PAR {}    BEST {}", c.par, best), r.x + 16.0, r.y + 81.0, 17.0, hex(0x5B6660));
    }
    button(t, layout::course_back(), "BACK", g.mouse, false);
}

/// Tiny plan view of a hole for the course-select cards.
fn draw_minimap(c: &Course, at: Vec2, k: f32) {
    draw_rectangle(at.x - 2.0, at.y - 2.0, LOGICAL_W * k + 4.0, LOGICAL_H * k + 4.0, hex(COURTYARD));
    for r in &c.turf {
        draw_rectangle(at.x + r.x * k, at.y + r.y * k, r.w * k, r.h * k, hex(TURF_PRIMARY));
    }
    for w in &c.waters {
        draw_rectangle(at.x + w.x * k, at.y + w.y * k, w.w * k, w.h * k, hex(WATER_SURFACE));
    }
    for w in &c.walls {
        draw_line(at.x + w.a.x * k, at.y + w.a.y * k, at.x + w.b.x * k, at.y + w.b.y * k, 1.0, hex(WALL_TOP));
    }
    for b in &c.blocks {
        let p = b.corners().map(|q| at + q * k);
        quad(p, hex(MARBLE));
    }
    draw_circle(at.x + c.tee.x * k, at.y + c.tee.y * k, 1.8, WHITE);
    draw_circle(at.x + c.cup.x * k, at.y + c.cup.y * k, 2.0, hex(FLAG_PENNANT));
}

fn draw_pause(g: &Game, t: &Text) {
    draw_rectangle(0.0, 0.0, LOGICAL_W, LOGICAL_H, Color::new(0.03, 0.08, 0.06, 0.55));
    panel(Rect::new(320.0, 140.0, 320.0, 340.0));
    t.center("PAUSED", 480.0, 200.0, 36.0, hex(UI_TEXT_DARK));
    button(t, layout::pause_resume(), "RESUME", g.mouse, true);
    button(t, layout::pause_restart(), "RESTART HOLE", g.mouse, false);
    button(t, layout::pause_courses(), "COURSE SELECT", g.mouse, false);
    button(t, layout::pause_menu(), "MAIN MENU", g.mouse, false);
}

fn draw_holed_banner(g: &Game, c: &Course, t: &Text) {
    let k = (g.holed_timer / 0.3).clamp(0.0, 1.0);
    let ease = 1.0 - (1.0 - k).powi(3);
    let strokes = g.strokes[g.hole];
    let label = score_label(strokes, c.par);
    let y = 300.0 - 40.0 * (1.0 - ease);
    draw_rectangle(0.0, y - 90.0, LOGICAL_W, 200.0, Color::new(0.06, 0.12, 0.1, 0.62 * ease));
    draw_line(0.0, y - 90.0, LOGICAL_W, y - 90.0, 3.0, with_alpha(hex(BUMPER_BRASS), ease));
    draw_line(0.0, y + 110.0, LOGICAL_W, y + 110.0, 3.0, with_alpha(hex(BUMPER_BRASS), ease));
    t.center_shadow(&label, 480.0, y - 18.0, 64.0, with_alpha(hex(BUMPER_HIGHLIGHT), ease));
    let mut sub = format!("{} stroke{}  -  Par {}", strokes, if strokes == 1 { "" } else { "s" }, c.par);
    if g.new_best_hole {
        sub.push_str("  -  NEW BEST!");
    }
    t.center(&sub, 480.0, y + 22.0, 22.0, with_alpha(hex(UI_PANEL), ease));
    let label = if g.hole + 1 < g.courses.len() { "NEXT HOLE" } else { "SCORECARD" };
    if ease > 0.5 {
        button(t, layout::next_hole(), label, g.mouse, true);
        t.center("(or click anywhere)", 480.0, 420.0, 15.0, Color::new(1.0, 1.0, 1.0, 0.7 * ease));
    }
}

fn draw_summary(g: &Game, t: &Text) {
    draw_rectangle(0.0, 0.0, LOGICAL_W, LOGICAL_H, Color::new(0.03, 0.08, 0.06, 0.5));
    panel(Rect::new(150.0, 20.0, 660.0, 560.0));
    t.center("SCORECARD", 480.0, 64.0, 38.0, hex(UI_TEXT_DARK));
    let cols = [210.0, 420.0, 560.0, 700.0];
    let head = hex(UI_ACCENT);
    let y0 = 100.0;
    t.left("HOLE", cols[0], y0, 18.0, head);
    t.center("PAR", cols[1], y0, 18.0, head);
    t.center("STROKES", cols[2], y0, 18.0, head);
    t.center("BEST", cols[3], y0, 18.0, head);
    draw_line(190.0, y0 + 8.0, 770.0, y0 + 8.0, 2.0, hex(WALL_OUTLINE));
    let dark = hex(UI_TEXT_DARK);
    for (i, c) in g.courses.iter().enumerate() {
        let y = y0 + 32.0 + i as f32 * 30.0;
        if i % 2 == 0 {
            draw_rectangle(190.0, y - 21.0, 580.0, 30.0, Color::new(0.78, 0.75, 0.66, 0.25));
        }
        t.left(&format!("{}  {}", i + 1, c.name), cols[0], y, 18.0, dark);
        t.center(&c.par.to_string(), cols[1], y, 18.0, dark);
        let s = if g.completed[i] { g.strokes[i].to_string() } else { format!("{} (skip)", g.strokes[i]) };
        let col = if g.completed[i] && g.strokes[i] < c.par {
            hex(0x2E8B57)
        } else if g.completed[i] && g.strokes[i] > c.par {
            hex(0xC0392B)
        } else {
            dark
        };
        t.center(&s, cols[2], y, 18.0, col);
        let b = g.save.best_for(i).map(|b| b.to_string()).unwrap_or_else(|| "-".to_string());
        t.center(&b, cols[3], y, 18.0, dark);
    }
    let yt = y0 + 32.0 + 9.0 * 30.0 + 6.0;
    draw_line(190.0, yt - 22.0, 770.0, yt - 22.0, 2.0, hex(WALL_OUTLINE));
    let total = g.total_strokes();
    let par = g.total_par();
    t.left("TOTAL", cols[0], yt, 20.0, dark);
    t.center(&par.to_string(), cols[1], yt, 20.0, dark);
    t.center(&total.to_string(), cols[2], yt, 20.0, dark);
    let bt = g.save.data.best_total.map(|b| b.to_string()).unwrap_or_else(|| "-".to_string());
    t.center(&bt, cols[3], yt, 20.0, dark);

    let diff = total as i32 - par as i32;
    let vs = if diff > 0 { format!("+{diff}") } else if diff == 0 { "E".to_string() } else { diff.to_string() };
    let complete = g.completed.iter().all(|c| *c);
    let mut line = format!("Total vs Par: {vs}");
    if g.new_best_total {
        line.push_str("   NEW BEST ROUND!");
    }
    if !complete {
        line.push_str("   (holes skipped - not eligible for best)");
    }
    t.center(&line, 480.0, yt + 34.0, 20.0, dark);

    // Medal.
    // Medals are only awarded for complete (non-skipped) rounds.
    let medal = if complete { Medal::from_total(total) } else { Medal::None };
    let mc = vec2(480.0, yt + 72.0);
    if medal != Medal::None {
        draw_circle(mc.x - 120.0, mc.y - 6.0, 18.0, hex(BUMPER_RIM));
        draw_circle(mc.x - 120.0, mc.y - 6.0, 15.0, medal.color());
        draw_circle(mc.x - 124.0, mc.y - 10.0, 5.0, Color::new(1.0, 1.0, 1.0, 0.6));
    }
    t.center(medal.label(), mc.x, mc.y, 28.0, if medal == Medal::None { dark } else { medal.color() });
    t.center(
        &format!("Gold <= {MEDAL_GOLD}   Silver <= {MEDAL_SILVER}   Bronze <= {MEDAL_BRONZE}"),
        480.0,
        mc.y + 22.0,
        15.0,
        hex(0x5B6660),
    );
    button(t, layout::play_again(), "PLAY AGAIN", g.mouse, true);
    button(t, layout::summary_menu(), "MENU", g.mouse, false);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn viewport_maps_mouse_exactly() {
        for (w, h) in [(960.0, 600.0), (1920.0, 1080.0), (800.0, 900.0), (1280.0, 720.0), (333.0, 777.0)] {
            let vp = Viewport::compute(w, h);
            for p in [vec2(0.0, 0.0), vec2(960.0, 600.0), vec2(123.0, 456.0)] {
                let s = vp.world_to_screen(p);
                let back = vp.screen_to_world(s);
                assert!((back - p).length() < 1e-3, "{w}x{h}: {p} -> {back}");
                assert!(s.x >= -1e-3 && s.x <= w + 1e-3 && s.y >= -1e-3 && s.y <= h + 1e-3);
            }
            // Letterbox is centred.
            let tl = vp.world_to_screen(vec2(0.0, 0.0));
            let br = vp.world_to_screen(vec2(LOGICAL_W, LOGICAL_H));
            assert!((tl.x - (w - br.x)).abs() < 1e-3 && (tl.y - (h - br.y)).abs() < 1e-3);
        }
    }

    #[test]
    fn power_bands() {
        assert_eq!(power_color(0.2), hex(POWER_GREEN));
        assert_eq!(power_color(0.5), hex(POWER_YELLOW));
        assert_eq!(power_color(0.9), hex(POWER_CORAL));
    }
}
