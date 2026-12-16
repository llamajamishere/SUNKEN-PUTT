//! Ball physics: capsule walls, bumper springs, bridges/water, sand drag, boost pads,
//! sliding gates, rotating windmills, cup capture, and the circle-cast 1-bounce preview.
//!
//! Velocities are expressed in px per 1/60 s frame and scaled by `dt * 60`.

use macroquad::prelude::*;

use crate::constants::*;
use crate::course::Course;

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

/// Advances the ball by one (sub-)step. Events are appended to `events`.
pub fn step_ball(ball: &mut Ball, course: &Course, t: f32, dt: f32, events: &mut Vec<PhysEvent>) {
    let f = dt * 60.0;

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

    let friction = if in_sand { FRICTION_SAND } else { FRICTION_TURF };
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

    // Final safety pass on static walls so moving obstacles never pinch through.
    for w in &course.walls {
        collide_capsule(ball, w.a, w.b, WALL_HALF_THICK, WALL_RESTITUTION, |_| Vec2::ZERO);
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
    if touched {
        ball.vel = clamp_speed(ball.vel);
        for w in &course.walls {
            collide_capsule(ball, w.a, w.b, WALL_HALF_THICK, WALL_RESTITUTION, |_| Vec2::ZERO);
        }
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
    use crate::course::build_courses;

    fn simulate_shot(course: &Course, dir: Vec2, power: f32) -> (bool, bool, Ball) {
        let mut ball = Ball::new(course.tee);
        ball.vel = dir.normalize() * power;
        let mut t = 0.0;
        let mut events = Vec::new();
        let mut holed = false;
        let mut water = false;
        let mut elapsed = 0.0;
        while elapsed < MAX_SHOT_TIME {
            let n = sub_steps_for(ball.speed());
            for _ in 0..n {
                events.clear();
                step_ball(&mut ball, course, t, FIXED_DT / n as f32, &mut events);
                if events.contains(&PhysEvent::Holed) {
                    holed = true;
                }
                if events.iter().any(|e| matches!(e, PhysEvent::Water { .. })) {
                    water = true;
                }
                if holed || water {
                    return (holed, water, ball);
                }
            }
            t += FIXED_DT;
            elapsed += FIXED_DT;
            if ball.speed() < STOP_THRESHOLD {
                break;
            }
        }
        (holed, water, ball)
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

    /// Playability probe: greedy beam search (up to par shots) — `cargo test -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn playability_probe() {
        for (i, c) in build_courses().iter().enumerate() {
            let mut frontier = vec![c.tee];
            let mut solved = None;
            'depth: for depth in 1..=c.par.max(3) {
                let mut next: Vec<Vec2> = Vec::new();
                for &start in &frontier {
                    for a in 0..360 {
                        let ang = (a as f32).to_radians();
                        let dir = vec2(ang.cos(), ang.sin());
                        for p in [4.0, 7.0, 10.0, 13.0, MAX_POWER] {
                            let (holed, rest) = shot_from(c, start, 0.0, dir, p);
                            if holed {
                                solved = Some(depth);
                                break 'depth;
                            }
                            if let Some(r) = rest {
                                next.push(r);
                            }
                        }
                    }
                }
                next.sort_by(|a, b| a.distance(c.cup).total_cmp(&b.distance(c.cup)));
                next.dedup_by(|a, b| a.distance(*b) < 8.0);
                next.truncate(12);
                frontier = next;
            }
            println!("Hole {} {:<22} par {} -> best found: {:?}", i + 1, c.name, c.par, solved);
        }
    }

    /// Hole 2 gap probe: fine angles through the 24 px gap between (240,240) and (280,240).
    #[test]
    #[ignore]
    fn hole2_gap_probe() {
        let c = &build_courses()[1];
        let base = (vec2(260.0, 240.0) - c.tee).normalize();
        let base_ang = base.y.atan2(base.x);
        let mut through = 0;
        let mut tried = 0;
        let mut two_shot = None;
        for k in -200..=200 {
            let ang = base_ang + (k as f32 * 0.01).to_radians();
            for p in [9.0, 11.0, 13.0, 15.0, MAX_POWER] {
                tried += 1;
                let (holed, rest) = shot_from(c, c.tee, 0.0, vec2(ang.cos(), ang.sin()), p);
                if holed {
                    two_shot = Some(1);
                }
                if let Some(r) = rest {
                    if r.y < 240.0 && r.x > 250.0 {
                        through += 1;
                        if two_shot.is_none() {
                            'a: for a in 0..720 {
                                let an = (a as f32 * 0.5).to_radians();
                                for p2 in [3.0, 5.0, 7.0, 9.0, 11.0, 13.0, MAX_POWER] {
                                    if shot_from(c, r, 0.0, vec2(an.cos(), an.sin()), p2).0 {
                                        two_shot = Some(2);
                                        break 'a;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        println!("Hole 2: {through}/{tried} fine-angle tee shots pass the gap; best found: {two_shot:?}");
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
        let mut c = build_courses()[0].clone();
        c.walls.retain(|w| w.a.x == 40.0 || w.a.y == 40.0 || w.a.x == 920.0 || w.a.y == 560.0);
        c.walls.push(crate::course::Wall { a: vec2(300.0, 100.0), b: vec2(300.0, 500.0) });
        let hit = circle_cast(&c, 0.0, vec2(100.0, 300.0), vec2(1.0, 0.0), 1000.0).expect("hit");
        assert!((hit.dist - (300.0 - 100.0 - WALL_HALF_THICK - BALL_RADIUS)).abs() < 1e-3);
        assert!((hit.normal - vec2(-1.0, 0.0)).length() < 1e-4);
        let path = preview_path(&c, 0.0, vec2(100.0, 300.0), vec2(1.0, 0.0), 300.0);
        assert_eq!(path.len(), 3);
        // Bounce goes straight back with remaining * restitution.
        let expected_back = (300.0 - hit.dist) * WALL_RESTITUTION;
        assert!((path[2].x - (hit.point.x - expected_back)).abs() < 0.1);
        // Nothing in range: two-point path.
        let short = preview_path(&c, 0.0, vec2(100.0, 300.0), vec2(1.0, 0.0), 50.0);
        assert_eq!(short, vec![vec2(100.0, 300.0), vec2(150.0, 300.0)]);
    }

    #[test]
    fn circle_cast_ignores_wall_when_moving_away() {
        let c = build_courses()[0].clone();
        // Ball resting against the left outer wall, aiming right.
        let origin = vec2(40.0 + WALL_HALF_THICK + BALL_RADIUS - 0.01, 300.0);
        let hit = circle_cast(&c, 0.0, origin, vec2(1.0, 0.0), 2000.0).expect("far wall");
        assert!(hit.dist > 300.0, "must not report the wall it is leaving: {hit:?}");
    }

    #[test]
    fn hole1_full_power_straight_putt_drops() {
        let c = &build_courses()[0];
        let (holed, water, _) = simulate_shot(c, c.cup - c.tee, MAX_POWER);
        assert!(holed && !water);
    }

    #[test]
    fn hole4_bridge_carries_ball_over_water() {
        let c = &build_courses()[3];
        let (holed, water, _) = simulate_shot(c, c.cup - c.tee, MAX_POWER);
        assert!(!water, "ball on the bridge must not splash");
        assert!(holed);
        // Aiming off the bridge splashes.
        let (_, water2, _) = simulate_shot(c, vec2(1.0, 0.35), MAX_POWER);
        assert!(water2);
    }

    #[test]
    fn sand_slows_more_than_turf() {
        let c = &build_courses()[2];
        let mut a = Ball::new(vec2(380.0, 180.0));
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
        let c = &build_courses()[5];
        let mut ball = Ball::new(vec2(155.0, 330.0));
        let mut ev = Vec::new();
        step_ball(&mut ball, c, 0.0, FIXED_DT, &mut ev);
        assert!(ball.vel.y < 0.0);
        assert!(ev.iter().any(|e| matches!(e, PhysEvent::BoostEnter { .. })));
    }

    #[test]
    fn fast_ball_lips_out() {
        let c = &build_courses()[0];
        let mut ball = Ball::new(c.cup - vec2(20.0, 0.0));
        ball.vel = vec2(12.0, 0.0);
        let mut ev = Vec::new();
        for _ in 0..8 {
            step_ball(&mut ball, c, 0.0, FIXED_DT / 4.0, &mut ev);
        }
        assert!(!ev.contains(&PhysEvent::Holed));
        assert!(ev.iter().any(|e| matches!(e, PhysEvent::CupLip { .. })));
    }

    #[test]
    fn windmill_and_gate_never_push_ball_outside_course() {
        for idx in [4usize, 8] {
            let c = &build_courses()[idx];
            for k in 0..400 {
                let mut ball = Ball::new(vec2(150.0 + (k % 20) as f32 * 38.0, 60.0 + (k / 20) as f32 * 24.0));
                ball.vel = vec2((k as f32).sin() * 16.0, (k as f32).cos() * 16.0);
                let mut ev = Vec::new();
                let mut t = k as f32 * 0.37;
                for _ in 0..600 {
                    step_ball(&mut ball, c, t, FIXED_DT / 4.0, &mut ev);
                    ev.clear();
                    t += FIXED_DT / 4.0;
                    assert!(ball.speed() <= MAX_POWER + 1e-3);
                }
                let inner = 40.0 + WALL_HALF_THICK + BALL_RADIUS - 0.5;
                assert!(ball.pos.x >= inner && ball.pos.x <= 960.0 - inner, "escaped x: {}", ball.pos);
                assert!(ball.pos.y >= inner && ball.pos.y <= 600.0 - inner, "escaped y: {}", ball.pos);
            }
        }
    }
}
