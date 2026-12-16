# SUNKEN PUTT

Top-down mini golf on a Mediterranean rooftop. 9 holes, par 29. Written in Rust with
macroquad 0.4 (graphics/input), rodio 0.23 (procedurally synthesised audio), serde/serde_json (save file).

## Build & run

```bash
# Native build (Windows, Linux or macOS)
cargo build --release
# Windows: target\release\sunken_putt.exe   (no console window in release builds)
# Linux/macOS: ./target/release/sunken_putt

# Tests (physics, course data, save, audio synth, viewport mapping)
cargo test --release
# Optional playability probes (brute-force shot search)
cargo test --release -- --ignored --nocapture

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
A shot ends after 10 s regardless. Medals for a complete round: Gold 20 or fewer strokes,
Silver 24 or fewer, Bronze 28 or fewer. A round with skipped holes gets no medal and does not count as a best round.

## Save location

Best strokes per hole and the best round total are saved as JSON:

- Windows: `%LOCALAPPDATA%\SunkenPutt\save.json`
- Linux/macOS: `$XDG_DATA_HOME/SunkenPutt/save.json` or `~/.local/share/SunkenPutt/save.json`
- Fallback: `sunken_putt_save.json` in the working directory. If neither location can be written, scores are kept in memory for the session.

## Source layout

`main.rs` (window, 120 Hz fixed-step loop, states, input), `constants.rs`, `course.rs` (9 holes),
`physics.rs`, `textures.rs`, `audio.rs`, `save.rs`, `render.rs` (9-layer draw order).

## Notes on the course data

The hole coordinates are used exactly as given in the spec:
- **Hole 2 (The Bank Shot):** the only route to the cup is the gap between the diagonal wall end (240,240) and the horizontal wall start (280,240). With 8 px wall radius and a 10 px ball, the ball centre has to cross within about 4 px of x = 260. You can get through, but the angle has to be precise. The automated probe found 2-stroke solutions.
- **Hole 7:** the second bridge (630,110,90,110) does not sit over any water. It is drawn as a decorative deck.
- **Hole 9:** the windmill has 4 blades, each a capsule from the hub with length 88.
