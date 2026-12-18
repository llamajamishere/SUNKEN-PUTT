# SUNKEN PUTT

Top-down mini golf on a Mediterranean rooftop. 9 holes, par 29. Written in Rust with
macroquad 0.4 (graphics/input), rodio 0.23 (procedurally synthesised audio), serde/serde_json (save file).

**Download:** a prebuilt Windows `sunken_putt.exe` is attached to the [latest release](../../releases/latest).

| | | |
|---|---|---|
| ![Title](screenshots/title.png) | ![Hole 1](screenshots/hole_1.png) | ![Hole 2](screenshots/hole_2.png) |
| ![Hole 3](screenshots/hole_3.png) | ![Hole 4](screenshots/hole_4.png) | ![Hole 5](screenshots/hole_5.png) |
| ![Hole 6](screenshots/hole_6.png) | ![Hole 7](screenshots/hole_7.png) | ![Hole 8](screenshots/hole_8.png) |
| ![Hole 9](screenshots/hole_9.png) | ![Course select](screenshots/course_select.png) | |

## Build & run

```bash
# Native build (Windows, Linux or macOS)
cargo build --release
# Windows: target\release\sunken_putt.exe   (no console window in release builds)
# Linux/macOS: ./target/release/sunken_putt

# Tests (physics, course data, save, audio synth, viewport mapping)
cargo test --release
# Playability probe (brute-force shot search over every hole, ~30 s)
cargo test --release -- --ignored --nocapture playability

# Screenshot mode: render hole N (or "title" / "select") for ~1.5 s, save a PNG, exit
SUNKEN_PUTT_SHOT=4 SUNKEN_PUTT_SHOT_PATH=hole_4.png ./target/release/sunken_putt

# Cross-compile a Windows .exe from Linux
rustup target add x86_64-pc-windows-gnu
sudo apt install mingw-w64
cargo build --release --target x86_64-pc-windows-gnu
# -> target/x86_64-pc-windows-gnu/release/sunken_putt.exe
```

Linux build dependencies: `pkg-config libasound2-dev libx11-dev libxi-dev libgl1-mesa-dev`.

## Controls

| Input | Action |
|---|---|
| Left mouse drag (anywhere) | Pull back to aim. Shot = drag start - drag current, capped at 150 px. Release to putt. |
| Release within 12 px | Cancels the shot (no stroke) |
| R | Restart current hole |
| M | Mute / unmute |
| Esc / P | Pause menu (resume, restart, course select, main menu) |
| N | Skip to next hole (or scorecard after hole 9) |

While you aim you get a power ring (green 0-40%, yellow 40-75%, coral 75-100%),
a dotted circle-cast preview with one bounce, and a faint tick marking your previous shot.

Penalties and scoring: water adds 1 stroke and puts the ball back where you took the shot.
A shot ends after 10 s regardless. Medals for a complete round (par 29): Gold 27 or fewer strokes,
Silver 31 or fewer, Bronze 35 or fewer. A round with skipped holes gets no medal and does not count as a best round.

## Save location

Best strokes per hole and the best round total are saved as JSON:

- Windows: `%LOCALAPPDATA%\SunkenPutt\save.json`
- Linux/macOS: `$XDG_DATA_HOME/SunkenPutt/save.json` or `~/.local/share/SunkenPutt/save.json`
- Fallback: `sunken_putt_save.json` in the working directory. If neither location can be written, scores are kept in memory for the session.

The save stores a layout signature (format version plus every hole's name and par). A save
made on a different course layout, including saves from before the course redesign, is
ignored and replaced with fresh bests. It does not crash.


## Source layout

`main.rs` (window, 120 Hz fixed-step loop, states, input, screenshot mode), `constants.rs`,
`course.rs` (obstacle types, 9 holes, route analysis used by tests), `decor.rs` (set dressing
and ambient animation), `physics.rs`, `textures.rs`, `audio.rs`, `save.rs`, `render.rs` (9-layer draw order).

## Holes

Each hole is a union of turf rectangles. Its outer walls are generated automatically. Total par 29.
Difficulty ramps up from hole 1 to hole 9.

| # | Name | Par | What's on it |
|---|---|---|---|
| 1 | Lemon Grove Dogleg | 2 | L-shaped terrace that turns up the lemon walk; a bunker guards the corner |
| 2 | The Bank Shot | 2 | A divider wall blocks the direct line. Bank off the angled marble ramp under it, or lay up and two-putt |
| 3 | Fountain U-Turn | 3 | U-shape around the fountain island; marble deflectors cut both corners |
| 4 | Turquoise Split | 3 | Thread the bridge over the pool or go round the dry way; a marble post and a brass bumper |
| 5 | Courtyard Slider | 3 | Time the sliding limestone gate, then go through the one-way flap into the cup room |
| 6 | Terrace Switchbacks | 4 | Three lanes: a glazed slope pushes you along the middle lane, slick ice tiles in the last one |
| 7 | Portal Plaza | 3 | Two rooms: the green archway jumps the gap, the red one sends you back to the start |
| 8 | Pinball Piazza | 4 | Oscillating brass bumpers, a big brass post, marble deflectors, ice, water in three corners |
| 9 | Grand Rooftop Finale | 5 | Windmill throat, boost strip between pools, one-way flap, glazed slope, sliding brass bumper |

No hole has a clear straight tee-to-cup line (checked by a test), and every route has a
ball-centre corridor of at least 50 px (checked by a test).

## Obstacles and surfaces

New in the redesign:
- **Marble deflector blocks.** Rotated solid rectangles with sharp corners, drawn with extruded depth and veins.
- **Oscillating brass bumpers.** Move back and forth along a groove; their motion is added to the bounce.
- **Glazed slopes.** Blue tiles that push the ball in the direction of the drifting arrows.
- **Ice tiles.** Almost no friction, so the ball keeps rolling; a sheen sweeps across them.
- **Portal archways.** Roll into the swirling ring and the ball comes out of the matching exit ring, keeping its speed.
- **One-way gates.** Wooden double flaps that swing open in the direction of the painted arrows and are solid the other way.

Kept from the original: walls, brass bumpers, sand bunkers (heavy friction), water (+1 stroke),
bridges, boost pads, sliding limestone gates, windmills.

## Set dressing

Everything outside the turf is a terracotta courtyard with azulejo mosaics and a rooftop
railing. It is filled with planters, olive and lemon trees, cypresses, bougainvillea, flower
beds, urns, benches, umbrellas, a fountain and lanterns joined by twinkling string lights.
Animations: drifting bougainvillea petals, butterflies over the flower beds, birds crossing
overhead with their shadows, sparkling fountain water. The dressing never collides with the
ball and never overlaps the turf (checked by a test). Every hole has its own layout.

## Playability probe results

Output of `cargo test --release -- --ignored --nocapture playability`. Each cell lists the
whole-degree angles (out of 360) that work. "Opening" counts tee shots, at any of 6 powers,
that still leave par achievable. "Approach" counts holing angles from the best spot reached
one stroke before par. A hole passes with 15 or more of each, plus a solution within par + 1.

| # | Par | Fewest strokes found | Opening angles | Approach angles |
|---|---|---|---|---|
| 1 | 2 | 2 | 310 | 105 |
| 2 | 2 | 1 | 360 | 86 |
| 3 | 3 | 2 | 360 | 184 |
| 4 | 3 | 2 | 330 | 194 |
| 5 | 3 | 2 | 360 | 212 |
| 6 | 4 | 3 | 360 | 215 |
| 7 | 3 | 2 | 360 | 197 |
| 8 | 4 | 2 | 224 | 189 |
| 9 | 5 | 2 | 360 | 209 |
