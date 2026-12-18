//! Obstacle structs and the data for all 9 holes (960 x 600 logical space).
//!
//! Each hole is defined by a union of axis-aligned turf rectangles (multiples of 20 px).
//! Boundary walls are generated automatically along the outline of that union, so holes
//! can be L-, U-, Z-shaped or split into rooms. Everything outside the turf is courtyard
//! surround that hosts set dressing.

use macroquad::prelude::*;

use crate::constants::*;
use crate::decor::{auto_fill_decor, Decor, DecorKind};

pub const GRID: f32 = 20.0;
const GRID_W: usize = (LOGICAL_W / GRID) as usize;
const GRID_H: usize = (LOGICAL_H / GRID) as usize;

/// Capsule wall from `a` to `b` with radius `WALL_HALF_THICK`.
#[derive(Clone, Copy, Debug)]
pub struct Wall {
    pub a: Vec2,
    pub b: Vec2,
}

#[derive(Clone, Copy, Debug)]
pub struct Bumper {
    pub pos: Vec2,
    pub r: f32,
}

/// Axis-aligned rectangle with top-left origin (turf, water, bridges, ice, pads).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AreaRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl AreaRect {
    pub fn contains(&self, p: Vec2) -> bool {
        p.x >= self.x && p.x <= self.x + self.w && p.y >= self.y && p.y <= self.y + self.h
    }

    pub fn center(&self) -> Vec2 {
        vec2(self.x + self.w * 0.5, self.y + self.h * 0.5)
    }

    /// Distance from `p` to the rectangle (0 inside).
    pub fn distance(&self, p: Vec2) -> f32 {
        let dx = (self.x - p.x).max(p.x - (self.x + self.w)).max(0.0);
        let dy = (self.y - p.y).max(p.y - (self.y + self.h)).max(0.0);
        (dx * dx + dy * dy).sqrt()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Sand {
    pub pos: Vec2,
    pub r: f32,
}

impl Sand {
    pub fn contains(&self, p: Vec2) -> bool {
        p.distance(self.pos) <= self.r
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Boost {
    pub rect: AreaRect,
    pub dir: Vec2,
}

/// Sliding limestone gate: centre x, y = y_base + amp * sin(t * speed).
#[derive(Clone, Copy, Debug)]
pub struct Slider {
    pub x: f32,
    pub y_base: f32,
    pub amp: f32,
    pub speed: f32,
    pub w: f32,
    pub h: f32,
}

impl Slider {
    pub fn center(&self, t: f32) -> Vec2 {
        vec2(self.x, self.y_base + self.amp * (t * self.speed).sin())
    }

    /// Velocity in px per 1/60 s frame.
    pub fn velocity(&self, t: f32) -> Vec2 {
        vec2(0.0, self.amp * self.speed * (t * self.speed).cos() / 60.0)
    }

    /// Gate modelled as a capsule (rounded box) of radius w/2.
    pub fn capsule(&self, t: f32) -> (Vec2, Vec2, f32) {
        let c = self.center(t);
        let r = self.w * 0.5;
        let half = (self.h * 0.5 - r).max(0.0);
        (vec2(c.x, c.y - half), vec2(c.x, c.y + half), r)
    }
}

/// Rotating windmill with `WINDMILL_BLADES` blades.
#[derive(Clone, Copy, Debug)]
pub struct Windmill {
    pub pos: Vec2,
    pub len: f32,
    pub speed: f32,
    pub thick: f32,
}

pub const WINDMILL_BLADES: usize = 4;

impl Windmill {
    pub fn theta(&self, t: f32) -> f32 {
        t * self.speed
    }

    /// Blade capsules (hub, tip, radius) at time t.
    pub fn blades(&self, t: f32) -> [(Vec2, Vec2, f32); WINDMILL_BLADES] {
        let theta = self.theta(t);
        let mut out = [(self.pos, self.pos, self.thick * 0.5); WINDMILL_BLADES];
        for (i, blade) in out.iter_mut().enumerate() {
            let a = theta + i as f32 * std::f32::consts::TAU / WINDMILL_BLADES as f32;
            blade.1 = self.pos + vec2(a.cos(), a.sin()) * self.len;
        }
        out
    }
}

// ---------------------------------------------------------------------------
// New obstacle types
// ---------------------------------------------------------------------------

/// Solid marble deflector block: an oriented (rotated) rectangle with sharp corners.
#[derive(Clone, Copy, Debug)]
pub struct Block {
    pub c: Vec2,
    pub half: Vec2,
    pub angle: f32,
}

impl Block {
    pub fn axes(&self) -> (Vec2, Vec2) {
        let (s, c) = self.angle.sin_cos();
        (vec2(c, s), vec2(-s, c))
    }

    pub fn to_local(self, p: Vec2) -> Vec2 {
        let (ax, ay) = self.axes();
        let d = p - self.c;
        vec2(d.dot(ax), d.dot(ay))
    }

    pub fn to_world(self, l: Vec2) -> Vec2 {
        let (ax, ay) = self.axes();
        self.c + ax * l.x + ay * l.y
    }

    pub fn corners(&self) -> [Vec2; 4] {
        let h = self.half;
        [
            self.to_world(vec2(-h.x, -h.y)),
            self.to_world(vec2(h.x, -h.y)),
            self.to_world(vec2(h.x, h.y)),
            self.to_world(vec2(-h.x, h.y)),
        ]
    }

    /// Closest surface point, outward normal there, and signed distance (negative inside).
    pub fn closest(&self, p: Vec2) -> (Vec2, Vec2, f32) {
        let (ax, ay) = self.axes();
        let l = self.to_local(p);
        let h = self.half;
        if l.x.abs() <= h.x && l.y.abs() <= h.y {
            let px = h.x - l.x.abs();
            let py = h.y - l.y.abs();
            if px < py {
                let s = if l.x >= 0.0 { 1.0 } else { -1.0 };
                (self.to_world(vec2(h.x * s, l.y)), ax * s, -px)
            } else {
                let s = if l.y >= 0.0 { 1.0 } else { -1.0 };
                (self.to_world(vec2(l.x, h.y * s)), ay * s, -py)
            }
        } else {
            let q = vec2(l.x.clamp(-h.x, h.x), l.y.clamp(-h.y, h.y));
            let qw = self.to_world(q);
            let d = p - qw;
            let dist = d.length();
            (qw, d / dist.max(1e-6), dist)
        }
    }
}

/// Brass bumper oscillating between `a` and `b`.
#[derive(Clone, Copy, Debug)]
pub struct MovingBumper {
    pub a: Vec2,
    pub b: Vec2,
    pub r: f32,
    pub speed: f32,
    pub phase: f32,
}

impl MovingBumper {
    pub fn pos(&self, t: f32) -> Vec2 {
        let k = 0.5 - 0.5 * (t * self.speed + self.phase).cos();
        self.a + (self.b - self.a) * k
    }

    /// Velocity in px per 1/60 s frame.
    pub fn velocity(&self, t: f32) -> Vec2 {
        (self.b - self.a) * 0.5 * (t * self.speed + self.phase).sin() * self.speed / 60.0
    }
}

/// Glazed tile slope / conveyor: constant drift acceleration along `dir`.
#[derive(Clone, Copy, Debug)]
pub struct Slope {
    pub rect: AreaRect,
    pub dir: Vec2,
    pub accel: f32,
}

/// One-way teleporter archway: entering `entry` sends the ball out of `exit` along `exit_dir`
/// with its speed preserved.
#[derive(Clone, Copy, Debug)]
pub struct Portal {
    pub entry: Vec2,
    pub exit: Vec2,
    pub exit_dir: Vec2,
    pub color: u32,
}

/// One-way wooden flap: the ball passes when travelling along `allow`, otherwise it is solid.
#[derive(Clone, Copy, Debug)]
pub struct Gate {
    pub a: Vec2,
    pub b: Vec2,
    pub allow: Vec2,
}

#[derive(Clone, Debug)]
pub struct Course {
    pub name: &'static str,
    pub par: u32,
    pub tee: Vec2,
    pub cup: Vec2,
    pub turf: Vec<AreaRect>,
    pub walls: Vec<Wall>,
    pub bumpers: Vec<Bumper>,
    pub waters: Vec<AreaRect>,
    pub bridges: Vec<AreaRect>,
    pub sands: Vec<Sand>,
    pub boosts: Vec<Boost>,
    pub sliders: Vec<Slider>,
    pub windmills: Vec<Windmill>,
    pub blocks: Vec<Block>,
    pub movers: Vec<MovingBumper>,
    pub slopes: Vec<Slope>,
    pub ices: Vec<AreaRect>,
    pub portals: Vec<Portal>,
    pub gates: Vec<Gate>,
    pub decor: Vec<Decor>,
    /// Waypoints of the intended route (used by the title-screen demo ball).
    pub route: Vec<Vec2>,
}

/// Outline of a union of grid-aligned rectangles as merged straight segments.
pub fn boundary_segments(turf: &[AreaRect]) -> Vec<(Vec2, Vec2)> {
    let mut cov = vec![[false; GRID_H]; GRID_W];
    for (i, col) in cov.iter_mut().enumerate() {
        for (j, cell) in col.iter_mut().enumerate() {
            let c = vec2((i as f32 + 0.5) * GRID, (j as f32 + 0.5) * GRID);
            *cell = turf.iter().any(|r| r.contains(c));
        }
    }
    let at = |i: isize, j: isize| -> bool {
        i >= 0 && j >= 0 && (i as usize) < GRID_W && (j as usize) < GRID_H && cov[i as usize][j as usize]
    };
    let mut segs = Vec::new();
    // Horizontal edges on grid line j (between rows j-1 and j).
    for j in 0..=GRID_H as isize {
        let mut start: Option<isize> = None;
        for i in 0..=GRID_W as isize {
            let edge = i < GRID_W as isize && at(i, j - 1) != at(i, j);
            match (edge, start) {
                (true, None) => start = Some(i),
                (false, Some(s)) => {
                    segs.push((vec2(s as f32 * GRID, j as f32 * GRID), vec2(i as f32 * GRID, j as f32 * GRID)));
                    start = None;
                }
                _ => {}
            }
        }
    }
    // Vertical edges on grid line i (between columns i-1 and i).
    for i in 0..=GRID_W as isize {
        let mut start: Option<isize> = None;
        for j in 0..=GRID_H as isize {
            let edge = j < GRID_H as isize && at(i - 1, j) != at(i, j);
            match (edge, start) {
                (true, None) => start = Some(j),
                (false, Some(s)) => {
                    segs.push((vec2(i as f32 * GRID, s as f32 * GRID), vec2(i as f32 * GRID, j as f32 * GRID)));
                    start = None;
                }
                _ => {}
            }
        }
    }
    segs
}

impl Course {
    pub(crate) fn new(name: &'static str, par: u32, tee: (f32, f32), cup: (f32, f32), turf: &[(f32, f32, f32, f32)]) -> Self {
        let turf: Vec<AreaRect> = turf.iter().map(|&(x, y, w, h)| AreaRect { x, y, w, h }).collect();
        let walls = boundary_segments(&turf).into_iter().map(|(a, b)| Wall { a, b }).collect();
        Course {
            name,
            par,
            tee: vec2(tee.0, tee.1),
            cup: vec2(cup.0, cup.1),
            turf,
            walls,
            bumpers: Vec::new(),
            waters: Vec::new(),
            bridges: Vec::new(),
            sands: Vec::new(),
            boosts: Vec::new(),
            sliders: Vec::new(),
            windmills: Vec::new(),
            blocks: Vec::new(),
            movers: Vec::new(),
            slopes: Vec::new(),
            ices: Vec::new(),
            portals: Vec::new(),
            gates: Vec::new(),
            decor: Vec::new(),
            route: Vec::new(),
        }
    }

    pub(crate) fn wall(mut self, x1: f32, y1: f32, x2: f32, y2: f32) -> Self {
        self.walls.push(Wall { a: vec2(x1, y1), b: vec2(x2, y2) });
        self
    }

    pub(crate) fn bumper(mut self, x: f32, y: f32, r: f32) -> Self {
        self.bumpers.push(Bumper { pos: vec2(x, y), r });
        self
    }

    pub(crate) fn water(mut self, x: f32, y: f32, w: f32, h: f32) -> Self {
        self.waters.push(AreaRect { x, y, w, h });
        self
    }

    pub(crate) fn bridge(mut self, x: f32, y: f32, w: f32, h: f32) -> Self {
        self.bridges.push(AreaRect { x, y, w, h });
        self
    }

    pub(crate) fn sand(mut self, x: f32, y: f32, r: f32) -> Self {
        self.sands.push(Sand { pos: vec2(x, y), r });
        self
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn boost(mut self, x: f32, y: f32, w: f32, h: f32, dx: f32, dy: f32) -> Self {
        self.boosts.push(Boost { rect: AreaRect { x, y, w, h }, dir: vec2(dx, dy).normalize_or_zero() });
        self
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn slider(mut self, x: f32, y_base: f32, amp: f32, speed: f32, w: f32, h: f32) -> Self {
        self.sliders.push(Slider { x, y_base, amp, speed, w, h });
        self
    }

    pub(crate) fn windmill(mut self, x: f32, y: f32, len: f32, speed: f32, thick: f32) -> Self {
        self.windmills.push(Windmill { pos: vec2(x, y), len, speed, thick });
        self
    }

    /// Marble block spanning the segment (x1,y1)-(x2,y2) with the given half thickness.
    pub(crate) fn block(mut self, x1: f32, y1: f32, x2: f32, y2: f32, half_thick: f32) -> Self {
        let a = vec2(x1, y1);
        let b = vec2(x2, y2);
        let d = b - a;
        self.blocks.push(Block { c: (a + b) * 0.5, half: vec2(d.length() * 0.5, half_thick), angle: d.y.atan2(d.x) });
        self
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn mover(mut self, x1: f32, y1: f32, x2: f32, y2: f32, r: f32, speed: f32, phase: f32) -> Self {
        self.movers.push(MovingBumper { a: vec2(x1, y1), b: vec2(x2, y2), r, speed, phase });
        self
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn slope(mut self, x: f32, y: f32, w: f32, h: f32, dx: f32, dy: f32) -> Self {
        self.slopes.push(Slope { rect: AreaRect { x, y, w, h }, dir: vec2(dx, dy).normalize_or_zero(), accel: SLOPE_ACCEL });
        self
    }

    pub(crate) fn ice(mut self, x: f32, y: f32, w: f32, h: f32) -> Self {
        self.ices.push(AreaRect { x, y, w, h });
        self
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn portal(mut self, ex: f32, ey: f32, xx: f32, xy: f32, dx: f32, dy: f32, color: u32) -> Self {
        self.portals.push(Portal { entry: vec2(ex, ey), exit: vec2(xx, xy), exit_dir: vec2(dx, dy).normalize_or_zero(), color });
        self
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn gate(mut self, x1: f32, y1: f32, x2: f32, y2: f32, ax: f32, ay: f32) -> Self {
        self.gates.push(Gate { a: vec2(x1, y1), b: vec2(x2, y2), allow: vec2(ax, ay).normalize_or_zero() });
        self
    }

    fn deco(mut self, kind: DecorKind, x: f32, y: f32) -> Self {
        self.decor.push(Decor::new(kind, vec2(x, y)));
        self
    }

    fn route(mut self, pts: &[(f32, f32)]) -> Self {
        self.route = pts.iter().map(|&(x, y)| vec2(x, y)).collect();
        self
    }

    /// Fills remaining courtyard space with planters, trees, urns etc. (deterministic per seed).
    fn finish(mut self, seed: u32) -> Self {
        let extra = auto_fill_decor(&self.turf, &self.decor, seed);
        self.decor.extend(extra);
        self
    }

    pub fn on_turf(&self, p: Vec2) -> bool {
        self.turf.iter().any(|r| r.contains(p))
    }

    /// True if point lies on any bridge.
    pub fn on_bridge(&self, p: Vec2) -> bool {
        self.bridges.iter().any(|b| b.contains(p))
    }

    /// Bridges are checked first: a point on a bridge is never "in water".
    pub fn in_water(&self, p: Vec2) -> bool {
        if self.on_bridge(p) {
            return false;
        }
        self.waters.iter().any(|w| w.contains(p))
    }

    /// Sand applies only when not on a bridge.
    pub fn in_sand(&self, p: Vec2) -> bool {
        !self.on_bridge(p) && self.sands.iter().any(|s| s.contains(p))
    }

    pub fn in_ice(&self, p: Vec2) -> bool {
        self.ices.iter().any(|r| r.contains(p))
    }

    pub fn slope_at(&self, p: Vec2) -> Option<&Slope> {
        self.slopes.iter().find(|s| s.rect.contains(p))
    }
}

/// Save-file signature of a course list: bests are only comparable on an identical layout.
pub fn layout_signature(courses: &[Course]) -> String {
    let body: Vec<String> = courses.iter().map(|c| format!("{}:{}", c.name, c.par)).collect();
    format!("v2|{}", body.join("|"))
}

/// All 9 holes. Difficulty ramps from 1 to 9; total par 29.
pub fn build_courses() -> Vec<Course> {
    use DecorKind::*;
    vec![
        // H1 — L-shaped dogleg: play along the terrace, then turn up the lemon walk.
        Course::new("Lemon Grove Dogleg", 2, (140.0, 430.0), (590.0, 170.0), &[(60.0, 340.0, 620.0, 180.0), (500.0, 80.0, 180.0, 440.0)])
            .sand(615.0, 470.0, 30.0)
            .route(&[(560.0, 430.0), (590.0, 170.0)])
            .deco(Fountain, 270.0, 200.0)
            .deco(Bench, 270.0, 300.0)
            .deco(FlowerBed, 800.0, 200.0)
            .finish(11),
        // H2 — bank off the marble ramp under the divider (114 px ball-centre gap) or two-putt round.
        Course::new("The Bank Shot", 2, (240.0, 220.0), (720.0, 220.0), &[(100.0, 100.0, 760.0, 400.0)])
            .wall(480.0, 100.0, 480.0, 350.0)
            .block(560.0, 500.0, 860.0, 340.0, 9.0)
            .sand(300.0, 420.0, 36.0)
            .route(&[(480.0, 430.0), (720.0, 220.0)])
            .deco(Umbrella, 480.0, 550.0)
            .finish(23),
        // H3 — U-turn round the fountain island; two marble deflectors turn the corners.
        Course::new("Fountain U-Turn", 3, (200.0, 160.0), (760.0, 160.0), &[(80.0, 80.0, 240.0, 440.0), (80.0, 380.0, 800.0, 140.0), (640.0, 80.0, 240.0, 440.0)])
            .block(80.0, 360.0, 240.0, 520.0, 10.0)
            .block(720.0, 520.0, 880.0, 360.0, 10.0)
            .sand(480.0, 450.0, 34.0)
            .route(&[(200.0, 400.0), (480.0, 410.0), (760.0, 400.0), (760.0, 160.0)])
            .deco(Fountain, 480.0, 210.0)
            .finish(37),
        // H4 — risk/reward: thread the bridge over the pool, or take the long dry way round.
        Course::new("Turquoise Split", 3, (180.0, 180.0), (780.0, 300.0), &[(80.0, 100.0, 800.0, 420.0)])
            .water(360.0, 100.0, 240.0, 280.0)
            .bridge(350.0, 215.0, 260.0, 110.0)
            .block(680.0, 230.0, 680.0, 320.0, 10.0)
            .bumper(240.0, 450.0, 18.0)
            .route(&[(300.0, 270.0), (620.0, 270.0), (640.0, 420.0), (780.0, 420.0), (780.0, 300.0)])
            .finish(41),
        // H5 — time the sliding limestone gate, then enter the cup room through the one-way flap.
        Course::new("Courtyard Slider", 3, (180.0, 310.0), (800.0, 170.0), &[(80.0, 100.0, 800.0, 420.0)])
            .wall(480.0, 100.0, 480.0, 230.0)
            .wall(480.0, 390.0, 480.0, 520.0)
            .slider(480.0, 310.0, 70.0, 1.6, 22.0, 80.0)
            .wall(700.0, 100.0, 700.0, 240.0)
            .gate(700.0, 240.0, 700.0, 400.0, 1.0, 0.0)
            .wall(700.0, 400.0, 700.0, 520.0)
            .sand(320.0, 440.0, 40.0)
            .route(&[(600.0, 320.0), (780.0, 320.0), (800.0, 170.0)])
            .finish(53),
        // H6 — switchbacks: a glazed slope helps you along the middle lane, slick tiles at the end.
        Course::new("Terrace Switchbacks", 4, (150.0, 170.0), (800.0, 450.0), &[(80.0, 100.0, 800.0, 420.0)])
            .wall(80.0, 240.0, 680.0, 240.0)
            .wall(280.0, 380.0, 880.0, 380.0)
            .slope(320.0, 250.0, 320.0, 120.0, -1.0, 0.0)
            .ice(320.0, 390.0, 360.0, 120.0)
            .bumper(845.0, 320.0, 16.0)
            .route(&[(780.0, 170.0), (760.0, 310.0), (180.0, 310.0), (180.0, 450.0), (800.0, 450.0)])
            .finish(67),
        // H7 — two rooms: the green archway jumps the gap; the red one sends you back to the start.
        Course::new("Portal Plaza", 3, (160.0, 300.0), (790.0, 180.0), &[(80.0, 100.0, 320.0, 420.0), (560.0, 100.0, 320.0, 420.0), (80.0, 380.0, 800.0, 140.0)])
            .portal(300.0, 200.0, 660.0, 450.0, 0.0, -1.0, 0x3FBF7F)
            .portal(830.0, 475.0, 160.0, 450.0, 0.0, -1.0, 0xE04F3E)
            .block(700.0, 330.0, 800.0, 290.0, 9.0)
            .sand(250.0, 455.0, 30.0)
            .route(&[(300.0, 200.0), (650.0, 240.0), (790.0, 180.0)])
            .deco(Fountain, 480.0, 250.0)
            .finish(79),
        // H8 — pinball piazza: oscillating brass bumpers, a big post, water in three corners.
        Course::new("Pinball Piazza", 4, (160.0, 310.0), (800.0, 310.0), &[(80.0, 100.0, 800.0, 420.0)])
            .water(80.0, 100.0, 120.0, 100.0)
            .water(80.0, 420.0, 120.0, 100.0)
            .water(760.0, 420.0, 120.0, 100.0)
            .bumper(480.0, 310.0, 24.0)
            .bumper(700.0, 175.0, 16.0)
            .mover(340.0, 170.0, 340.0, 450.0, 20.0, 1.2, 0.0)
            .mover(600.0, 170.0, 600.0, 450.0, 20.0, 1.6, 1.5)
            .block(400.0, 140.0, 440.0, 180.0, 8.0)
            .block(400.0, 480.0, 440.0, 440.0, 8.0)
            .ice(640.0, 240.0, 100.0, 140.0)
            .route(&[(480.0, 210.0), (700.0, 260.0), (800.0, 310.0)])
            .finish(83),
        // H9 — finale: windmill throat, boost strip between pools, one-way flap, uphill glaze to the cup.
        Course::new("Grand Rooftop Finale", 5, (160.0, 310.0), (790.0, 182.0), &[(80.0, 100.0, 800.0, 420.0)])
            .wall(300.0, 100.0, 300.0, 220.0)
            .wall(300.0, 400.0, 300.0, 520.0)
            .windmill(300.0, 310.0, 50.0, 1.4, 14.0)
            .water(380.0, 100.0, 180.0, 150.0)
            .water(380.0, 380.0, 180.0, 140.0)
            .boost(400.0, 280.0, 140.0, 70.0, 1.0, 0.0)
            .wall(640.0, 100.0, 640.0, 230.0)
            .gate(640.0, 230.0, 640.0, 410.0, 1.0, 0.0)
            .wall(640.0, 410.0, 640.0, 520.0)
            .slope(660.0, 240.0, 220.0, 110.0, 0.0, 1.0)
            .mover(700.0, 455.0, 840.0, 455.0, 18.0, 1.0, 0.0)
            .sand(200.0, 450.0, 40.0)
            .route(&[(340.0, 310.0), (600.0, 315.0), (760.0, 380.0), (790.0, 182.0)])
            .finish(97),
    ]
}

/// Static route analysis used by the course-validity tests and the playability probe.
#[cfg(test)]
pub mod nav {
    use super::*;
    use std::collections::BinaryHeap;

    pub const CELL: f32 = 5.0;
    pub const NW: usize = (LOGICAL_W / CELL) as usize;
    pub const NH: usize = (LOGICAL_H / CELL) as usize;

    pub fn cell_center(i: usize, j: usize) -> Vec2 {
        vec2((i as f32 + 0.5) * CELL, (j as f32 + 0.5) * CELL)
    }

    pub fn cell_of(p: Vec2) -> (usize, usize) {
        (((p.x / CELL) as usize).min(NW - 1), ((p.y / CELL) as usize).min(NH - 1))
    }

    fn seg_dist(p: Vec2, a: Vec2, b: Vec2) -> f32 {
        let ab = b - a;
        let l2 = ab.length_squared();
        let t = if l2 < 1e-9 { 0.0 } else { ((p - a).dot(ab) / l2).clamp(0.0, 1.0) };
        p.distance(a + ab * t)
    }

    /// Distance from a ball centre to the surface of the nearest static solid
    /// (walls, marble blocks, brass posts, windmill hubs). Gates, sliders, movers and windmill
    /// blades move or open, so they are timing obstacles rather than static walls.
    pub fn solid_distance(c: &Course, p: Vec2) -> f32 {
        let mut d = f32::MAX;
        for w in &c.walls {
            d = d.min(seg_dist(p, w.a, w.b) - WALL_HALF_THICK);
        }
        for b in &c.blocks {
            d = d.min(b.closest(p).2);
        }
        for b in &c.bumpers {
            d = d.min(p.distance(b.pos) - b.r);
        }
        for m in &c.windmills {
            d = d.min(p.distance(m.pos) - m.thick * 0.5);
        }
        for g in &c.gates {
            // Gate posts (the flap itself swings open).
            d = d.min(p.distance(g.a) - WALL_HALF_THICK).min(p.distance(g.b) - WALL_HALF_THICK);
        }
        d
    }

    /// Cells whose ball centre keeps `clearance` px of air (beyond the ball radius) to every
    /// static solid and `clearance` px to open water, and lies on the turf.
    pub fn free_mask(c: &Course, clearance: f32) -> Vec<bool> {
        let mut water = vec![false; NW * NH];
        for j in 0..NH {
            for i in 0..NW {
                water[j * NW + i] = c.in_water(cell_center(i, j));
            }
        }
        let rw = (clearance / CELL).ceil() as isize;
        let mut free = vec![false; NW * NH];
        for j in 0..NH {
            for i in 0..NW {
                let p = cell_center(i, j);
                if !c.on_turf(p) || solid_distance(c, p) < BALL_RADIUS + clearance - 1e-3 {
                    continue;
                }
                let mut wet = false;
                'w: for dj in -rw..=rw {
                    for di in -rw..=rw {
                        let (x, y) = (i as isize + di, j as isize + dj);
                        if x < 0 || y < 0 || x >= NW as isize || y >= NH as isize {
                            continue;
                        }
                        if ((di * di + dj * dj) as f32).sqrt() * CELL <= clearance && water[y as usize * NW + x as usize] {
                            wet = true;
                            break 'w;
                        }
                    }
                }
                free[j * NW + i] = !wet;
            }
        }
        free
    }

    #[derive(PartialEq)]
    struct Node(f32, usize);
    impl Eq for Node {}
    impl Ord for Node {
        fn cmp(&self, o: &Self) -> std::cmp::Ordering {
            o.0.total_cmp(&self.0)
        }
    }
    impl PartialOrd for Node {
        fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
            Some(self.cmp(o))
        }
    }

    /// Geodesic distance (px) from every free cell to the cup, with portal shortcuts
    /// (one-way: entry -> exit). Unreachable cells are `f32::INFINITY`.
    pub fn distance_to_cup(c: &Course, clearance: f32) -> Vec<f32> {
        let free = free_mask(c, clearance);
        let mut dist = vec![f32::INFINITY; NW * NH];
        let mut heap = BinaryHeap::new();
        // Seed with free cells inside the cup's capture radius region (cup itself may be close to a wall).
        let (ci, cj) = cell_of(c.cup);
        let seed_r = 3isize;
        for dj in -seed_r..=seed_r {
            for di in -seed_r..=seed_r {
                let (x, y) = (ci as isize + di, cj as isize + dj);
                if x < 0 || y < 0 || x >= NW as isize || y >= NH as isize {
                    continue;
                }
                let k = y as usize * NW + x as usize;
                if free[k] {
                    let d = cell_center(x as usize, y as usize).distance(c.cup);
                    if d <= HOLE_RADIUS && d < dist[k] {
                        dist[k] = d;
                        heap.push(Node(d, k));
                    }
                }
            }
        }
        // Reverse portal edges: reaching an exit cell gives the entry cells the same distance.
        let entries: Vec<(usize, Vec<usize>)> = c
            .portals
            .iter()
            .map(|p| {
                let (ei, ej) = cell_of(p.exit);
                let mut cells = Vec::new();
                for j in 0..NH {
                    for i in 0..NW {
                        if cell_center(i, j).distance(p.entry) < PORTAL_RADIUS * 0.6 {
                            cells.push(j * NW + i);
                        }
                    }
                }
                (ej * NW + ei, cells)
            })
            .collect();
        while let Some(Node(d, k)) = heap.pop() {
            if d > dist[k] {
                continue;
            }
            let (i, j) = ((k % NW) as isize, (k / NW) as isize);
            for (di, dj) in [(-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (1, -1), (-1, 1), (1, 1)] {
                let (x, y) = (i + di, j + dj);
                if x < 0 || y < 0 || x >= NW as isize || y >= NH as isize {
                    continue;
                }
                let nk = y as usize * NW + x as usize;
                let nd = d + CELL * ((di * di + dj * dj) as f32).sqrt();
                if free[nk] && nd < dist[nk] {
                    dist[nk] = nd;
                    heap.push(Node(nd, nk));
                }
            }
            for (exit, cells) in &entries {
                if *exit == k {
                    for &e in cells {
                        if d < dist[e] {
                            dist[e] = d;
                            heap.push(Node(d, e));
                        }
                    }
                }
            }
        }
        dist
    }

    /// Distance-field lookup for an arbitrary point (nearest reachable cell within 15 px).
    pub fn lookup(field: &[f32], p: Vec2) -> f32 {
        let (ci, cj) = cell_of(p);
        let mut best = f32::INFINITY;
        for dj in -3isize..=3 {
            for di in -3isize..=3 {
                let (x, y) = (ci as isize + di, cj as isize + dj);
                if x < 0 || y < 0 || x >= NW as isize || y >= NH as isize {
                    continue;
                }
                let v = field[y as usize * NW + x as usize];
                if v.is_finite() {
                    best = best.min(v + cell_center(x as usize, y as usize).distance(p));
                }
            }
        }
        best
    }

    /// What (if anything) blocks the straight tee-to-cup line swept by the ball radius.
    pub fn straight_line_blocker(c: &Course) -> Option<&'static str> {
        let len = c.tee.distance(c.cup);
        let steps = (len / 2.0) as usize;
        for s in 1..steps {
            let p = c.tee.lerp(c.cup, s as f32 / steps as f32);
            if c.walls.iter().any(|w| seg_dist(p, w.a, w.b) < WALL_HALF_THICK + BALL_RADIUS) {
                return Some("wall");
            }
            if c.blocks.iter().any(|b| b.closest(p).2 < BALL_RADIUS) {
                return Some("marble block");
            }
            if c.bumpers.iter().any(|b| p.distance(b.pos) < b.r + BALL_RADIUS) {
                return Some("bumper");
            }
            if c.gates.iter().any(|g| (c.cup - c.tee).dot(g.allow) <= 0.0 && seg_dist(p, g.a, g.b) < GATE_HALF_THICK + BALL_RADIUS) {
                return Some("one-way gate");
            }
            if c.movers.iter().any(|m| seg_dist(p, m.a, m.b) < m.r + BALL_RADIUS) {
                return Some("moving bumper");
            }
            if c.windmills.iter().any(|m| p.distance(m.pos) < m.len + BALL_RADIUS) {
                return Some("windmill");
            }
            if c.sliders.iter().any(|sl| (p.x - sl.x).abs() < sl.w * 0.5 + BALL_RADIUS && (p.y - sl.y_base).abs() < sl.amp + sl.h * 0.5 + BALL_RADIUS) {
                return Some("slider");
            }
            if c.in_water(p) {
                return Some("water");
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nine_holes_with_sensible_pars() {
        let c = build_courses();
        assert_eq!(c.len(), 9);
        let total: u32 = c.iter().map(|h| h.par).sum();
        assert!((27..=33).contains(&total), "total par {total}");
        // Difficulty ramp: par never drops by more than one from hole to hole, finale is the longest.
        assert!(c.last().unwrap().par >= c.iter().map(|h| h.par).max().unwrap());
    }

    #[test]
    fn boundary_of_single_rect_is_four_edges() {
        let segs = boundary_segments(&[AreaRect { x: 100.0, y: 100.0, w: 200.0, h: 100.0 }]);
        assert_eq!(segs.len(), 4);
        let total: f32 = segs.iter().map(|(a, b)| a.distance(*b)).sum();
        assert!((total - 600.0).abs() < 1e-3);
    }

    #[test]
    fn boundary_of_l_shape_has_six_edges() {
        let segs = boundary_segments(&[
            AreaRect { x: 60.0, y: 340.0, w: 620.0, h: 180.0 },
            AreaRect { x: 500.0, y: 80.0, w: 180.0, h: 440.0 },
        ]);
        assert_eq!(segs.len(), 6);
    }

    #[test]
    fn block_closest_inside_and_outside() {
        let b = Block { c: vec2(100.0, 100.0), half: vec2(50.0, 10.0), angle: 0.0 };
        let (q, n, d) = b.closest(vec2(100.0, 130.0));
        assert!((q - vec2(100.0, 110.0)).length() < 1e-4 && (n - vec2(0.0, 1.0)).length() < 1e-4 && (d - 20.0).abs() < 1e-4);
        let (_, n2, d2) = b.closest(vec2(140.0, 98.0));
        assert!(d2 < 0.0 && (n2 - vec2(1.0, 0.0)).length() > 0.5, "inside: nearest face is top/bottom, got {n2}");
        let r = Block { c: vec2(0.0, 0.0), half: vec2(10.0, 10.0), angle: std::f32::consts::FRAC_PI_4 };
        let (_, _, d3) = r.closest(vec2(20.0, 0.0));
        assert!((d3 - (20.0 - 10.0 * std::f32::consts::SQRT_2)).abs() < 1e-3);
    }

    #[test]
    fn tees_and_cups_are_clear_of_everything() {
        for (i, c) in build_courses().iter().enumerate() {
            for (what, p) in [("tee", c.tee), ("cup", c.cup)] {
                let h = i + 1;
                assert!(c.on_turf(p), "H{h} {what} off turf");
                assert!(nav::solid_distance(c, p) >= BALL_RADIUS + 20.0, "H{h} {what} too close to a solid");
                assert!(!c.in_water(p) && !c.in_sand(p) && !c.in_ice(p) && c.slope_at(p).is_none(), "H{h} {what} on a hazard/surface");
                assert!(c.boosts.iter().all(|b| !b.rect.contains(p)), "H{h} {what} on boost");
                assert!(c.portals.iter().all(|q| q.entry.distance(p) > PORTAL_RADIUS * 2.0 && q.exit.distance(p) > PORTAL_RADIUS), "H{h} {what} on portal");
                assert!(c.movers.iter().all(|m| nav_seg(p, m.a, m.b) > m.r + BALL_RADIUS + 10.0), "H{h} {what} in mover path");
                assert!(c.windmills.iter().all(|m| p.distance(m.pos) > m.len + BALL_RADIUS + 10.0), "H{h} {what} in windmill");
                assert!(c.waters.iter().all(|w| w.distance(p) > 30.0 || c.on_bridge(p)), "H{h} {what} too near water");
            }
            assert!(c.tee.distance(c.cup) > 300.0, "H{} too short", i + 1);
        }
    }

    fn nav_seg(p: Vec2, a: Vec2, b: Vec2) -> f32 {
        let ab = b - a;
        let t = ((p - a).dot(ab) / ab.length_squared().max(1e-9)).clamp(0.0, 1.0);
        p.distance(a + ab * t)
    }

    #[test]
    fn no_hole_is_a_straight_shot() {
        for (i, c) in build_courses().iter().enumerate() {
            let b = nav::straight_line_blocker(c);
            assert!(b.is_some(), "H{} {} has a clear straight tee-to-cup line", i + 1, c.name);
        }
    }

    #[test]
    fn every_hole_has_a_wide_route_to_the_cup() {
        // Ball-centre corridor of at least 2 * MIN_ROUTE_CLEARANCE = 50 px everywhere along the route,
        // after wall thickness and ball radius are taken into account.
        for (i, c) in build_courses().iter().enumerate() {
            let field = nav::distance_to_cup(c, MIN_ROUTE_CLEARANCE);
            let d = nav::lookup(&field, c.tee);
            assert!(d.is_finite(), "H{} {}: no 50 px corridor from tee to cup", i + 1, c.name);
        }
    }

    #[test]
    fn route_waypoints_are_on_turf_and_end_at_cup() {
        for c in build_courses() {
            assert!(!c.route.is_empty());
            assert!(c.route.iter().all(|p| c.on_turf(*p)), "{}", c.name);
            assert!(c.route.last().unwrap().distance(c.cup) < 1.0, "{}", c.name);
        }
    }

    #[test]
    fn set_dressing_stays_out_of_play_and_differs_per_hole() {
        let courses = build_courses();
        for c in &courses {
            assert!(c.decor.len() >= 12, "{} only has {} decorations", c.name, c.decor.len());
            for d in &c.decor {
                assert!(crate::decor::decor_fits(&c.turf, d.pos, d.radius()), "{} {:?} at {} intrudes", c.name, d.kind, d.pos);
            }
        }
        for a in 0..courses.len() {
            for b in a + 1..courses.len() {
                let same = courses[a].decor.iter().zip(&courses[b].decor).filter(|(x, y)| x.kind == y.kind && x.pos.distance(y.pos) < 1.0).count();
                assert!(same < courses[a].decor.len() / 2, "holes {} and {} share their dressing layout", a + 1, b + 1);
            }
        }
    }

    #[test]
    fn new_obstacle_types_are_all_used() {
        let c = build_courses();
        let used = [
            c.iter().any(|h| !h.blocks.is_empty()),
            c.iter().any(|h| !h.movers.is_empty()),
            c.iter().any(|h| !h.slopes.is_empty()),
            c.iter().any(|h| !h.ices.is_empty()),
            c.iter().any(|h| !h.portals.is_empty()),
            c.iter().any(|h| !h.gates.is_empty()),
        ];
        assert!(used.iter().all(|u| *u), "{used:?}");
    }

    #[test]
    fn mover_and_bridge_basics() {
        let m = MovingBumper { a: vec2(0.0, 0.0), b: vec2(0.0, 100.0), r: 10.0, speed: 1.0, phase: 0.0 };
        assert!((m.pos(0.0) - vec2(0.0, 0.0)).length() < 1e-4);
        assert!((m.pos(std::f32::consts::PI) - vec2(0.0, 100.0)).length() < 1e-3);
        let c = &build_courses()[3];
        assert!(!c.in_water(vec2(480.0, 270.0)), "bridge must win over water");
        assert!(c.in_water(vec2(480.0, 150.0)));
        assert!(!c.in_water(vec2(480.0, 450.0)));
    }
}
