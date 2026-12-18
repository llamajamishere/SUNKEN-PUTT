//! Ball physics: capsule walls, bumper springs, bridges/water, sand drag, boost pads,
//! sliding gates, rotating windmills, cup capture, and the circle-cast 1-bounce preview.
//!
//! Velocities are expressed in px per 1/60 s frame and scaled by `dt * 60`.

use macroquad::prelude::*;

use crate::constants::*;
use crate::course::{Block, Course, Gate};

#[derive(Clone, Debug)]
pub struct Ball {
    pub pos: Vec2,
    pub vel: Vec2,
    pub last_safe_pos: Vec2,
    /// True while the ball centre is inside the cup radius (lip deflection fires once).
    pub in_cup_zone: bool,
    /// True while the ball is on a boost pad (BOOST! callout fires once per entry).
    pub in_boost: bool,
    /// Wall contacts during the current shot (used for the NICE BANK! callout).
    pub wall_hits: u32,
    /// Seconds until portals can trigger again (prevents instant re-teleports).
    pub portal_cooldown: f32,
}

impl Ball {
    pub fn new(pos: Vec2) -> Self {
        Ball {
            pos,
            vel: Vec2::ZERO,
            last_safe_pos: pos,
            in_cup_zone: false,
            in_boost: false,
            wall_hits: 0,
            portal_cooldown: 0.0,
        }
    }

    pub fn speed(&self) -> f32 {
        self.vel.length()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PhysEvent {
    WallHit { pos: Vec2, speed: f32 },
    BumperHit { index: usize, pos: Vec2, normal: Vec2, speed: f32 },
    ObstacleHit { pos: Vec2, speed: f32 },
    Sand { pos: Vec2 },
    BoostEnter { pos: Vec2 },
    Boosting { pos: Vec2, dir: Vec2 },
    Water { pos: Vec2 },
    CupLip { pos: Vec2 },
    MoverHit { index: usize, pos: Vec2, normal: Vec2, speed: f32 },
    GateSwing { index: usize },
    Teleport { from: Vec2, to: Vec2 },
    Holed,
}

/// Number of sub-steps for one fixed tick.
pub fn sub_steps_for(speed: f32) -> u32 {
    if speed > SUB_STEP_SPEED {
        MAX_SUB_STEPS
    } else {
        1
    }
}

pub fn closest_point_on_segment(p: Vec2, a: Vec2, b: Vec2) -> Vec2 {
    let ab = b - a;
    let len2 = ab.length_squared();
    if len2 < 1e-9 {
        return a;
    }
    let t = ((p - a).dot(ab) / len2).clamp(0.0, 1.0);
    a + ab * t
}

fn rotate(v: Vec2, angle: f32) -> Vec2 {
    let (s, c) = angle.sin_cos();
    vec2(v.x * c - v.y * s, v.x * s + v.y * c)
}

fn clamp_speed(v: Vec2) -> Vec2 {
    let s = v.length();
    if s > MAX_POWER {
        v * (MAX_POWER / s)
    } else {
        v
    }
}

/// Resolves a ball vs capsule (segment a-b, radius r) contact.
/// `obstacle_vel` returns the obstacle surface velocity (px/frame) at a contact point.
/// Returns (contact point, normal, impact speed) when touching.
pub fn collide_capsule<F: Fn(Vec2) -> Vec2>(
    ball: &mut Ball,
    a: Vec2,
    b: Vec2,
    r: f32,
    restitution: f32,
    obstacle_vel: F,
) -> Option<(Vec2, Vec2, f32)> {
    let q = closest_point_on_segment(ball.pos, a, b);
    let d = ball.pos - q;
    let dist = d.length();
    let min_dist = BALL_RADIUS + r;
    if dist >= min_dist {
        return None;
    }
    let n = if dist > 1e-4 {
        d / dist
    } else {
        // Degenerate: ball centre exactly on the segment; push perpendicular to it.
        let ab = b - a;
        if ab.length_squared() > 1e-9 {
            vec2(-ab.y, ab.x).normalize()
        } else {
            vec2(0.0, -1.0)
        }
    };
    ball.pos = q + n * min_dist;
    let vo = obstacle_vel(q);
    let rel = ball.vel - vo;
    let vn = rel.dot(n);
    let mut impact = 0.0;
    if vn < 0.0 {
        let reflected = (rel - 2.0 * vn * n) * restitution;
        ball.vel = reflected + vo;
        impact = -vn;
    }
    Some((q + n * r, n, impact))
}

/// Ball vs solid oriented block. Returns (contact point, normal, impact speed).
pub fn collide_block(ball: &mut Ball, block: &Block, restitution: f32) -> Option<(Vec2, Vec2, f32)> {
    let (q, n, sd) = block.closest(ball.pos);
    if sd >= BALL_RADIUS {
        return None;
    }
    ball.pos = q + n * BALL_RADIUS;
    let vn = ball.vel.dot(n);
    let mut impact = 0.0;
    if vn < 0.0 {
        ball.vel = (ball.vel - 2.0 * vn * n) * restitution;
        impact = -vn;
    }
    Some((q, n, impact))
}

/// One-way gate: solid only for a ball on the downstream side (it can always pass along `allow`).
/// Returns `Ok(hit)` when it acted as a wall, `Err(())` when the ball is swinging through it.
fn collide_gate(ball: &mut Ball, g: &Gate) -> Result<Option<(Vec2, Vec2, f32)>, ()> {
    let q = closest_point_on_segment(ball.pos, g.a, g.b);
    if ball.pos.distance(q) >= BALL_RADIUS + GATE_HALF_THICK {
        return Ok(None);
    }
    if (ball.pos - q).dot(g.allow) <= 0.0 {
        // Upstream side: the flap swings open for the ball.
        return Err(());
    }
    Ok(collide_capsule(ball, g.a, g.b, GATE_HALF_THICK, WALL_RESTITUTION, |_| Vec2::ZERO))
}

fn static_wall_pass(ball: &mut Ball, course: &Course) {
    for w in &course.walls {
        collide_capsule(ball, w.a, w.b, WALL_HALF_THICK, WALL_RESTITUTION, |_| Vec2::ZERO);
    }
    for b in &course.blocks {
        collide_block(ball, b, WALL_RESTITUTION);
    }
}

/// Advances the ball by one (sub-)step. Events are appended to `events`.
pub fn step_ball(ball: &mut Ball, course: &Course, t: f32, dt: f32, events: &mut Vec<PhysEvent>) {
    let f = dt * 60.0;
    ball.portal_cooldown = (ball.portal_cooldown - dt).max(0.0);

    // Surfaces (bridges take precedence over sand and water).
    let in_sand = course.in_sand(ball.pos);
    if in_sand && ball.speed() > 0.25 {
        events.push(PhysEvent::Sand { pos: ball.pos });
    }

    let mut boosting = false;
    for b in &course.boosts {
        if b.rect.contains(ball.pos) {
            ball.vel += b.dir * BOOST_ACCEL * f;
            boosting = true;
            events.push(PhysEvent::Boosting { pos: ball.pos, dir: b.dir });
        }
    }
    if boosting && !ball.in_boost {
        events.push(PhysEvent::BoostEnter { pos: ball.pos });
    }
    ball.in_boost = boosting;

    // Glazed slopes push the ball downhill.
    if let Some(s) = course.slope_at(ball.pos) {
        ball.vel += s.dir * s.accel * f;
    }

    let friction = if in_sand {
        FRICTION_SAND
    } else if course.in_ice(ball.pos) {
        FRICTION_ICE
    } else {
        FRICTION_TURF
    };
    ball.vel *= friction.powf(f);
    ball.vel = clamp_speed(ball.vel);

    ball.pos += ball.vel * f;

    // Static capsule walls.
    for w in &course.walls {
        if let Some((p, _, impact)) =
            collide_capsule(ball, w.a, w.b, WALL_HALF_THICK, WALL_RESTITUTION, |_| Vec2::ZERO)
        {
            if impact > 0.05 {
                ball.wall_hits += 1;
                events.push(PhysEvent::WallHit { pos: p, speed: impact });
            }
        }
    }

    // Marble deflector blocks.
    for b in &course.blocks {
        if let Some((p, _, impact)) = collide_block(ball, b, WALL_RESTITUTION) {
            if impact > 0.05 {
                ball.wall_hits += 1;
                events.push(PhysEvent::WallHit { pos: p, speed: impact });
            }
        }
    }

    // One-way wooden flaps.
    for (i, g) in course.gates.iter().enumerate() {
        match collide_gate(ball, g) {
            Ok(Some((p, _, impact))) if impact > 0.05 => {
                events.push(PhysEvent::ObstacleHit { pos: p, speed: impact });
            }
            Ok(_) => {}
            Err(()) => events.push(PhysEvent::GateSwing { index: i }),
        }
    }

    // Brass bumpers (springy).
    for (i, bm) in course.bumpers.iter().enumerate() {
        if let Some((p, n, impact)) =
            collide_capsule(ball, bm.pos, bm.pos, bm.r, BUMPER_RESTITUTION, |_| Vec2::ZERO)
        {
            ball.vel = clamp_speed(ball.vel);
            if impact > 0.05 {
                events.push(PhysEvent::BumperHit { index: i, pos: p, normal: n, speed: impact });
            }
        }
    }

    // Oscillating brass bumpers (springy, moving).
    for (i, m) in course.movers.iter().enumerate() {
        let mv = m.velocity(t);
        let c = m.pos(t);
        if let Some((p, n, impact)) = collide_capsule(ball, c, c, m.r, BUMPER_RESTITUTION, |_| mv) {
            ball.vel = clamp_speed(ball.vel);
            if impact > 0.05 {
                events.push(PhysEvent::MoverHit { index: i, pos: p, normal: n, speed: impact });
            }
        }
    }

    // Sliding limestone gates.
    for s in &course.sliders {
        let (a, b, r) = s.capsule(t);
        let gv = s.velocity(t);
        if let Some((p, _, impact)) = collide_capsule(ball, a, b, r, WALL_RESTITUTION, |_| gv) {
            ball.vel = clamp_speed(ball.vel);
            if impact > 0.05 {
                events.push(PhysEvent::ObstacleHit { pos: p, speed: impact });
            }
        }
    }

    // Rotating windmill blades: v_blade = (-omega * r.y, omega * r.x).
    for m in &course.windmills {
        let omega = m.speed;
        let hub = m.pos;
        for (a, b, r) in m.blades(t) {
            let hit = collide_capsule(ball, a, b, r, WALL_RESTITUTION, |c| {
                let rr = c - hub;
                vec2(-omega * rr.y, omega * rr.x) / 60.0
            });
            if let Some((p, _, impact)) = hit {
                ball.vel = clamp_speed(ball.vel);
                if impact > 0.05 {
                    events.push(PhysEvent::ObstacleHit { pos: p, speed: impact });
                }
            }
        }
    }

    // Final safety pass on static geometry so moving obstacles never pinch through.
    static_wall_pass(ball, course);

    // Portal archways (one-way, speed preserved, small minimum so the ball clears the exit).
    if ball.portal_cooldown <= 0.0 {
        if let Some(p) = course.portals.iter().find(|p| ball.pos.distance(p.entry) < PORTAL_RADIUS * 0.6) {
            let from = ball.pos;
            let speed = ball.speed().max(2.5);
            ball.pos = p.exit;
            ball.vel = p.exit_dir * speed;
            ball.portal_cooldown = 0.4;
            ball.in_cup_zone = false;
            events.push(PhysEvent::Teleport { from, to: p.exit });
            return;
        }
    }

    // Water (bridges checked first inside `in_water`).
    if course.in_water(ball.pos) {
        events.push(PhysEvent::Water { pos: ball.pos });
        return;
    }

    // Cup.
    let d = ball.pos.distance(course.cup);
    if d < HOLE_RADIUS {
        if ball.speed() < CAPTURE_MAX_SPEED {
            events.push(PhysEvent::Holed);
        } else if !ball.in_cup_zone {
            let deg = rand::gen_range(-CUP_DEFLECT_DEG, CUP_DEFLECT_DEG);
            ball.vel = rotate(ball.vel, deg.to_radians());
            events.push(PhysEvent::CupLip { pos: ball.pos });
        }
        ball.in_cup_zone = true;
    } else {
        ball.in_cup_zone = false;
    }
}

/// Pushes a resting ball out of moving obstacles. Returns true if it was touched.
pub fn resolve_resting_contacts(ball: &mut Ball, course: &Course, t: f32) -> bool {
    let mut touched = false;
    for s in &course.sliders {
        let (a, b, r) = s.capsule(t);
        let gv = s.velocity(t);
        if collide_capsule(ball, a, b, r, WALL_RESTITUTION, |_| gv).is_some() {
            touched = true;
        }
    }
    for m in &course.movers {
        let mv = m.velocity(t);
        let c = m.pos(t);
        if collide_capsule(ball, c, c, m.r, BUMPER_RESTITUTION, |_| mv).is_some() {
            touched = true;
        }
    }
    for m in &course.windmills {
        let omega = m.speed;
        let hub = m.pos;
        for (a, b, r) in m.blades(t) {
            let hit = collide_capsule(ball, a, b, r, WALL_RESTITUTION, |c| {
                let rr = c - hub;
                vec2(-omega * rr.y, omega * rr.x) / 60.0
            });
            if hit.is_some() {
                touched = true;
            }
        }
    }
    // A resting ball on a slope starts rolling again unless it is pinned against geometry.
    if let Some(s) = course.slope_at(ball.pos) {
        let mut probe = ball.clone();
        probe.pos += s.dir * 1.5;
        static_wall_pass(&mut probe, course);
        if (probe.pos - ball.pos).dot(s.dir) > 0.75 {
            ball.vel += s.dir * s.accel;
            touched = true;
        }
    }
    if touched {
        ball.vel = clamp_speed(ball.vel);
        static_wall_pass(ball, course);
    }
    touched
}

// ---------------------------------------------------------------------------
// Circle-cast preview
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CastHit {
    pub dist: f32,
    /// Ball centre at the moment of contact.
    pub point: Vec2,
    pub normal: Vec2,
}

fn ray_circle(o: Vec2, d: Vec2, c: Vec2, r: f32) -> Option<f32> {
    let m = o - c;
    let b = m.dot(d);
    let cc = m.dot(m) - r * r;
    if cc > 0.0 && b > 0.0 {
        return None;
    }
    let disc = b * b - cc;
    if disc < 0.0 {
        return None;
    }
    let t = -b - disc.sqrt();
    if t < 0.0 {
        None
    } else {
        Some(t)
    }
}

fn cross(a: Vec2, b: Vec2) -> f32 {
    a.x * b.y - a.y * b.x
}

fn ray_segment(o: Vec2, d: Vec2, a: Vec2, b: Vec2) -> Option<f32> {
    let e = b - a;
    let denom = cross(d, e);
    if denom.abs() < 1e-9 {
        return None;
    }
    let ao = a - o;
    let t = cross(ao, e) / denom;
    let u = cross(ao, d) / denom;
    if t >= 0.0 && (0.0..=1.0).contains(&u) {
        Some(t)
    } else {
        None
    }
}

/// Ray vs capsule (segment a-b expanded by r). Only entering hits count.
fn ray_capsule(o: Vec2, d: Vec2, a: Vec2, b: Vec2, r: f32) -> Option<(f32, Vec2)> {
    let mut candidates: [Option<f32>; 4] = [ray_circle(o, d, a, r), ray_circle(o, d, b, r), None, None];
    let ab = b - a;
    if ab.length_squared() > 1e-9 {
        let n = vec2(-ab.y, ab.x).normalize() * r;
        candidates[2] = ray_segment(o, d, a + n, b + n);
        candidates[3] = ray_segment(o, d, a - n, b - n);
    }
    let mut best: Option<(f32, Vec2)> = None;
    for t in candidates.into_iter().flatten() {
        let p = o + d * t;
        let q = closest_point_on_segment(p, a, b);
        let normal = (p - q).normalize_or_zero();
        if normal.dot(d) >= 0.0 {
            continue; // exiting / grazing, ignore
        }
        if best.is_none_or(|(bt, _)| t < bt) {
            best = Some((t, normal));
        }
    }
    best
}

/// Circle-cast of the ball (radius BALL_RADIUS) along `dir` up to `max_dist`.
/// All solid shapes are virtually expanded by BALL_RADIUS.
pub fn circle_cast(course: &Course, t: f32, origin: Vec2, dir: Vec2, max_dist: f32) -> Option<CastHit> {
    let d = dir.normalize_or_zero();
    if d == Vec2::ZERO {
        return None;
    }
    let mut best: Option<(f32, Vec2)> = None;
    let mut consider = |hit: Option<(f32, Vec2)>| {
        if let Some((ht, n)) = hit {
            if ht <= max_dist && best.is_none_or(|(bt, _)| ht < bt) {
                best = Some((ht, n));
            }
        }
    };
    for w in &course.walls {
        consider(ray_capsule(origin, d, w.a, w.b, WALL_HALF_THICK + BALL_RADIUS));
    }
    for b in &course.bumpers {
        consider(ray_capsule(origin, d, b.pos, b.pos, b.r + BALL_RADIUS));
    }
    for blk in &course.blocks {
        // Minkowski sum of the box and the ball = four edge capsules of radius BALL_RADIUS.
        let c = blk.corners();
        for k in 0..4 {
            consider(ray_capsule(origin, d, c[k], c[(k + 1) % 4], BALL_RADIUS));
        }
    }
    for g in &course.gates {
        // Only solid when travelling against the allowed direction.
        if d.dot(g.allow) < 0.0 {
            consider(ray_capsule(origin, d, g.a, g.b, GATE_HALF_THICK + BALL_RADIUS));
        }
    }
    for m in &course.movers {
        let c = m.pos(t);
        consider(ray_capsule(origin, d, c, c, m.r + BALL_RADIUS));
    }
    for s in &course.sliders {
        let (a, b, r) = s.capsule(t);
        consider(ray_capsule(origin, d, a, b, r + BALL_RADIUS));
    }
    for m in &course.windmills {
        for (a, b, r) in m.blades(t) {
            consider(ray_capsule(origin, d, a, b, r + BALL_RADIUS));
        }
    }
    best.map(|(dist, normal)| CastHit { dist, point: origin + d * dist, normal })
}

/// Estimated rolling distance on turf for an initial speed (px).
pub fn predicted_distance(speed: f32) -> f32 {
    if speed <= STOP_THRESHOLD {
        return 0.0;
    }
    // Geometric series of per-frame displacement until the stop threshold.
    (speed - STOP_THRESHOLD) / (1.0 - FRICTION_TURF)
}

/// Polyline of the 1-bounce preview: origin, first contact (or end), end after bounce.
pub fn preview_path(course: &Course, t: f32, origin: Vec2, dir: Vec2, length: f32) -> Vec<Vec2> {
    let d = dir.normalize_or_zero();
    let mut pts = vec![origin];
    if d == Vec2::ZERO || length <= 0.0 {
        return pts;
    }
    match circle_cast(course, t, origin, d, length) {
        Some(hit) => {
            pts.push(hit.point);
            let nd = d - 2.0 * d.dot(hit.normal) * hit.normal;
            let remaining = (length - hit.dist) * WALL_RESTITUTION;
            let start = hit.point + hit.normal * 0.01;
            match circle_cast(course, t, start, nd, remaining) {
                Some(h2) => pts.push(h2.point),
                None => pts.push(start + nd * remaining),
            }
        }
        None => pts.push(origin + d * length),
    }
    pts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::course::{build_courses, nav};

    /// Plain 760 x 400 box (turf 100..860 x 100..500) for isolated obstacle tests.
    fn test_box() -> Course {
        Course::new("Test Box", 3, (200.0, 300.0), (700.0, 300.0), &[(100.0, 100.0, 760.0, 400.0)])
    }

    fn step_n(ball: &mut Ball, c: &Course, n: usize) -> Vec<PhysEvent> {
        let mut all = Vec::new();
        let mut ev = Vec::new();
        for k in 0..n {
            ev.clear();
            step_ball(ball, c, k as f32 * FIXED_DT, FIXED_DT, &mut ev);
            all.extend_from_slice(&ev);
        }
        all
    }

    /// Simulates one shot from `start` at time `t0`; returns (holed, resting position or None on water).
    fn shot_from(course: &Course, start: Vec2, t0: f32, dir: Vec2, power: f32) -> (bool, Option<Vec2>) {
        let mut ball = Ball::new(start);
        ball.vel = dir * power;
        let mut t = t0;
        let mut ev = Vec::new();
        let mut elapsed = 0.0;
        while elapsed < MAX_SHOT_TIME {
            let n = sub_steps_for(ball.speed());
            for _ in 0..n {
                ev.clear();
                step_ball(&mut ball, course, t, FIXED_DT / n as f32, &mut ev);
                if ev.contains(&PhysEvent::Holed) {
                    return (true, Some(course.cup));
                }
                if ev.iter().any(|e| matches!(e, PhysEvent::Water { .. })) {
                    return (false, None);
                }
            }
            t += FIXED_DT;
            elapsed += FIXED_DT;
            if ball.speed() < STOP_THRESHOLD {
                break;
            }
        }
        (false, Some(ball.pos))
    }

    const PROBE_POWERS: [f32; 6] = [3.0, 5.0, 7.5, 10.0, 13.0, MAX_POWER];

    /// Whole-degree angles (0..360) that hole out in one stroke from `start` with any probe power.
    fn holing_angles(c: &Course, start: Vec2) -> usize {
        (0..360)
            .filter(|&a| {
                let ang = (a as f32).to_radians();
                let dir = vec2(ang.cos(), ang.sin());
                PROBE_POWERS.iter().any(|&p| shot_from(c, start, 0.0, dir, p).0)
            })
            .count()
    }

    type Cache = std::sync::Mutex<std::collections::HashMap<(i32, i32, u32), bool>>;

    /// Can a ball resting at `pos` be holed within `k` strokes? Coarse search (4 degree steps x 6
    /// powers) that follows the three resting spots closest to the cup by geodesic distance.
    /// Results are cached per 10 px cell, so this is an estimate that errs on the strict side.
    fn solvable(c: &Course, field: &[f32], cache: &Cache, pos: Vec2, k: u32) -> bool {
        if k == 0 {
            return false;
        }
        let key = ((pos.x / 10.0) as i32, (pos.y / 10.0) as i32, k);
        if let Some(&v) = cache.lock().unwrap().get(&key) {
            return v;
        }
        // Try angles nearest the direct cup line first so good spots exit early.
        let base = (c.cup - pos).to_angle().to_degrees();
        let mut rests: Vec<Vec2> = Vec::new();
        let mut ok = false;
        'scan: for s in 0..90 {
            let off = if s % 2 == 0 { (s / 2) as f32 * 4.0 } else { -((s / 2 + 1) as f32) * 4.0 };
            let ang = (base + off).to_radians();
            let dir = vec2(ang.cos(), ang.sin());
            for p in PROBE_POWERS {
                let (holed, rest) = shot_from(c, pos, 0.0, dir, p);
                if holed {
                    ok = true;
                    break 'scan;
                }
                if let Some(r) = rest {
                    rests.push(r);
                }
            }
        }
        if !ok && k > 1 {
            let d0 = nav::lookup(field, pos);
            rests.retain(|r| nav::lookup(field, *r) < d0 - 20.0);
            rests.sort_by(|a, b| nav::lookup(field, *a).total_cmp(&nav::lookup(field, *b)));
            rests.dedup_by(|a, b| a.distance(*b) < 25.0);
            ok = rests.iter().take(3).any(|r| solvable(c, field, cache, *r, k - 1));
        }
        cache.lock().unwrap().insert(key, ok);
        ok
    }

    /// Playability probe. For every hole it measures:
    /// * fewest strokes: beam search over 360 angles x 6 powers per stroke (must be <= par + 1);
    /// * par-plan robustness: how many whole-degree OPENING angles (from the tee, any power) leave
    ///   the ball somewhere that can still be holed within par (hole-in-ones count) — this catches
    ///   holes whose only good line is pixel-perfect;
    /// * approach robustness: holing angles from the best spot the beam reached by stroke par - 1.
    ///
    /// Run with `cargo test --release -- --ignored --nocapture playability`.
    #[test]
    #[ignore]
    fn playability_probe() {
        const MIN_OPENING: usize = 15;
        const MIN_APPROACH: usize = 15;
        let courses = build_courses();
        let results: Vec<String> = std::thread::scope(|s| {
            let handles: Vec<_> = courses
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    s.spawn(move || {
                        let field = nav::distance_to_cup(c, 0.0);
                        // 1) Fewest strokes + best approach spot.
                        let mut frontier = vec![c.tee];
                        let mut fewest: Option<u32> = None;
                        let mut approach = 0usize;
                        for depth in 1..=(c.par + 1) {
                            let mut next: Vec<Vec2> = Vec::new();
                            let mut holed_here = false;
                            for &start in &frontier {
                                for a in (0..360).step_by(2) {
                                    let ang = (a as f32).to_radians();
                                    let dir = vec2(ang.cos(), ang.sin());
                                    for p in PROBE_POWERS {
                                        let (holed, rest) = shot_from(c, start, 0.0, dir, p);
                                        if holed {
                                            holed_here = true;
                                        } else if let Some(r) = rest {
                                            next.push(r);
                                        }
                                    }
                                }
                            }
                            if holed_here && fewest.is_none() {
                                fewest = Some(depth);
                            }
                            next.sort_by(|a, b| nav::lookup(&field, *a).total_cmp(&nav::lookup(&field, *b)));
                            next.dedup_by(|a, b| a.distance(*b) < 10.0);
                            next.truncate(6);
                            if depth == c.par - 1 {
                                approach = next.iter().map(|&p| holing_angles(c, p)).max().unwrap_or(0);
                            }
                            frontier = next;
                            if fewest.is_some() && depth >= c.par - 1 {
                                break;
                            }
                        }
                        // 2) Opening robustness.
                        let cache: Cache = Default::default();
                        let mut opening = 0usize;
                        let mut opening_shots = 0usize;
                        for a in 0..360 {
                            let ang = (a as f32).to_radians();
                            let dir = vec2(ang.cos(), ang.sin());
                            let good = PROBE_POWERS
                                .iter()
                                .filter(|&&p| match shot_from(c, c.tee, 0.0, dir, p) {
                                    (true, _) => true,
                                    (false, Some(r)) => solvable(c, &field, &cache, r, c.par - 1),
                                    _ => false,
                                })
                                .count();
                            opening_shots += good;
                            opening += usize::from(good > 0);
                        }
                        let pass = fewest.is_some_and(|f| f <= c.par + 1) && opening >= MIN_OPENING && approach >= MIN_APPROACH;
                        let line = format!(
                            "Hole {} {:<22} par {} | fewest strokes found: {} | opening angles that keep par alive: {:>3}/360 ({:>4}/{} angle+power shots) | holing angles from best approach spot: {:>3}/360 | {}",
                            i + 1,
                            c.name,
                            c.par,
                            fewest.map_or("none".to_string(), |f| f.to_string()),
                            opening,
                            opening_shots,
                            360 * PROBE_POWERS.len(),
                            approach,
                            if pass { "PASS" } else { "FAIL" }
                        );
                        println!("{line}");
                        line
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
        let failures: Vec<&String> = results.iter().filter(|l| l.ends_with("FAIL")).collect();
        assert!(failures.is_empty(), "holes failing playability: {failures:#?}");
    }

    #[test]
    fn capsule_collision_pushes_out_and_reflects() {
        let mut ball = Ball::new(vec2(100.0, 95.0));
        ball.vel = vec2(2.0, 5.0);
        let hit = collide_capsule(&mut ball, vec2(0.0, 100.0), vec2(200.0, 100.0), WALL_HALF_THICK, WALL_RESTITUTION, |_| Vec2::ZERO);
        let (_, n, impact) = hit.expect("should collide");
        assert!((n - vec2(0.0, -1.0)).length() < 1e-4);
        assert!((ball.pos.y - (100.0 - BALL_RADIUS - WALL_HALF_THICK)).abs() < 1e-4);
        assert!((impact - 5.0).abs() < 1e-4);
        assert!((ball.vel.x - 2.0 * WALL_RESTITUTION).abs() < 1e-4);
        assert!((ball.vel.y + 5.0 * WALL_RESTITUTION).abs() < 1e-4);
    }

    #[test]
    fn capsule_endcap_collision() {
        let mut ball = Ball::new(vec2(210.0, 100.0));
        ball.vel = vec2(-3.0, 0.0);
        let hit = collide_capsule(&mut ball, vec2(0.0, 100.0), vec2(200.0, 100.0), WALL_HALF_THICK, WALL_RESTITUTION, |_| Vec2::ZERO);
        assert!(hit.is_some());
        assert!((ball.pos.x - 218.0).abs() < 1e-4);
        assert!(ball.vel.x > 0.0);
    }

    #[test]
    fn bumper_is_springy_and_clamped() {
        let mut ball = Ball::new(vec2(100.0, 75.0));
        ball.vel = vec2(0.0, 16.0);
        collide_capsule(&mut ball, vec2(100.0, 100.0), vec2(100.0, 100.0), 18.0, BUMPER_RESTITUTION, |_| Vec2::ZERO);
        let v = clamp_speed(ball.vel);
        assert!(v.y < 0.0);
        assert!(v.length() <= MAX_POWER + 1e-4);
        let mut slow = Ball::new(vec2(100.0, 75.0));
        slow.vel = vec2(0.0, 4.0);
        collide_capsule(&mut slow, vec2(100.0, 100.0), vec2(100.0, 100.0), 18.0, BUMPER_RESTITUTION, |_| Vec2::ZERO);
        assert!((slow.vel.y + 5.0).abs() < 1e-4, "4 * 1.25 = 5");
    }

    #[test]
    fn circle_cast_hits_expanded_wall() {
        let c = test_box().wall(300.0, 100.0, 300.0, 500.0);
        let hit = circle_cast(&c, 0.0, vec2(200.0, 300.0), vec2(1.0, 0.0), 1000.0).expect("hit");
        assert!((hit.dist - (300.0 - 200.0 - WALL_HALF_THICK - BALL_RADIUS)).abs() < 1e-3);
        assert!((hit.normal - vec2(-1.0, 0.0)).length() < 1e-4);
        let path = preview_path(&c, 0.0, vec2(200.0, 300.0), vec2(1.0, 0.0), 200.0);
        assert_eq!(path.len(), 3);
        let expected_back = (200.0 - hit.dist) * WALL_RESTITUTION;
        assert!((path[2].x - (hit.point.x - expected_back)).abs() < 0.1);
        let short = preview_path(&c, 0.0, vec2(200.0, 300.0), vec2(1.0, 0.0), 50.0);
        assert_eq!(short, vec![vec2(200.0, 300.0), vec2(250.0, 300.0)]);
    }

    #[test]
    fn circle_cast_ignores_wall_when_moving_away() {
        let c = test_box();
        let origin = vec2(100.0 + WALL_HALF_THICK + BALL_RADIUS - 0.01, 300.0);
        let hit = circle_cast(&c, 0.0, origin, vec2(1.0, 0.0), 2000.0).expect("far wall");
        assert!(hit.dist > 300.0, "must not report the wall it is leaving: {hit:?}");
    }

    #[test]
    fn straight_putt_drops_in_open_box() {
        let c = test_box();
        let (holed, rest) = shot_from(&c, c.tee, 0.0, vec2(1.0, 0.0), 10.0);
        assert!(holed, "rest {rest:?}");
    }

    #[test]
    fn hole4_bridge_carries_ball_over_water() {
        let c = &build_courses()[3];
        let mut ball = Ball::new(vec2(300.0, 270.0));
        ball.vel = vec2(9.0, 0.0);
        let ev = step_n(&mut ball, c, 100);
        assert!(!ev.iter().any(|e| matches!(e, PhysEvent::Water { .. })), "ball on the bridge must not splash");
        assert!(ball.pos.x > 610.0);
        // Off the bridge it splashes.
        let (_, rest) = shot_from(c, c.tee, 0.0, vec2(1.0, 0.0), 9.0);
        assert!(rest.is_none());
    }

    #[test]
    fn sand_slows_more_than_turf() {
        let c = &build_courses()[2];
        let sand = c.sands[0].pos;
        let mut a = Ball::new(sand);
        a.vel = vec2(5.0, 0.0);
        let mut b = Ball::new(vec2(200.0, 300.0));
        b.vel = vec2(5.0, 0.0);
        let mut ev = Vec::new();
        step_ball(&mut a, c, 0.0, FIXED_DT, &mut ev);
        assert!(ev.iter().any(|e| matches!(e, PhysEvent::Sand { .. })));
        step_ball(&mut b, c, 0.0, FIXED_DT, &mut ev);
        assert!(a.speed() < b.speed());
        assert!((a.speed() - 5.0 * FRICTION_SAND.powf(0.5)).abs() < 1e-4);
    }

    #[test]
    fn boost_accelerates_along_dir() {
        let c = &build_courses()[8];
        let mut ball = Ball::new(c.boosts[0].rect.center());
        let mut ev = Vec::new();
        step_ball(&mut ball, c, 0.0, FIXED_DT, &mut ev);
        assert!(ball.vel.x > 0.0);
        assert!(ev.iter().any(|e| matches!(e, PhysEvent::BoostEnter { .. })));
    }

    #[test]
    fn fast_ball_lips_out() {
        let c = test_box();
        let mut ball = Ball::new(c.cup - vec2(20.0, 0.0));
        ball.vel = vec2(12.0, 0.0);
        let mut ev = Vec::new();
        for _ in 0..8 {
            step_ball(&mut ball, &c, 0.0, FIXED_DT / 4.0, &mut ev);
        }
        assert!(!ev.contains(&PhysEvent::Holed));
        assert!(ev.iter().any(|e| matches!(e, PhysEvent::CupLip { .. })));
    }

    // ---- New obstacle types -------------------------------------------------

    #[test]
    fn marble_block_deflects_at_its_angle() {
        // 45-degree deflector: a ball rolling right is turned upward.
        let c = test_box().block(400.0, 400.0, 500.0, 200.0, 10.0);
        let mut ball = Ball::new(vec2(300.0, 300.0));
        ball.vel = vec2(6.0, 0.0);
        let ev = step_n(&mut ball, &c, 120);
        assert!(ev.iter().any(|e| matches!(e, PhysEvent::WallHit { .. })));
        assert!(ball.vel.x < 0.0, "bounced back off the face: {}", ball.vel);
        assert!(ball.vel.y.abs() > 1.0, "angled face adds a vertical component: {}", ball.vel);
        // Never inside the block.
        assert!(c.blocks[0].closest(ball.pos).2 >= BALL_RADIUS - 1e-3);
        // Corner hit from a sharp angle still pushes out.
        let mut b2 = Ball::new(c.blocks[0].corners()[0] + vec2(-5.0, 0.0));
        let mut ev = Vec::new();
        step_ball(&mut b2, &c, 0.0, FIXED_DT, &mut ev);
        assert!(c.blocks[0].closest(b2.pos).2 >= BALL_RADIUS - 1e-3);
    }

    #[test]
    fn moving_bumper_transfers_its_velocity() {
        let c = test_box().mover(400.0, 200.0, 400.0, 400.0, 20.0, 2.0, 0.0);
        let m = c.movers[0];
        let t = std::f32::consts::FRAC_PI_4; // moving down at speed
        assert!(m.velocity(t).y > 0.0);
        let mut ball = Ball::new(m.pos(t) + vec2(0.0, 20.0 + BALL_RADIUS - 1.0));
        let mut ev = Vec::new();
        step_ball(&mut ball, &c, t, FIXED_DT, &mut ev);
        assert!(ball.vel.y > m.velocity(t).y, "ball knocked downward faster than the bumper: {}", ball.vel);
        assert!(ev.iter().any(|e| matches!(e, PhysEvent::MoverHit { index: 0, .. })));
        // A resting ball overlapped by the bumper is shoved out.
        let mut rest = Ball::new(m.pos(t) + vec2(5.0, 0.0));
        assert!(resolve_resting_contacts(&mut rest, &c, t));
        assert!(rest.pos.distance(m.pos(t)) >= 20.0 + BALL_RADIUS - 1e-3);
    }

    #[test]
    fn slope_drifts_ball_downhill_and_ice_glides() {
        let c = test_box().slope(300.0, 150.0, 200.0, 300.0, 0.0, 1.0).ice(600.0, 150.0, 200.0, 300.0);
        let mut s = Ball::new(vec2(400.0, 200.0));
        step_n(&mut s, &c, 120);
        assert!(s.vel.y > 0.5 && s.pos.y > 200.0, "slope pushes down: {} {}", s.pos, s.vel);
        let mut on_ice = Ball::new(vec2(620.0, 300.0));
        on_ice.vel = vec2(3.0, 0.0);
        let mut turf = Ball::new(vec2(150.0, 300.0));
        turf.vel = vec2(3.0, 0.0);
        step_n(&mut on_ice, &c, 120);
        step_n(&mut turf, &c, 120);
        assert!(on_ice.speed() > turf.speed() * 1.2, "ice keeps speed: {} vs {}", on_ice.speed(), turf.speed());
        // A ball resting on a slope starts rolling, but not when pinned against a wall.
        let mut r = Ball::new(vec2(400.0, 300.0));
        assert!(resolve_resting_contacts(&mut r, &c, 0.0));
        let walled = test_box().slope(300.0, 400.0, 200.0, 100.0, 0.0, 1.0);
        let mut pinned = Ball::new(vec2(400.0, 500.0 - WALL_HALF_THICK - BALL_RADIUS));
        assert!(!resolve_resting_contacts(&mut pinned, &walled, 0.0));
    }

    #[test]
    fn portal_teleports_one_way_and_keeps_speed() {
        let c = test_box().portal(300.0, 300.0, 700.0, 200.0, 0.0, 1.0, 0x3FBF7F);
        let mut ball = Ball::new(vec2(280.0, 300.0));
        ball.vel = vec2(6.0, 0.0);
        let ev = step_n(&mut ball, &c, 10);
        assert!(ev.iter().any(|e| matches!(e, PhysEvent::Teleport { .. })));
        assert!(ball.vel.y > 5.0 && ball.vel.x.abs() < 1e-3, "exits along exit_dir: {}", ball.vel);
        assert!(ball.pos.distance(vec2(700.0, 200.0)) < 70.0);
        // The exit is not an entry: rolling over it does nothing.
        let mut back = Ball::new(vec2(680.0, 200.0));
        back.vel = vec2(5.0, 0.0);
        let ev = step_n(&mut back, &c, 10);
        assert!(!ev.iter().any(|e| matches!(e, PhysEvent::Teleport { .. })));
    }

    #[test]
    fn gate_lets_ball_through_one_way_only() {
        let c = test_box().gate(500.0, 100.0, 500.0, 500.0, 1.0, 0.0);
        let mut fwd = Ball::new(vec2(450.0, 300.0));
        fwd.vel = vec2(5.0, 0.0);
        let ev = step_n(&mut fwd, &c, 40);
        assert!(fwd.pos.x > 520.0, "passes along allow: {}", fwd.pos);
        assert!(ev.iter().any(|e| matches!(e, PhysEvent::GateSwing { index: 0 })));
        let mut back = Ball::new(vec2(550.0, 300.0));
        back.vel = vec2(-5.0, 0.0);
        step_n(&mut back, &c, 40);
        assert!(back.pos.x > 500.0 && back.vel.x > 0.0, "blocked and bounced: {} {}", back.pos, back.vel);
        // Preview: the closed side is solid, the open side is not.
        assert!(circle_cast(&c, 0.0, vec2(700.0, 300.0), vec2(-1.0, 0.0), 300.0).is_some());
        let open = circle_cast(&c, 0.0, vec2(300.0, 300.0), vec2(1.0, 0.0), 1000.0).unwrap();
        assert!(open.point.x > 800.0);
    }

    #[test]
    fn circle_cast_sees_blocks_and_movers() {
        let c = test_box().block(400.0, 200.0, 400.0, 400.0, 10.0).mover(700.0, 300.0, 700.0, 300.0, 20.0, 1.0, 0.0);
        let hit = circle_cast(&c, 0.0, vec2(200.0, 300.0), vec2(1.0, 0.0), 1000.0).unwrap();
        assert!((hit.point.x - (400.0 - 10.0 - BALL_RADIUS)).abs() < 1e-2);
        assert!((hit.normal - vec2(-1.0, 0.0)).length() < 1e-3);
        let hit2 = circle_cast(&c, 0.0, vec2(500.0, 300.0), vec2(1.0, 0.0), 1000.0).unwrap();
        assert!((hit2.point.x - (700.0 - 20.0 - BALL_RADIUS)).abs() < 1e-2);
    }

    #[test]
    fn obstacles_never_push_ball_off_the_turf() {
        for c in build_courses() {
            for k in 0..240 {
                let start = vec2(100.0 + (k % 20) as f32 * 40.0, 110.0 + (k / 20) as f32 * 36.0);
                if !c.on_turf(start) || nav::solid_distance(&c, start) < BALL_RADIUS + 1.0 {
                    continue;
                }
                let mut ball = Ball::new(start);
                ball.vel = vec2((k as f32).sin() * 16.0, (k as f32).cos() * 16.0);
                let mut ev = Vec::new();
                let mut t = k as f32 * 0.37;
                for _ in 0..600 {
                    ev.clear();
                    step_ball(&mut ball, &c, t, FIXED_DT / 4.0, &mut ev);
                    t += FIXED_DT / 4.0;
                    assert!(ball.speed() <= MAX_POWER + 1e-3);
                    if ev.iter().any(|e| matches!(e, PhysEvent::Water { .. } | PhysEvent::Holed)) {
                        break;
                    }
                }
                assert!(c.on_turf(ball.pos), "{}: escaped to {} from {}", c.name, ball.pos, start);
            }
        }
    }
}
