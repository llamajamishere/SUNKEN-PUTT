//! Obstacle structs and the data for all 9 holes (960 x 600 logical space).

use macroquad::prelude::*;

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

/// Axis-aligned rectangle with top-left origin (water and bridges).
#[derive(Clone, Copy, Debug)]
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

#[derive(Clone, Debug)]
pub struct Course {
    pub name: &'static str,
    pub par: u32,
    pub tee: Vec2,
    pub cup: Vec2,
    pub walls: Vec<Wall>,
    pub bumpers: Vec<Bumper>,
    pub waters: Vec<AreaRect>,
    pub bridges: Vec<AreaRect>,
    pub sands: Vec<Sand>,
    pub boosts: Vec<Boost>,
    pub sliders: Vec<Slider>,
    pub windmills: Vec<Windmill>,
}

impl Course {
    fn new(name: &'static str, par: u32, tee: (f32, f32), cup: (f32, f32)) -> Self {
        Course {
            name,
            par,
            tee: vec2(tee.0, tee.1),
            cup: vec2(cup.0, cup.1),
            walls: Vec::new(),
            bumpers: Vec::new(),
            waters: Vec::new(),
            bridges: Vec::new(),
            sands: Vec::new(),
            boosts: Vec::new(),
            sliders: Vec::new(),
            windmills: Vec::new(),
        }
        // Outer walls enclosing x 40..920, y 40..560.
        .wall(40.0, 40.0, 920.0, 40.0)
        .wall(920.0, 40.0, 920.0, 560.0)
        .wall(920.0, 560.0, 40.0, 560.0)
        .wall(40.0, 560.0, 40.0, 40.0)
    }

    fn wall(mut self, x1: f32, y1: f32, x2: f32, y2: f32) -> Self {
        self.walls.push(Wall { a: vec2(x1, y1), b: vec2(x2, y2) });
        self
    }

    fn bumper(mut self, x: f32, y: f32, r: f32) -> Self {
        self.bumpers.push(Bumper { pos: vec2(x, y), r });
        self
    }

    fn water(mut self, x: f32, y: f32, w: f32, h: f32) -> Self {
        self.waters.push(AreaRect { x, y, w, h });
        self
    }

    fn bridge(mut self, x: f32, y: f32, w: f32, h: f32) -> Self {
        self.bridges.push(AreaRect { x, y, w, h });
        self
    }

    fn sand(mut self, x: f32, y: f32, r: f32) -> Self {
        self.sands.push(Sand { pos: vec2(x, y), r });
        self
    }

    #[allow(clippy::too_many_arguments)]
    fn boost(mut self, x: f32, y: f32, w: f32, h: f32, dx: f32, dy: f32) -> Self {
        self.boosts.push(Boost {
            rect: AreaRect { x, y, w, h },
            dir: vec2(dx, dy).normalize_or_zero(),
        });
        self
    }

    #[allow(clippy::too_many_arguments)]
    fn slider(mut self, x: f32, y_base: f32, amp: f32, speed: f32, w: f32, h: f32) -> Self {
        self.sliders.push(Slider { x, y_base, amp, speed, w, h });
        self
    }

    fn windmill(mut self, x: f32, y: f32, len: f32, speed: f32, thick: f32) -> Self {
        self.windmills.push(Windmill { pos: vec2(x, y), len, speed, thick });
        self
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
}

/// All 9 holes, exactly as specified.
pub fn build_courses() -> Vec<Course> {
    vec![
        // H1
        Course::new("Warm-Up Terrace", 2, (140.0, 300.0), (810.0, 300.0))
            .wall(420.0, 120.0, 420.0, 240.0)
            .wall(560.0, 360.0, 560.0, 480.0),
        // H2
        Course::new("The Bank Shot", 2, (130.0, 470.0), (810.0, 150.0))
            .wall(280.0, 240.0, 920.0, 240.0)
            .wall(40.0, 40.0, 240.0, 240.0)
            .bumper(420.0, 150.0, 18.0),
        // H3
        Course::new("Sand & Brass", 3, (120.0, 300.0), (820.0, 300.0))
            .sand(380.0, 180.0, 70.0)
            .sand(380.0, 420.0, 70.0)
            .bumper(650.0, 230.0, 22.0)
            .bumper(650.0, 370.0, 22.0),
        // H4
        Course::new("Turquoise Split", 3, (130.0, 300.0), (820.0, 300.0))
            .wall(460.0, 40.0, 520.0, 110.0)
            .water(410.0, 120.0, 140.0, 440.0)
            .bridge(400.0, 270.0, 160.0, 60.0)
            .bumper(620.0, 170.0, 18.0),
        // H5
        Course::new("Courtyard Slider", 3, (130.0, 300.0), (820.0, 300.0))
            .wall(480.0, 40.0, 480.0, 160.0)
            .wall(480.0, 440.0, 480.0, 560.0)
            .sand(290.0, 300.0, 52.0)
            .slider(480.0, 300.0, 100.0, 1.8, 22.0, 110.0)
            .bumper(700.0, 180.0, 18.0)
            .bumper(700.0, 420.0, 18.0),
        // H6
        Course::new("Boost Alley", 3, (120.0, 470.0), (820.0, 460.0))
            .wall(280.0, 210.0, 280.0, 560.0)
            .wall(620.0, 210.0, 620.0, 560.0)
            .wall(720.0, 40.0, 920.0, 210.0)
            .water(280.0, 210.0, 340.0, 350.0)
            .boost(110.0, 250.0, 90.0, 130.0, 0.0, -1.0)
            .bumper(450.0, 120.0, 24.0),
        // H7
        Course::new("Double Island", 4, (120.0, 300.0), (830.0, 140.0))
            .water(220.0, 40.0, 150.0, 520.0)
            .water(640.0, 260.0, 280.0, 300.0)
            .bridge(210.0, 260.0, 170.0, 80.0)
            .bridge(630.0, 110.0, 90.0, 110.0)
            .boost(230.0, 270.0, 120.0, 60.0, 1.0, 0.0)
            .sand(510.0, 170.0, 50.0)
            .bumper(560.0, 300.0, 20.0)
            .wall(480.0, 420.0, 680.0, 560.0),
        // H8
        Course::new("Pinball Plaza", 4, (120.0, 300.0), (830.0, 300.0))
            .bumper(380.0, 300.0, 22.0)
            .bumper(500.0, 190.0, 22.0)
            .bumper(500.0, 410.0, 22.0)
            .bumper(620.0, 300.0, 22.0)
            .bumper(720.0, 180.0, 18.0)
            .water(40.0, 40.0, 160.0, 120.0)
            .water(40.0, 440.0, 160.0, 120.0)
            .water(760.0, 440.0, 160.0, 120.0),
        // H9
        Course::new("Grand Rooftop Finale", 5, (110.0, 300.0), (830.0, 300.0))
            .windmill(250.0, 300.0, 88.0, 1.5, 16.0)
            .boost(350.0, 270.0, 110.0, 60.0, 1.0, 0.0)
            .water(400.0, 40.0, 100.0, 180.0)
            .water(400.0, 380.0, 100.0, 180.0)
            .wall(540.0, 40.0, 540.0, 180.0)
            .wall(540.0, 420.0, 540.0, 560.0)
            .sand(650.0, 300.0, 42.0)
            .bumper(750.0, 220.0, 20.0)
            .bumper(750.0, 380.0, 20.0),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::*;
    use crate::physics::closest_point_on_segment;

    fn point_clear(c: &Course, p: Vec2) -> Result<(), String> {
        if p.x < 40.0 + WALL_HALF_THICK + BALL_RADIUS
            || p.x > 920.0 - WALL_HALF_THICK - BALL_RADIUS
            || p.y < 40.0 + WALL_HALF_THICK + BALL_RADIUS
            || p.y > 560.0 - WALL_HALF_THICK - BALL_RADIUS
        {
            return Err(format!("{p} outside playable area"));
        }
        for w in &c.walls {
            let q = closest_point_on_segment(p, w.a, w.b);
            if p.distance(q) < BALL_RADIUS + WALL_HALF_THICK {
                return Err(format!("{p} inside wall {w:?}"));
            }
        }
        for b in &c.bumpers {
            if p.distance(b.pos) < BALL_RADIUS + b.r {
                return Err(format!("{p} inside bumper {b:?}"));
            }
        }
        if c.in_water(p) {
            return Err(format!("{p} in water"));
        }
        for s in &c.sliders {
            if (p.x - s.x).abs() < s.w * 0.5 + BALL_RADIUS
                && (p.y - s.y_base).abs() < s.amp + s.h * 0.5 + BALL_RADIUS
            {
                return Err(format!("{p} in slider sweep"));
            }
        }
        for m in &c.windmills {
            if p.distance(m.pos) < m.len + m.thick * 0.5 + BALL_RADIUS {
                return Err(format!("{p} in windmill sweep"));
            }
        }
        Ok(())
    }

    #[test]
    fn nine_holes_with_correct_pars() {
        let c = build_courses();
        assert_eq!(c.len(), 9);
        let pars: Vec<u32> = c.iter().map(|h| h.par).collect();
        assert_eq!(pars, vec![2, 2, 3, 3, 3, 3, 4, 4, 5]);
        assert_eq!(pars.iter().sum::<u32>(), 29);
    }

    #[test]
    fn tees_and_cups_are_clear() {
        for (i, c) in build_courses().iter().enumerate() {
            point_clear(c, c.tee).unwrap_or_else(|e| panic!("hole {} tee: {e}", i + 1));
            point_clear(c, c.cup).unwrap_or_else(|e| panic!("hole {} cup: {e}", i + 1));
            assert!(!c.boosts.iter().any(|b| b.rect.contains(c.tee)), "hole {} tee on boost", i + 1);
        }
    }

    #[test]
    fn bridge_overrides_water() {
        let c = &build_courses()[3];
        assert!(!c.in_water(vec2(480.0, 300.0)), "bridge must win over water");
        assert!(c.in_water(vec2(480.0, 200.0)));
        assert!(c.in_water(vec2(480.0, 450.0)));
        assert!(!c.in_water(vec2(300.0, 300.0)));
    }
}
