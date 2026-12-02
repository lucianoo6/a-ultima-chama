# OCTO-ENGINE — an HD-2D engine in Rust

A small real-time engine that reproduces the **HD-2D** look of *Octopath Traveler II*:
crisp pixel-art sprites standing in a lit, shadowed 3D diorama, finished with
tilt-shift depth of field, bloom and colour grading. Rust + `wgpu` (Vulkan / Metal / DX12) + `winit`.
**No external assets** — every texture and sprite is generated procedurally in code.

## Run

```
cargo run --release                                   # interactive demo
cargo run --release -- --screenshot out.png --size 1920x1080 --time 18.6
```
Screenshot options: `--time H` (0-24) `--yaw DEG` `--pitch DEG` `--zoom DIST` `--x X --z Z`.
Headless mode works on any Vulkan driver, including software ones (mesa lavapipe).

| Controls | |
|---|---|
| WASD / arrows, Shift | move / run (camera-relative) |
| Q / E, R / F, wheel, right-drag | rotate, tilt, zoom, orbit camera |
| 1 / 2 / 3 / 4 | toggle DoF / bloom / shadows / vignette |
| T, 5, `[` `]` | pause time, fast time, scrub time of day |
| O, Esc | auto-orbit, quit |

## What makes it look HD-2D

| Feature | Where |
|---|---|
| Narrow-FOV, tilted "diorama" camera | `camera.rs` |
| Upright, camera-facing nearest-filtered pixel sprites (lean toward camera to avoid foreshortening, wind sway, emissive pixels) | `shaders/sprite.wgsl` |
| Voxel-style terrain/buildings, 32px tiles, per-vertex AO, tile variation | `world.rs`, `mesh.rs` |
| Sun/moon shadow map (4096², PCF) cast by terrain **and** sprites | `renderer.rs`, `common.wgsl` |
| Day/night cycle, keyframed light/sky/exposure, stars, clouds | `sky.rs`, `fx.wgsl` |
| Dynamic point lights (lamps, campfire, doors), lit windows | `common.wgsl`, `terrain.wgsl` |
| Pixel-quantised animated water with depth tint, foam, sun glints | `terrain.wgsl` |
| HDR pipeline, bloom, **tilt-shift + depth DoF**, vignette, ACES, grading | `post.wgsl` |
| Particles (fire, embers, smoke, leaves, dust, fireflies) | `particles.rs`, `fx.wgsl` |
| Procedural pixel art: tiles, 4 animated 3-direction characters, props | `texture.rs` |

## Layout
```
src/main.rs      window loop + headless screenshot mode
src/renderer.rs  passes: shadow -> HDR scene -> bloom -> composite
src/demo.rs      the demo town, actors, particles, time of day
src/shaders/     WGSL (validated by `cargo test`)
```
