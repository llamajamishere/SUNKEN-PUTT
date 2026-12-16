//! Procedural PCM synthesis and a fail-safe SoundEngine (rodio 0.23).
//!
//! If no audio device can be opened, the engine silently becomes a no-op.

use std::num::NonZero;
use std::time::{Duration, Instant};

use rodio::buffer::SamplesBuffer;
use rodio::{DeviceSinkBuilder, MixerDeviceSink, Source};

pub const SAMPLE_RATE: u32 = 44_100;

/// Deterministic noise generator for synthesis.
struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

fn samples_for(seconds: f32) -> usize {
    (seconds * SAMPLE_RATE as f32) as usize
}

fn normalize(mut v: Vec<f32>, peak: f32) -> Vec<f32> {
    let m = v.iter().fold(0.0f32, |a, s| a.max(s.abs()));
    if m > 1e-6 {
        let k = peak / m;
        v.iter_mut().for_each(|s| *s *= k);
    }
    v
}

/// Low "thump" of the putter face: falling sine plus a short click.
pub fn synth_putt() -> Vec<f32> {
    let n = samples_for(0.16);
    let mut noise = Noise(0xACE1);
    let mut phase = 0.0f32;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / SAMPLE_RATE as f32;
        let freq = 60.0 + 120.0 * (-t * 40.0).exp();
        phase += std::f32::consts::TAU * freq / SAMPLE_RATE as f32;
        let body = phase.sin() * (-t * 28.0).exp();
        let click = noise.next() * (-t * 400.0).exp() * 0.5;
        out.push(body + click);
    }
    normalize(out, 0.9)
}

/// Woody knock against limestone walls.
pub fn synth_knock() -> Vec<f32> {
    let n = samples_for(0.10);
    let mut noise = Noise(0xBEEF);
    let tau = std::f32::consts::TAU;
    let out = (0..n)
        .map(|i| {
            let t = i as f32 / SAMPLE_RATE as f32;
            let env = (-t * 55.0).exp();
            let tone = (tau * 330.0 * t).sin() * 0.7 + (tau * 760.0 * t).sin() * 0.35 + (tau * 1450.0 * t).sin() * 0.12;
            tone * env + noise.next() * (-t * 260.0).exp() * 0.4
        })
        .collect();
    normalize(out, 0.85)
}

/// Bright brass chime with inharmonic partials.
pub fn synth_chime() -> Vec<f32> {
    let n = samples_for(0.7);
    let tau = std::f32::consts::TAU;
    let partials = [(1046.5f32, 1.0f32, 5.0f32), (1568.0, 0.55, 7.0), (2637.0, 0.35, 10.0), (3520.0, 0.18, 14.0)];
    let out = (0..n)
        .map(|i| {
            let t = i as f32 / SAMPLE_RATE as f32;
            let attack = (t * 400.0).min(1.0);
            partials.iter().map(|(f, a, d)| (tau * f * t).sin() * a * (-t * d).exp()).sum::<f32>() * attack
        })
        .collect();
    normalize(out, 0.7)
}

/// Water splash: band-limited noise with a bubbly tail.
pub fn synth_splash() -> Vec<f32> {
    let n = samples_for(0.6);
    let mut noise = Noise(0x5EED);
    let tau = std::f32::consts::TAU;
    let mut lp = 0.0f32;
    let mut lp2 = 0.0f32;
    let out = (0..n)
        .map(|i| {
            let t = i as f32 / SAMPLE_RATE as f32;
            let w = noise.next();
            lp += (w - lp) * 0.35;
            lp2 += (lp - lp2) * 0.5;
            let hp = lp - lp2 * 0.6;
            let env = (t * 60.0).min(1.0) * (-t * 7.0).exp();
            let bubble = (tau * (380.0 + 220.0 * (t * 31.0).sin()) * t).sin() * (-t * 9.0).exp() * 0.25;
            hp * env + bubble * (t * 20.0).min(1.0)
        })
        .collect();
    normalize(out, 0.8)
}

/// Hollow plastic cup clack.
pub fn synth_clack() -> Vec<f32> {
    let n = samples_for(0.14);
    let mut noise = Noise(0xC1AC);
    let tau = std::f32::consts::TAU;
    let out = (0..n)
        .map(|i| {
            let t = i as f32 / SAMPLE_RATE as f32;
            let env = (-t * 38.0).exp();
            let tone = (tau * 520.0 * t).sin() * 0.6 + (tau * 1180.0 * t).sin() * 0.4 + (tau * 1960.0 * t).sin() * 0.2;
            tone * env + noise.next() * (-t * 300.0).exp() * 0.5
        })
        .collect();
    normalize(out, 0.85)
}

/// Clack followed by a C5-E5-G5-C6 arpeggio.
pub fn synth_hole_arpeggio() -> Vec<f32> {
    let tau = std::f32::consts::TAU;
    let notes = [523.25f32, 659.25, 783.99, 1046.50];
    let step = 0.11f32;
    let start = 0.12f32;
    let total = start + step * notes.len() as f32 + 0.5;
    let n = samples_for(total);
    let clack = synth_clack();
    let mut out = vec![0.0f32; n];
    for (i, s) in clack.iter().enumerate() {
        out[i] += s * 0.8;
    }
    for (k, f) in notes.iter().enumerate() {
        let off = samples_for(start + step * k as f32);
        let len = samples_for(0.55);
        for i in 0..len {
            if off + i >= n {
                break;
            }
            let t = i as f32 / SAMPLE_RATE as f32;
            let env = (t * 300.0).min(1.0) * (-t * 6.0).exp();
            // Soft square-ish marimba tone.
            let v = (tau * f * t).sin() + (tau * f * 2.0 * t).sin() * 0.3 + (tau * f * 3.0 * t).sin() * 0.12;
            out[off + i] += v * env * 0.45;
        }
    }
    normalize(out, 0.85)
}

/// Short UI tick.
pub fn synth_tick() -> Vec<f32> {
    let n = samples_for(0.035);
    let tau = std::f32::consts::TAU;
    let out = (0..n)
        .map(|i| {
            let t = i as f32 / SAMPLE_RATE as f32;
            (tau * 1900.0 * t).sin() * (-t * 140.0).exp()
        })
        .collect();
    normalize(out, 0.5)
}

/// Portal shimmer: rising glissando with a soft chorus.
pub fn synth_warp() -> Vec<f32> {
    let n = samples_for(0.45);
    let tau = std::f32::consts::TAU;
    let (mut p1, mut p2) = (0.0f32, 0.0f32);
    let out = (0..n)
        .map(|i| {
            let t = i as f32 / SAMPLE_RATE as f32;
            let f = 300.0 + 1500.0 * (t / 0.45).powf(1.6);
            p1 += tau * f / SAMPLE_RATE as f32;
            p2 += tau * f * 1.503 / SAMPLE_RATE as f32;
            let env = (t * 80.0).min(1.0) * (1.0 - t / 0.45).max(0.0);
            (p1.sin() + p2.sin() * 0.4 + (p1 * 2.0).sin() * 0.15) * env
        })
        .collect();
    normalize(out, 0.6)
}

/// Wooden flap swinging on its hinge.
pub fn synth_flap() -> Vec<f32> {
    let n = samples_for(0.12);
    let mut noise = Noise(0xF1A9);
    let tau = std::f32::consts::TAU;
    let out = (0..n)
        .map(|i| {
            let t = i as f32 / SAMPLE_RATE as f32;
            let tone = (tau * 210.0 * t).sin() * (-t * 30.0).exp() + (tau * 470.0 * t).sin() * 0.4 * (-t * 45.0).exp();
            tone + noise.next() * (-t * 120.0).exp() * 0.3
        })
        .collect();
    normalize(out, 0.7)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sfx {
    Putt,
    Knock,
    Chime,
    Splash,
    Clack,
    HoleArpeggio,
    Tick,
    Warp,
    Flap,
}

const SFX_COUNT: usize = 9;

impl Sfx {
    fn index(self) -> usize {
        match self {
            Sfx::Putt => 0,
            Sfx::Knock => 1,
            Sfx::Chime => 2,
            Sfx::Splash => 3,
            Sfx::Clack => 4,
            Sfx::HoleArpeggio => 5,
            Sfx::Tick => 6,
            Sfx::Warp => 7,
            Sfx::Flap => 8,
        }
    }

    /// Minimum spacing between repeats of the same sound.
    fn min_gap(self) -> Duration {
        match self {
            Sfx::Knock | Sfx::Chime | Sfx::Clack => Duration::from_millis(45),
            Sfx::Tick => Duration::from_millis(20),
            Sfx::Flap => Duration::from_millis(250),
            _ => Duration::from_millis(0),
        }
    }
}

pub struct SoundEngine {
    sink: Option<MixerDeviceSink>,
    buffers: Vec<SamplesBuffer>,
    last_played: [Option<Instant>; SFX_COUNT],
    pub muted: bool,
}

impl SoundEngine {
    /// Opens the default output device; falls back to a silent no-op engine on any failure.
    pub fn new() -> Self {
        let sink = std::panic::catch_unwind(DeviceSinkBuilder::open_default_sink)
            .ok()
            .and_then(|r| r.ok())
            .map(|mut s| {
                s.log_on_drop(false);
                s
            });
        Self::with_sink(sink)
    }

    /// Silent engine (used when audio is unavailable, and in tests).
    #[cfg(test)]
    pub fn silent() -> Self {
        Self::with_sink(None)
    }

    fn with_sink(sink: Option<MixerDeviceSink>) -> Self {
        let channels = NonZero::new(1u16).expect("non-zero");
        let rate = NonZero::new(SAMPLE_RATE).expect("non-zero");
        let raw = [
            synth_putt(),
            synth_knock(),
            synth_chime(),
            synth_splash(),
            synth_clack(),
            synth_hole_arpeggio(),
            synth_tick(),
            synth_warp(),
            synth_flap(),
        ];
        let buffers = raw.into_iter().map(|v| SamplesBuffer::new(channels, rate, v)).collect();
        SoundEngine { sink, buffers, last_played: [None; SFX_COUNT], muted: false }
    }

    pub fn available(&self) -> bool {
        self.sink.is_some()
    }

    pub fn toggle_mute(&mut self) {
        self.muted = !self.muted;
    }

    /// Plays a sound at `volume` (0..1). Never panics; silently ignored when muted/unavailable.
    pub fn play(&mut self, sfx: Sfx, volume: f32) {
        if self.muted || volume <= 0.0 {
            return;
        }
        let Some(sink) = self.sink.as_ref() else {
            return;
        };
        let idx = sfx.index();
        let now = Instant::now();
        if let Some(prev) = self.last_played[idx] {
            if now.duration_since(prev) < sfx.min_gap() {
                return;
            }
        }
        self.last_played[idx] = Some(now);
        let src = self.buffers[idx].clone().amplify(volume.clamp(0.0, 1.0));
        sink.mixer().add(src);
    }
}

impl Default for SoundEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synths_are_finite_and_bounded() {
        for v in [synth_putt(), synth_knock(), synth_chime(), synth_splash(), synth_clack(), synth_hole_arpeggio(), synth_tick(), synth_warp(), synth_flap()] {
            assert!(!v.is_empty());
            assert!(v.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        }
    }

    #[test]
    fn silent_engine_never_panics() {
        let mut e = SoundEngine::silent();
        assert!(!e.available());
        e.play(Sfx::Chime, 1.0);
        e.toggle_mute();
        e.play(Sfx::Putt, 0.5);
        assert!(e.muted);
    }
}
