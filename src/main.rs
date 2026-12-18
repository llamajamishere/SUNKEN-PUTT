#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

//! SUNKEN PUTT — top-down mini golf on a Mediterranean rooftop.
//! Window config, fixed-timestep loop (120 Hz with sub-stepping), state machine,
//! input handling and render orchestration.

mod audio;
mod constants;
mod course;
mod decor;
mod physics;
mod render;
mod save;
mod textures;

use std::collections::VecDeque;

use macroquad::prelude::*;

use crate::audio::{Sfx, SoundEngine};
use crate::constants::*;
use crate::course::{build_courses, layout_signature, Course};
use crate::physics::{Ball, PhysEvent};
use crate::render::{layout, Viewport};
use crate::save::SaveData;
use crate::textures::ProceduralTextures;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameState {
    Title,
    Aiming,
    Moving,
    Holed,
    Summary,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overlay {
    None,
    Paused,
    CourseSelect,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParticleKind {
    Confetti,
    Droplet,
    Dust,
    Spark,
    Streak,
    Ring,
}

#[derive(Clone, Debug)]
pub struct Particle {
    pub pos: Vec2,
    pub vel: Vec2,
    pub life: f32,
    pub max_life: f32,
    pub size: f32,
    pub color: Color,
    pub kind: ParticleKind,
    pub rot: f32,
    pub rot_speed: f32,
}

#[derive(Clone, Debug)]
pub struct Callout {
    pub text: String,
    pub pos: Vec2,
    pub life: f32,
    pub max_life: f32,
    pub color: Color,
}

pub struct Game {
    pub state: GameState,
    pub overlay: Overlay,
    pub courses: Vec<Course>,
    pub hole: usize,
    pub strokes: Vec<u32>,
    pub completed: Vec<bool>,
    pub ball: Ball,
    pub ball_scale: f32,
    pub pop_timer: f32,
    pub water_timer: Option<f32>,
    pub save: SaveData,
    pub audio: SoundEngine,
    pub tex: ProceduralTextures,

    /// Simulation clock (drives moving obstacles and animations).
    pub time: f32,
    pub shot_elapsed: f32,
    pub holed_timer: f32,

    pub dragging: bool,
    pub drag_start: Vec2,
    pub drag_current: Vec2,
    /// Previous shot (direction, power ratio) for the 25%-alpha tick.
    pub prev_shot: Option<(Vec2, f32)>,

    pub trail: VecDeque<Vec2>,
    trail_tick: u32,
    pub particles: Vec<Particle>,
    pub callouts: Vec<Callout>,
    pub shake: f32,
    pub bumper_anim: Vec<f32>,
    pub mover_anim: Vec<f32>,
    /// Swing amount (0..1) of each one-way gate flap.
    pub gate_anim: Vec<f32>,
    /// Glow of portal archways after a teleport.
    pub portal_flash: f32,
    pub flag_alpha: f32,
    /// Cached string-light spans per hole.
    pub lights: Vec<Vec<(Vec2, Vec2)>>,

    pub new_best_hole: bool,
    pub new_best_total: bool,
    demo_wait: f32,
    events: Vec<PhysEvent>,
    pub mouse: Vec2,
}

impl Default for Game {
    fn default() -> Self {
        Self::new()
    }
}

impl Game {
    pub fn new() -> Self {
        let courses = build_courses();
        let n = courses.len();
        let tee = courses[0].tee;
        let bumpers = courses[0].bumpers.len();
        let movers = courses[0].movers.len();
        let gates = courses[0].gates.len();
        let lights = courses.iter().map(|c| decor::string_lights(&c.turf, &c.decor)).collect();
        Game {
            state: GameState::Title,
            overlay: Overlay::None,
            save: SaveData::load_or_default(n, &layout_signature(&courses)),
            courses,
            hole: 0,
            strokes: vec![0; n],
            completed: vec![false; n],
            ball: Ball::new(tee),
            ball_scale: 1.0,
            pop_timer: 1.0,
            water_timer: None,
            audio: SoundEngine::new(),
            tex: ProceduralTextures::generate(),
            time: 0.0,
            shot_elapsed: 0.0,
            holed_timer: 0.0,
            dragging: false,
            drag_start: Vec2::ZERO,
            drag_current: Vec2::ZERO,
            prev_shot: None,
            trail: VecDeque::with_capacity(TRAIL_LEN + 1),
            trail_tick: 0,
            particles: Vec::with_capacity(512),
            callouts: Vec::new(),
            shake: 0.0,
            bumper_anim: vec![0.0; bumpers],
            mover_anim: vec![0.0; movers],
            gate_anim: vec![0.0; gates],
            portal_flash: 0.0,
            flag_alpha: 1.0,
            lights,
            new_best_hole: false,
            new_best_total: false,
            demo_wait: 0.8,
            events: Vec::with_capacity(32),
            mouse: Vec2::ZERO,
        }
    }

    pub fn course(&self) -> &Course {
        &self.courses[self.hole]
    }

    pub fn total_strokes(&self) -> u32 {
        self.strokes.iter().sum()
    }

    pub fn total_par(&self) -> u32 {
        self.courses.iter().map(|c| c.par).sum()
    }

    fn reset_hole_runtime(&mut self, index: usize) {
        self.hole = index.min(self.courses.len() - 1);
        let tee = self.courses[self.hole].tee;
        self.ball = Ball::new(tee);
        self.ball_scale = 1.0;
        self.pop_timer = 0.0;
        self.water_timer = None;
        self.shot_elapsed = 0.0;
        self.holed_timer = 0.0;
        self.dragging = false;
        self.prev_shot = None;
        self.trail.clear();
        self.bumper_anim = vec![0.0; self.courses[self.hole].bumpers.len()];
        self.mover_anim = vec![0.0; self.courses[self.hole].movers.len()];
        self.gate_anim = vec![0.0; self.courses[self.hole].gates.len()];
        self.portal_flash = 0.0;
        self.callouts.clear();
        self.new_best_hole = false;
        self.flag_alpha = 1.0;
    }

    pub fn load_hole(&mut self, index: usize) {
        self.reset_hole_runtime(index);
        self.strokes[self.hole] = 0;
        self.completed[self.hole] = false;
        self.state = GameState::Aiming;
        self.overlay = Overlay::None;
    }

    pub fn start_round(&mut self, from_hole: usize) {
        self.strokes.iter_mut().for_each(|s| *s = 0);
        self.completed.iter_mut().for_each(|c| *c = false);
        self.new_best_total = false;
        self.particles.clear();
        self.load_hole(from_hole);
    }

    pub fn go_title(&mut self) {
        self.reset_hole_runtime(0);
        self.state = GameState::Title;
        self.overlay = Overlay::None;
        self.demo_wait = 0.8;
        self.particles.clear();
    }

    pub fn advance_hole(&mut self) {
        if self.hole + 1 < self.courses.len() {
            self.load_hole(self.hole + 1);
        } else {
            self.go_summary();
        }
    }

    fn go_summary(&mut self) {
        self.state = GameState::Summary;
        self.overlay = Overlay::None;
        self.dragging = false;
        self.new_best_total = false;
        if self.completed.iter().all(|c| *c) {
            let total = self.total_strokes();
            self.new_best_total = self.save.record_total(total);
            if Medal::from_total(total) != Medal::None {
                self.spawn_confetti(vec2(480.0, 80.0), 120);
            }
        }
    }

    // -----------------------------------------------------------------------
    // Effects
    // -----------------------------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    fn spawn(&mut self, kind: ParticleKind, pos: Vec2, vel: Vec2, life: f32, size: f32, color: Color) {
        if self.particles.len() >= 900 {
            return;
        }
        self.particles.push(Particle {
            pos,
            vel,
            life,
            max_life: life,
            size,
            color,
            kind,
            rot: rand::gen_range(0.0, std::f32::consts::TAU),
            rot_speed: rand::gen_range(-8.0, 8.0),
        });
    }

    fn spawn_confetti(&mut self, at: Vec2, count: usize) {
        let colors = [0xE04F3E, 0xF7D774, 0x2BB3C0, 0xFFFFFF, 0x4ADE80, 0xFF6B4A];
        for i in 0..count {
            let a = rand::gen_range(-2.6f32, -0.5);
            let s = rand::gen_range(80.0, 300.0);
            let c = hex(colors[i % colors.len()]);
            self.spawn(ParticleKind::Confetti, at, vec2(a.cos() * s, a.sin() * s), rand::gen_range(1.2, 2.2), rand::gen_range(3.0, 6.0), c);
        }
    }

    fn callout(&mut self, text: &str, pos: Vec2, color: Color) {
        self.callouts.push(Callout { text: text.to_string(), pos, life: 1.3, max_life: 1.3, color });
    }

    fn handle_events(&mut self, events: &[PhysEvent], demo: bool) {
        let vol = if demo { 0.0 } else { 1.0 };
        for ev in events {
            match *ev {
                PhysEvent::WallHit { speed, .. } | PhysEvent::ObstacleHit { speed, .. } => {
                    self.audio.play(Sfx::Knock, vol * (speed / MAX_POWER).clamp(0.12, 1.0));
                }
                PhysEvent::BumperHit { index, pos, normal, speed } | PhysEvent::MoverHit { index, pos, normal, speed } => {
                    let anims = if matches!(ev, PhysEvent::MoverHit { .. }) { &mut self.mover_anim } else { &mut self.bumper_anim };
                    if let Some(a) = anims.get_mut(index) {
                        *a = 1.0;
                    }
                    for _ in 0..12 {
                        let ang = normal.y.atan2(normal.x) + rand::gen_range(-1.1, 1.1);
                        let s = rand::gen_range(60.0, 220.0);
                        let col = if rand::gen_range(0, 2) == 0 { hex(BUMPER_HIGHLIGHT) } else { hex(BUMPER_BRASS) };
                        self.spawn(ParticleKind::Spark, pos, vec2(ang.cos(), ang.sin()) * s, rand::gen_range(0.25, 0.5), 2.2, col);
                    }
                    self.audio.play(Sfx::Chime, vol * (0.35 + speed / MAX_POWER).min(1.0));
                    if !demo {
                        self.shake = 0.2;
                    }
                }
                PhysEvent::Sand { pos } => {
                    if rand::gen_range(0.0, 1.0) < 0.35 {
                        let v = vec2(rand::gen_range(-40.0, 40.0), rand::gen_range(-40.0, 40.0)) - self.ball.vel * 4.0;
                        self.spawn(ParticleKind::Dust, pos, v, rand::gen_range(0.3, 0.6), rand::gen_range(2.0, 4.0), hex(SAND_RIM));
                    }
                }
                PhysEvent::BoostEnter { pos } => {
                    if !demo {
                        self.callout("BOOST!", pos - vec2(0.0, 24.0), hex(BOOST_PAD));
                        self.audio.play(Sfx::Tick, 0.8);
                    }
                }
                PhysEvent::Boosting { pos, dir } => {
                    if rand::gen_range(0.0, 1.0) < 0.5 {
                        let perp = vec2(-dir.y, dir.x) * rand::gen_range(-9.0, 9.0);
                        self.spawn(ParticleKind::Streak, pos + perp, -dir * rand::gen_range(120.0, 220.0), 0.28, 2.0, WHITE);
                    }
                }
                PhysEvent::Water { pos } => {
                    self.audio.play(Sfx::Splash, vol);
                    for k in 0..3 {
                        self.spawn(ParticleKind::Ring, pos, Vec2::ZERO, 0.7 + k as f32 * 0.25, 6.0 + k as f32 * 4.0, hex(WATER_RIPPLE));
                    }
                    for _ in 0..20 {
                        let a = rand::gen_range(0.0, std::f32::consts::TAU);
                        let s = rand::gen_range(60.0, 200.0);
                        self.spawn(ParticleKind::Droplet, pos, vec2(a.cos(), a.sin()) * s, rand::gen_range(0.4, 0.8), rand::gen_range(2.0, 3.5), hex(WATER_RIPPLE));
                    }
                    self.ball.vel = Vec2::ZERO;
                    self.water_timer = Some(WATER_PAUSE);
                    if !demo {
                        self.strokes[self.hole] += 1;
                        self.callout("+1 WATER", pos - vec2(0.0, 22.0), hex(WATER_RIPPLE));
                    }
                }
                PhysEvent::GateSwing { index } => {
                    if let Some(a) = self.gate_anim.get_mut(index) {
                        if *a < 0.5 {
                            self.audio.play(Sfx::Flap, vol * 0.8);
                        }
                        *a = 1.0;
                    }
                }
                PhysEvent::Teleport { from, to } => {
                    self.audio.play(Sfx::Warp, vol * 0.9);
                    self.portal_flash = 1.0;
                    self.trail.clear();
                    for at in [from, to] {
                        for k in 0..2 {
                            self.spawn(ParticleKind::Ring, at, Vec2::ZERO, 0.5 + k as f32 * 0.2, 8.0 + k as f32 * 6.0, hex(PORTAL_STONE));
                        }
                        for _ in 0..14 {
                            let a = rand::gen_range(0.0, std::f32::consts::TAU);
                            let sp = rand::gen_range(40.0, 140.0);
                            self.spawn(ParticleKind::Spark, at, vec2(a.cos(), a.sin()) * sp, rand::gen_range(0.3, 0.6), 2.0, hex(BUMPER_HIGHLIGHT));
                        }
                    }
                    if !demo {
                        self.callout("WHOOSH!", to - vec2(0.0, 30.0), hex(BUMPER_HIGHLIGHT));
                    }
                }
                PhysEvent::CupLip { .. } => {
                    self.audio.play(Sfx::Clack, vol * 0.8);
                }
                PhysEvent::Holed => {
                    self.audio.play(Sfx::HoleArpeggio, vol);
                    let cup = self.course().cup;
                    self.spawn_confetti(cup, if demo { 30 } else { 90 });
                    self.holed_timer = 0.0;
                    if demo {
                        self.state = GameState::Title;
                    } else {
                        self.state = GameState::Holed;
                        self.completed[self.hole] = true;
                        let s = self.strokes[self.hole];
                        self.new_best_hole = self.save.record_hole_best(self.hole, s);
                        if self.ball.wall_hits > 0 {
                            self.callout("NICE BANK!", cup - vec2(0.0, 40.0), hex(BUMPER_HIGHLIGHT));
                        }
                    }
                    self.ball.vel = Vec2::ZERO;
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // Simulation (fixed step)
    // -----------------------------------------------------------------------

    /// Runs the ball simulation for one fixed tick. Returns true if the ball was holed.
    fn simulate_ball_tick(&mut self, dt: f32, demo: bool) -> bool {
        if let Some(t) = self.water_timer.as_mut() {
            *t -= dt;
            if *t <= 0.0 {
                self.water_timer = None;
                self.ball.pos = self.ball.last_safe_pos;
                self.ball.vel = Vec2::ZERO;
                self.ball.in_cup_zone = false;
                self.ball.in_boost = false;
                self.pop_timer = 0.0;
                self.trail.clear();
                self.shot_elapsed = 0.0;
                if !demo {
                    self.state = GameState::Aiming;
                }
            }
            return false;
        }

        self.shot_elapsed += dt;
        let n = physics::sub_steps_for(self.ball.speed());
        let sub_dt = dt / n as f32;
        let mut holed = false;
        for _ in 0..n {
            let mut events = std::mem::take(&mut self.events);
            events.clear();
            physics::step_ball(&mut self.ball, &self.courses[self.hole], self.time, sub_dt, &mut events);
            self.handle_events(&events, demo);
            holed = events.contains(&PhysEvent::Holed);
            let water = self.water_timer.is_some();
            self.events = events;
            if holed || water {
                break;
            }
        }

        self.trail_tick += 1;
        if self.trail_tick.is_multiple_of(3) && self.water_timer.is_none() && !holed {
            self.trail.push_back(self.ball.pos);
            while self.trail.len() > TRAIL_LEN {
                self.trail.pop_front();
            }
        }

        if !holed && self.water_timer.is_none() {
            // Stop threshold, or the 10 s anti-stuck safety valve.
            if self.ball.speed() < STOP_THRESHOLD || self.shot_elapsed >= MAX_SHOT_TIME {
                self.ball.vel = Vec2::ZERO;
                self.shot_elapsed = 0.0;
                if !demo {
                    self.state = GameState::Aiming;
                }
            }
        }
        holed
    }

    fn update_demo(&mut self, dt: f32) {
        if self.holed_timer > 0.0 || self.ball_scale < 1.0 {
            // Demo ball dropping into the cup.
            self.animate_holed(dt);
            if self.holed_timer >= HOLED_ANIM_TIME + 1.0 {
                let tee = self.course().tee;
                self.ball = Ball::new(tee);
                self.ball_scale = 1.0;
                self.pop_timer = 0.0;
                self.holed_timer = 0.0;
                self.trail.clear();
                self.demo_wait = 0.9;
            }
            return;
        }
        let moving = self.ball.speed() > 0.0 || self.water_timer.is_some();
        if moving {
            if self.simulate_ball_tick(dt, true) {
                self.holed_timer = 1e-4;
            }
            return;
        }
        self.demo_wait -= dt;
        if self.demo_wait <= 0.0 {
            let (dir, dist) = demo_aim(self.course(), self.ball.pos, self.time);
            let ang = rand::gen_range(-0.03f32, 0.03);
            let (s, co) = ang.sin_cos();
            let d = vec2(dir.x * co - dir.y * s, dir.x * s + dir.y * co);
            // Enough pace to roll a little past the target (turf decay), with some variety.
            let power = ((dist + 40.0) * (1.0 - FRICTION_TURF) + STOP_THRESHOLD) * rand::gen_range(1.0, 1.25);
            let power = power.clamp(3.0, MAX_POWER);
            self.ball.last_safe_pos = self.ball.pos;
            self.ball.vel = d * power;
            self.ball.wall_hits = 0;
            self.shot_elapsed = 0.0;
            self.trail.clear();
            self.demo_wait = 1.2;
        }
    }

    fn animate_holed(&mut self, dt: f32) {
        self.holed_timer += dt;
        let cup = self.course().cup;
        let k = 1.0 - (1.0 - CAPTURE_PULL).powf(dt * 60.0);
        self.ball.pos += (cup - self.ball.pos) * k;
        self.ball_scale = (1.0 - self.holed_timer / HOLED_ANIM_TIME).clamp(0.0, 1.0);
    }

    fn fixed_update(&mut self, dt: f32) {
        let frozen = self.overlay != Overlay::None && self.state != GameState::Title;
        if frozen {
            return;
        }
        self.time += dt;

        match self.state {
            GameState::Title => self.update_demo(dt),
            GameState::Aiming => {
                if physics::resolve_resting_contacts(&mut self.ball, &self.courses[self.hole], self.time) {
                    self.dragging = false;
                    self.shot_elapsed = 0.0;
                    self.state = GameState::Moving;
                }
            }
            GameState::Moving => {
                self.simulate_ball_tick(dt, false);
            }
            GameState::Holed => self.animate_holed(dt),
            GameState::Summary => {}
        }

        // Effects.
        self.pop_timer = (self.pop_timer + dt).min(1.0);
        self.shake = (self.shake - dt).max(0.0);
        for a in self.bumper_anim.iter_mut().chain(self.mover_anim.iter_mut()) {
            *a = (*a - dt * 5.0).max(0.0);
        }
        for a in &mut self.gate_anim {
            *a = (*a - dt * 2.2).max(0.0);
        }
        self.portal_flash = (self.portal_flash - dt * 1.5).max(0.0);
        for p in &mut self.particles {
            p.life -= dt;
            p.pos += p.vel * dt;
            p.rot += p.rot_speed * dt;
            match p.kind {
                ParticleKind::Confetti => {
                    p.vel.y += 260.0 * dt;
                    p.vel *= 0.985f32.powf(dt * 60.0);
                }
                ParticleKind::Droplet => p.vel.y += 420.0 * dt,
                ParticleKind::Dust | ParticleKind::Spark | ParticleKind::Streak => {
                    p.vel *= 0.9f32.powf(dt * 60.0);
                }
                ParticleKind::Ring => p.size += 40.0 * dt,
            }
        }
        self.particles.retain(|p| p.life > 0.0);
        for c in &mut self.callouts {
            c.life -= dt;
            c.pos.y -= 28.0 * dt;
        }
        self.callouts.retain(|c| c.life > 0.0);

        // Flag fades to 30% when the ball is within 50 px of the cup.
        let near = self.ball.pos.distance(self.course().cup) < FLAG_FADE_DIST;
        let target = if near { FLAG_FADE_ALPHA } else { 1.0 };
        let k = 1.0 - 0.0005f32.powf(dt);
        self.flag_alpha += (target - self.flag_alpha) * k;
    }

    // -----------------------------------------------------------------------
    // Input (per frame)
    // -----------------------------------------------------------------------

    fn in_play(&self) -> bool {
        matches!(self.state, GameState::Aiming | GameState::Moving | GameState::Holed)
    }

    fn click(&mut self) {
        self.audio.play(Sfx::Tick, 0.7);
    }

    fn handle_hotkeys(&mut self) {
        if is_key_pressed(KeyCode::M) {
            self.audio.toggle_mute();
            self.click();
        }
        if is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::P) {
            if self.state == GameState::Title {
                if self.overlay == Overlay::CourseSelect {
                    self.overlay = Overlay::None;
                }
            } else if self.in_play() {
                self.overlay = match self.overlay {
                    Overlay::None => Overlay::Paused,
                    Overlay::Paused => Overlay::None,
                    Overlay::CourseSelect => Overlay::Paused,
                };
                self.dragging = false;
            }
            self.click();
        }
        if is_key_pressed(KeyCode::R) && self.in_play() {
            let h = self.hole;
            self.load_hole(h);
            self.click();
        }
        if is_key_pressed(KeyCode::N) && self.in_play() {
            self.overlay = Overlay::None;
            self.advance_hole();
            self.click();
        }
    }

    fn handle_mouse(&mut self) {
        let m = self.mouse;
        let pressed = is_mouse_button_pressed(MouseButton::Left);

        // Overlays capture all clicks.
        match self.overlay {
            Overlay::Paused => {
                if pressed {
                    if layout::pause_resume().contains(m) {
                        self.overlay = Overlay::None;
                        self.click();
                    } else if layout::pause_restart().contains(m) {
                        let h = self.hole;
                        self.load_hole(h);
                        self.click();
                    } else if layout::pause_courses().contains(m) {
                        self.overlay = Overlay::CourseSelect;
                        self.click();
                    } else if layout::pause_menu().contains(m) {
                        self.go_title();
                        self.click();
                    }
                }
                return;
            }
            Overlay::CourseSelect => {
                if pressed {
                    if layout::course_back().contains(m) {
                        self.overlay = if self.state == GameState::Title { Overlay::None } else { Overlay::Paused };
                        self.click();
                        return;
                    }
                    for i in 0..self.courses.len() {
                        if layout::course_card(i).contains(m) {
                            if self.state == GameState::Title {
                                self.start_round(i);
                            } else {
                                self.load_hole(i);
                            }
                            self.click();
                            return;
                        }
                    }
                }
                return;
            }
            Overlay::None => {}
        }

        match self.state {
            GameState::Title => {
                if pressed {
                    if layout::title_play().contains(m) {
                        self.start_round(0);
                        self.click();
                    } else if layout::title_courses().contains(m) {
                        self.overlay = Overlay::CourseSelect;
                        self.click();
                    }
                }
            }
            GameState::Aiming => {
                if pressed {
                    self.dragging = true;
                    self.drag_start = m;
                    self.drag_current = m;
                }
                if self.dragging && is_mouse_button_down(MouseButton::Left) {
                    self.drag_current = m;
                }
                if self.dragging && is_mouse_button_released(MouseButton::Left) {
                    self.drag_current = m;
                    self.dragging = false;
                    if let Some((dir, ratio)) = shot_from_drag(self.drag_start, self.drag_current) {
                        self.take_shot(dir, ratio);
                    }
                }
            }
            GameState::Moving => {
                self.dragging = false;
            }
            GameState::Holed => {
                // NEXT HOLE button or click anywhere (after the drop animation starts).
                if pressed && (self.holed_timer > 0.25 || layout::next_hole().contains(m)) {
                    self.click();
                    self.advance_hole();
                }
            }
            GameState::Summary => {
                if pressed {
                    if layout::play_again().contains(m) {
                        self.start_round(0);
                        self.click();
                    } else if layout::summary_menu().contains(m) {
                        self.go_title();
                        self.click();
                    }
                }
            }
        }
    }

    fn take_shot(&mut self, dir: Vec2, ratio: f32) {
        self.ball.last_safe_pos = self.ball.pos;
        self.ball.vel = dir * ratio * MAX_POWER;
        self.ball.wall_hits = 0;
        self.ball.in_cup_zone = false;
        self.prev_shot = Some((dir, ratio));
        self.strokes[self.hole] += 1;
        self.shot_elapsed = 0.0;
        self.trail.clear();
        self.state = GameState::Moving;
        self.audio.play(Sfx::Putt, 0.35 + 0.65 * ratio);
    }
}

/// Demo-ball aiming: the furthest route waypoint with a clear line of sight (falls back to the
/// nearest one). Returns (direction, distance).
fn demo_aim(c: &Course, from: Vec2, t: f32) -> (Vec2, f32) {
    if c.route.is_empty() {
        let to = c.cup - from;
        return (to.normalize_or_zero(), to.length());
    }
    // Start from the waypoint closest to the ball so a ball that already progressed keeps going.
    let start = c
        .route
        .iter()
        .enumerate()
        .min_by(|a, b| a.1.distance(from).total_cmp(&b.1.distance(from)))
        .map(|(i, _)| i)
        .unwrap_or(0);
    let next = if c.route[start].distance(from) < 30.0 { (start + 1).min(c.route.len() - 1) } else { start };
    let mut target = c.route[next];
    for &wp in c.route.iter().skip(start) {
        let to = wp - from;
        let len = to.length();
        if len < 1.0 {
            continue;
        }
        let blocked = physics::circle_cast(c, t, from, to, len).is_some() || c.in_water(from.lerp(wp, 0.5));
        if blocked {
            break;
        }
        target = wp;
    }
    let to = target - from;
    (to.normalize_or_zero(), to.length())
}

/// Converts a drag into a shot. Shot vector = drag_start - drag_current, clamped to
/// MAX_DRAG_DIST. Returns None inside the 12 px cancel deadzone.
pub fn shot_from_drag(start: Vec2, current: Vec2) -> Option<(Vec2, f32)> {
    let pull = start - current;
    let dist = pull.length();
    if dist < CANCEL_DEADZONE {
        return None;
    }
    Some((pull / dist, (dist / MAX_DRAG_DIST).min(1.0)))
}

/// Saves the current back buffer as PNG (opaque alpha).
fn save_screenshot(path: &str) {
    let mut img = get_screen_data();
    for px in img.bytes.chunks_mut(4) {
        px[3] = 255;
    }
    img.export_png(path);
}

fn window_conf() -> Conf {
    Conf {
        window_title: "SUNKEN PUTT".to_owned(),
        window_width: LOGICAL_W as i32,
        window_height: LOGICAL_H as i32,
        window_resizable: true,
        high_dpi: false,
        sample_count: 4,
        ..Default::default()
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    rand::srand((macroquad::miniquad::date::now() * 1000.0) as u64);
    let mut game = Game::new();
    let mut accumulator = 0.0f32;
    // Screenshot mode (used to document the holes): SUNKEN_PUTT_SHOT=1..9 | title | select,
    // SUNKEN_PUTT_SHOT_PATH=out.png. Renders ~1.5 s of play, saves a PNG and exits.
    let shot = std::env::var("SUNKEN_PUTT_SHOT").ok();
    let shot_path = std::env::var("SUNKEN_PUTT_SHOT_PATH").unwrap_or_else(|_| "sunken_putt_shot.png".to_string());
    match shot.as_deref() {
        Some("title") | None => {}
        Some("select") => game.overlay = Overlay::CourseSelect,
        Some(n) => {
            if let Ok(h) = n.parse::<usize>() {
                game.load_hole(h.clamp(1, game.courses.len()) - 1);
            }
        }
    }
    let mut shot_frames = 0u32;
    // Optional: SUNKEN_PUTT_SHOT_FIRE="deg,ratio" fires a putt at the start (to capture motion),
    // SUNKEN_PUTT_SHOT_FRAMES sets when the capture happens (default 90 frames).
    let fire = std::env::var("SUNKEN_PUTT_SHOT_FIRE").ok().and_then(|v| {
        let (a, r) = v.split_once(',')?;
        Some((a.trim().parse::<f32>().ok()?, r.trim().parse::<f32>().ok()?))
    });
    let capture_at = std::env::var("SUNKEN_PUTT_SHOT_FRAMES").ok().and_then(|v| v.parse::<u32>().ok()).unwrap_or(90);

    loop {
        let frame_dt = get_frame_time().min(0.1);
        let vp = Viewport::compute(screen_width(), screen_height());
        let (mx, my) = mouse_position();
        game.mouse = vp.screen_to_world(vec2(mx, my));

        game.handle_hotkeys();
        game.handle_mouse();

        accumulator += frame_dt;
        let mut ticks = 0;
        while accumulator >= FIXED_DT && ticks < 24 {
            game.fixed_update(FIXED_DT);
            accumulator -= FIXED_DT;
            ticks += 1;
        }
        if ticks == 24 {
            accumulator = 0.0;
        }

        render::draw_frame(&game, &vp);
        if shot.is_some() {
            shot_frames += 1;
            if shot_frames == 2 {
                if let Some((deg, ratio)) = fire {
                    let a = deg.to_radians();
                    game.take_shot(vec2(a.cos(), a.sin()), ratio.clamp(0.0, 1.0));
                }
            }
            if shot_frames == capture_at {
                save_screenshot(&shot_path);
                return;
            }
        }
        next_frame().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_deadzone_and_clamp() {
        assert!(shot_from_drag(vec2(100.0, 100.0), vec2(108.0, 104.0)).is_none());
        let (dir, r) = shot_from_drag(vec2(100.0, 100.0), vec2(100.0, 400.0)).unwrap();
        assert!((dir - vec2(0.0, -1.0)).length() < 1e-5);
        assert_eq!(r, 1.0);
        let (_, r2) = shot_from_drag(vec2(0.0, 0.0), vec2(75.0, 0.0)).unwrap();
        assert!((r2 - 0.5).abs() < 1e-5);
    }
}
