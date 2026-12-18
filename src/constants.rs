//! Palette, physics constants, score labels and medal thresholds.

use macroquad::prelude::Color;

// ---------------------------------------------------------------------------
// Logical space & timing
// ---------------------------------------------------------------------------
pub const LOGICAL_W: f32 = 960.0;
pub const LOGICAL_H: f32 = 600.0;
pub const FIXED_DT: f32 = 1.0 / 120.0;
pub const MAX_SUB_STEPS: u32 = 4;
pub const SUB_STEP_SPEED: f32 = 8.0;

// ---------------------------------------------------------------------------
// Physics (velocities are px per 1/60 s frame; scale with dt * 60)
// ---------------------------------------------------------------------------
pub const BALL_RADIUS: f32 = 10.0;
pub const HOLE_RADIUS: f32 = 14.0;
pub const WALL_HALF_THICK: f32 = 8.0;
pub const MAX_POWER: f32 = 16.5;
pub const MAX_DRAG_DIST: f32 = 150.0;
pub const FRICTION_TURF: f32 = 0.985;
pub const FRICTION_SAND: f32 = 0.915;
pub const WALL_RESTITUTION: f32 = 0.78;
pub const BUMPER_RESTITUTION: f32 = 1.25;
pub const STOP_THRESHOLD: f32 = 0.08;
pub const CAPTURE_MAX_SPEED: f32 = 7.5;
pub const CAPTURE_PULL: f32 = 0.28;
pub const BOOST_ACCEL: f32 = 0.85;
pub const MAX_SHOT_TIME: f32 = 10.0;

// New obstacle types (v5 course redesign).
pub const FRICTION_ICE: f32 = 0.996;
pub const SLOPE_ACCEL: f32 = 0.035;
pub const PORTAL_RADIUS: f32 = 22.0;
pub const GATE_HALF_THICK: f32 = 5.0;
#[cfg(test)]
pub const MIN_ROUTE_CLEARANCE: f32 = 25.0;

pub const CANCEL_DEADZONE: f32 = 12.0;
pub const CUP_DEFLECT_DEG: f32 = 8.0;
pub const BUMPER_SPRING_SCALE: f32 = 1.18;
pub const SCREEN_SHAKE_PX: f32 = 3.0;
pub const WATER_PAUSE: f32 = 0.6;
pub const HOLED_ANIM_TIME: f32 = 0.45;
pub const FLAG_FADE_DIST: f32 = 50.0;
pub const FLAG_FADE_ALPHA: f32 = 0.30;
pub const WALL_FRONT_DEPTH: f32 = 12.0;
pub const SHADOW_OFFSET_X: f32 = 6.0;
pub const SHADOW_OFFSET_Y: f32 = 8.0;
pub const TRAIL_LEN: usize = 10;

// ---------------------------------------------------------------------------
// Palette
// ---------------------------------------------------------------------------
pub fn hex(c: u32) -> Color {
    Color::from_hex(c)
}

pub fn with_alpha(c: Color, a: f32) -> Color {
    Color::new(c.r, c.g, c.b, a)
}

pub const TURF_PRIMARY: u32 = 0x2E8B57;
pub const TURF_STRIPE: u32 = 0x369E63;
pub const TURF_FRINGE: u32 = 0x1F603B;
pub const WALL_TOP: u32 = 0xF4EFE6;
pub const WALL_FRONT: u32 = 0xC8BFA8;
pub const WALL_OUTLINE: u32 = 0xB5AA92;
pub const BUMPER_BRASS: u32 = 0xD4A037;
pub const BUMPER_HIGHLIGHT: u32 = 0xF7D774;
pub const BUMPER_RIM: u32 = 0x8C6514;
pub const WATER_SURFACE: u32 = 0x2BB3C0;
pub const WATER_DEEP: u32 = 0x167D8A;
pub const WATER_RIPPLE: u32 = 0xA6F0F5;
pub const SAND: u32 = 0xE8D19A;
pub const SAND_RIM: u32 = 0xCBB073;
pub const BOOST_PAD: u32 = 0xFF6B4A;
pub const BOOST_CHEVRON: u32 = 0xFFFFFF;
pub const BRIDGE: u32 = 0xD6CDBB;
pub const BALL: u32 = 0xFFFFFF;
pub const BALL_SHADE: u32 = 0xD0D8E0;
pub const FLAG_PENNANT: u32 = 0xE04F3E;
pub const FLAG_POLE: u32 = 0x2C3539;
pub const POWER_GREEN: u32 = 0x4ADE80;
pub const POWER_YELLOW: u32 = 0xFACC15;
pub const POWER_CORAL: u32 = 0xF87171;

// Courtyard surround (terracotta paving) and UI colours.
pub const COURTYARD: u32 = 0xC9825B;
pub const COURTYARD_JOINT: u32 = 0xB06E4A;
pub const UI_DARK: u32 = 0x1E2B26;
pub const UI_PANEL: u32 = 0xF4EFE6;
pub const UI_ACCENT: u32 = 0xE04F3E;
pub const UI_TEXT_DARK: u32 = 0x2C3539;

// New obstacle / dressing palette.
pub const MARBLE: u32 = 0xEDE6DA;
pub const MARBLE_VEIN: u32 = 0xB9B0A0;
pub const MARBLE_FRONT: u32 = 0xBFB5A0;
pub const ICE_TILE: u32 = 0xD9F1F5;
pub const ICE_GLINT: u32 = 0xFFFFFF;
pub const SLOPE_TILE: u32 = 0x3D7FA8;
pub const SLOPE_ARROW: u32 = 0xE9F4FA;
pub const GATE_WOOD: u32 = 0x8A5A3B;
pub const GATE_WOOD_LIGHT: u32 = 0xB07A52;
pub const PORTAL_STONE: u32 = 0xE8DCC6;
pub const MOSAIC_BLUE: u32 = 0x1F5FA8;
pub const MOSAIC_WHITE: u32 = 0xF2EEE4;
pub const MOSAIC_YELLOW: u32 = 0xE9B949;
pub const RAILING: u32 = 0x2A2F33;
pub const LEAF_DARK: u32 = 0x3F6B35;
pub const LEAF_MID: u32 = 0x5E8C3E;
pub const LEAF_LIGHT: u32 = 0x8DB357;
pub const OLIVE_LEAF: u32 = 0x8A9A6B;
pub const CYPRESS: u32 = 0x24452E;
pub const LEMON: u32 = 0xF4D23C;
pub const BOUGAINVILLEA: u32 = 0xD63D8F;
pub const TERRACOTTA_POT: u32 = 0xB5573A;
pub const TERRACOTTA_RIM: u32 = 0xD47552;
pub const STONE: u32 = 0xD8CCB4;
pub const STONE_DARK: u32 = 0xA89A80;

pub fn drop_shadow() -> Color {
    Color::new(0.07, 0.15, 0.11, 0.28)
}

// ---------------------------------------------------------------------------
// Score labels & medals
// ---------------------------------------------------------------------------
pub const MEDAL_GOLD: u32 = 27;
pub const MEDAL_SILVER: u32 = 31;
pub const MEDAL_BRONZE: u32 = 35;

/// Banner text for a finished hole.
pub fn score_label(strokes: u32, par: u32) -> String {
    if strokes == 1 {
        return "HOLE IN ONE!".to_string();
    }
    let diff = strokes as i32 - par as i32;
    match diff {
        d if d <= -2 => "EAGLE!".to_string(),
        -1 => "BIRDIE!".to_string(),
        0 => "PAR".to_string(),
        1 => "BOGEY".to_string(),
        2 => "DOUBLE BOGEY".to_string(),
        d => format!("+{d}"),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Medal {
    Gold,
    Silver,
    Bronze,
    None,
}

impl Medal {
    pub fn from_total(total: u32) -> Medal {
        if total <= MEDAL_GOLD {
            Medal::Gold
        } else if total <= MEDAL_SILVER {
            Medal::Silver
        } else if total <= MEDAL_BRONZE {
            Medal::Bronze
        } else {
            Medal::None
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Medal::Gold => "GOLD MEDAL",
            Medal::Silver => "SILVER MEDAL",
            Medal::Bronze => "BRONZE MEDAL",
            Medal::None => "NO MEDAL",
        }
    }

    pub fn color(self) -> Color {
        match self {
            Medal::Gold => hex(0xF2C230),
            Medal::Silver => hex(0xC9D1D9),
            Medal::Bronze => hex(0xCD7F32),
            Medal::None => hex(0x7A8580),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels() {
        assert_eq!(score_label(1, 2), "HOLE IN ONE!");
        assert_eq!(score_label(3, 5), "EAGLE!");
        assert_eq!(score_label(2, 3), "BIRDIE!");
        assert_eq!(score_label(3, 3), "PAR");
        assert_eq!(score_label(4, 3), "BOGEY");
        assert_eq!(score_label(5, 3), "DOUBLE BOGEY");
        assert_eq!(score_label(7, 3), "+4");
    }

    #[test]
    fn medals() {
        assert_eq!(Medal::from_total(27), Medal::Gold);
        assert_eq!(Medal::from_total(28), Medal::Silver);
        assert_eq!(Medal::from_total(31), Medal::Silver);
        assert_eq!(Medal::from_total(35), Medal::Bronze);
        assert_eq!(Medal::from_total(36), Medal::None);
    }
}
