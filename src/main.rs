#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
//! A ÚLTIMA CHAMA - an HD-2D campaign running on OCTO-ENGINE (Rust + wgpu).
//!
//! Play:                     cargo run --release
//! Render a screenshot:      cargo run --release -- --screenshot out.png --scene level2 --size 1920x1080
//! Dump the procedural art:  cargo run --release -- --dump-art <dir>

mod art;
mod audio;
mod audio_events;
mod camera;
mod game;
mod gfx;
mod input;
mod levels;
mod mesh;
mod particles;
mod renderer;
mod shaders;
mod sky;
mod texture;
mod ui;
mod util;
mod world;

use std::sync::Arc;
use std::time::Instant;
use winit::{
    dpi::LogicalSize,
    event::{ElementState, Event, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ControlFlow, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{Fullscreen, WindowBuilder},
};

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned())
}

fn build(gfx: gfx::Gfx) -> (renderer::Renderer, game::Game) {
    let (atlas, aw, ah) = texture::terrain_atlas();
    let sheet = texture::build_sprite_sheet();
    let renderer = renderer::Renderer::new(gfx, &mesh::MeshBuilder::default(), &mesh::MeshBuilder::default(), (&atlas, aw, ah), &sheet);
    let game = game::Game::new(sheet);
    (renderer, game)
}

fn save_png(path: &str, px: &[u8], w: u32, h: u32) {
    let file = std::fs::File::create(path).expect("create png");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(px).unwrap();
}

/// Headless render. `--scene` picks what to show (title, story, level1..4, dialog,
/// pause, clear, dead, boss, puzzle, ending); `--frames` simulates that many frames
/// first; `--hold KEY` keeps a key pressed while simulating (e.g. KeyW).
fn screenshot(args: &[String]) {
    let path = arg(args, "--screenshot").unwrap_or_else(|| "screenshot.png".into());
    let (w, h) = arg(args, "--size")
        .and_then(|s| s.split_once('x').map(|(a, b)| (a.parse().unwrap_or(1280), b.parse().unwrap_or(720))))
        .unwrap_or((1280u32, 720u32));
    let gfx = gfx::Gfx::new_headless(w, h);
    println!("adapter: {}", gfx.adapter_name);
    let (mut renderer, mut game) = build(gfx);
    let scene = arg(args, "--scene").unwrap_or_else(|| "level1".into());
    game.debug_setup(&scene);
    if let Some(v) = arg(args, "--yaw").and_then(|s| s.parse::<f32>().ok()) {
        game.camera.yaw = v.to_radians();
    }
    if let Some(v) = arg(args, "--pitch").and_then(|s| s.parse::<f32>().ok()) {
        game.camera.pitch = v.to_radians();
    }
    if let Some(v) = arg(args, "--zoom").and_then(|s| s.parse::<f32>().ok()) {
        game.camera.distance = v;
    }
    let mut input = input::Input::default();
    if let Some(k) = arg(args, "--hold") {
        for key in k.split(',') {
            if let Some(code) = parse_key(key) {
                input.held.insert(code);
            }
        }
    }
    if args.iter().any(|a| a == "--no-dof") {
        game.settings.dof = false;
    }
    let frames: usize = arg(args, "--frames").and_then(|s| s.parse().ok()).unwrap_or(120);
    let advance: usize = arg(args, "--advance").and_then(|s| s.parse().ok()).unwrap_or(0);
    for f in 0..frames {
        if advance > 0 && f % advance == advance - 1 {
            input.pressed.push(KeyCode::Space);
        }
        game.update(1.0 / 60.0, &input, w as f32 / h as f32);
        input.pressed.clear();
        game.sync_gpu(&mut renderer);
        game.prepare(w, h);
    }
    let pixels = renderer.render_to_image(&game.frame_data());
    save_png(&path, &pixels, w, h);
    println!("wrote {path} ({w}x{h}) hero at {:?}", game.hero_pos());
}

/// Records the gameplay trailer: every frame is rendered headless and piped to
/// ffmpeg; the game's sound events are replayed through the synth into a WAV
/// that is muxed with the video. `--reel out.mp4 [--size 1920x1080] [--shots a,b]`
fn reel(args: &[String]) {
    use game::reel::{Director, SHOTS};
    use std::io::Write;
    let out = arg(args, "--reel").unwrap_or_else(|| "gameplay.mp4".into());
    let (w, h) = arg(args, "--size")
        .and_then(|s| s.split_once('x').map(|(a, b)| (a.parse().unwrap_or(1920), b.parse().unwrap_or(1080))))
        .unwrap_or((1920u32, 1080u32));
    let only: Option<Vec<String>> = arg(args, "--shots").map(|s| s.split(',').map(|x| x.to_lowercase()).collect());
    let fps = 30u32;
    let video_tmp = format!("{out}.video.mp4");
    let audio_tmp = format!("{out}.audio.wav");
    let gfx = gfx::Gfx::new_headless(w, h);
    println!("adapter: {}", gfx.adapter_name);
    let (mut renderer, mut game) = build(gfx);
    let mut ff = std::process::Command::new("ffmpeg")
        .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{w}x{h}"), "-r", &fps.to_string(), "-i", "-"])
        .args(["-c:v", "libx264", "-preset", "medium", "-crf", "18", "-pix_fmt", "yuv420p", &video_tmp])
        .stdin(std::process::Stdio::piped())
        .spawn()
        .expect("ffmpeg not found");
    let mut pipe = ff.stdin.take().unwrap();
    let mut events: Vec<(f32, Option<audio_events::Sfx>, Option<audio_events::Music>)> = Vec::new();
    let mut clock = 0.0f32;
    let mut last_music = None;
    let sub = 2;
    let dt = 1.0 / (fps * sub) as f32;
    let start = Instant::now();
    let mut frames = 0u32;
    for &(shot, dur) in SHOTS {
        if let Some(o) = &only {
            if !o.contains(&format!("{shot:?}").to_lowercase()) {
                continue;
            }
        }
        game.reel_setup(shot);
        let mut d = Director::new(shot);
        println!("shot {shot:?} ({dur}s)");
        while d.t < dur {
            for _ in 0..sub {
                let input = game.reel_input(&mut d);
                game.update(dt, &input, w as f32 / h as f32);
                d.t += dt;
                clock += dt;
                for s in game.sfx.drain(..) {
                    if s != audio_events::Sfx::Step {
                        events.push((clock, Some(s), None));
                    }
                }
                if last_music != Some(game.music) {
                    last_music = Some(game.music);
                    events.push((clock, None, Some(game.music)));
                }
            }
            game.sync_gpu(&mut renderer);
            game.prepare(w, h);
            let px = renderer.render_to_image(&game.frame_data());
            pipe.write_all(&px).expect("ffmpeg pipe");
            frames += 1;
            if std::env::var_os("REEL_DEBUG").is_some() && frames % 15 == 0 {
                println!("    t={:.2} hero={:?} {}", d.t, game.hero_pos(), game.debug_state());
            }
            if frames % 60 == 0 {
                println!("  {frames} frames, {:.1}s elapsed", start.elapsed().as_secs_f32());
            }
        }
    }
    drop(pipe);
    ff.wait().expect("ffmpeg");
    // soundtrack
    let rate = 48000u32;
    let mut synth = audio::Synth::new(rate as f32);
    let total = (clock * rate as f32) as usize;
    let mut pcm: Vec<i16> = Vec::with_capacity(total * 2);
    let mut buf = vec![0.0f32; 2 * 480];
    let mut ei = 0;
    let mut t = 0.0f32;
    while pcm.len() < total * 2 {
        while ei < events.len() && events[ei].0 <= t {
            if let Some(s) = events[ei].1 {
                synth.play(s);
            }
            if let Some(m) = events[ei].2 {
                synth.set_music(m);
            }
            ei += 1;
        }
        synth.render(&mut buf, 2);
        pcm.extend(buf.iter().map(|v| (v.clamp(-1.0, 1.0) * 32000.0) as i16));
        t += 480.0 / rate as f32;
    }
    let mut wav = Vec::with_capacity(44 + pcm.len() * 2);
    let data_len = (pcm.len() * 2) as u32;
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_len).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&rate.to_le_bytes());
    wav.extend_from_slice(&(rate * 4).to_le_bytes());
    wav.extend_from_slice(&4u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    for s in &pcm {
        wav.extend_from_slice(&s.to_le_bytes());
    }
    std::fs::write(&audio_tmp, wav).expect("write wav");
    let ok = std::process::Command::new("ffmpeg")
        .args(["-y", "-loglevel", "error", "-i", &video_tmp, "-i", &audio_tmp, "-c:v", "copy", "-c:a", "aac", "-b:a", "192k", "-shortest", "-movflags", "+faststart", &out])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if ok {
        let _ = std::fs::remove_file(&video_tmp);
        let _ = std::fs::remove_file(&audio_tmp);
    }
    println!("wrote {out}: {frames} frames ({:.1}s of video) in {:.0}s", clock, start.elapsed().as_secs_f32());
}

fn parse_key(s: &str) -> Option<KeyCode> {
    Some(match s {
        "KeyW" => KeyCode::KeyW,
        "KeyA" => KeyCode::KeyA,
        "KeyS" => KeyCode::KeyS,
        "KeyD" => KeyCode::KeyD,
        "Shift" => KeyCode::ShiftLeft,
        "Space" => KeyCode::Space,
        _ => return None,
    })
}

fn dump_art(dir: &str) {
    let sheet = texture::build_sprite_sheet();
    let mut px = sheet.rgba.clone();
    for p in px.chunks_mut(4) {
        if p[3] != 0 {
            p[3] = 255;
        }
    }
    save_png(&format!("{dir}/sprites.png"), &px, sheet.w, sheet.h);
    let (mut atlas, aw, ah) = texture::terrain_atlas();
    for p in atlas.chunks_mut(4) {
        p[3] = 255;
    }
    save_png(&format!("{dir}/atlas.png"), &atlas, aw, ah);
    println!("wrote art to {dir}");
}

fn main() {
    env_logger::init();
    let args: Vec<String> = std::env::args().collect();
    if let Some(dir) = arg(&args, "--dump-art") {
        dump_art(&dir);
        return;
    }
    if args.iter().any(|a| a == "--screenshot") {
        screenshot(&args);
        return;
    }
    if args.iter().any(|a| a == "--reel") {
        reel(&args);
        return;
    }
    let muted = args.iter().any(|a| a == "--mute");

    println!("A ÚLTIMA CHAMA - OCTO-ENGINE\n  WASD/setas mover · Shift correr · Espaço interagir · F clarão · Q/E girar câmera · roda zoom · Esc pausa · F11 tela cheia");

    let event_loop = EventLoop::new().unwrap();
    event_loop.set_control_flow(ControlFlow::Poll);
    let window = Arc::new(WindowBuilder::new().with_title("A Última Chama").with_inner_size(LogicalSize::new(1280.0, 720.0)).build(&event_loop).unwrap());
    let gfx = gfx::Gfx::new_windowed(window.clone());
    println!("adapter: {}", gfx.adapter_name);
    let (mut renderer, mut game) = build(gfx);
    let mut audio = if muted { audio::Audio::disabled() } else { audio::Audio::new() };
    let mut input = input::Input::default();
    let mut last = Instant::now();
    let (mut fps_t, mut fps_n) = (0.0f32, 0u32);

    event_loop
        .run(move |event, elwt| match event {
            Event::WindowEvent { event, .. } => match event {
                WindowEvent::CloseRequested => elwt.exit(),
                WindowEvent::Resized(s) => renderer.resize(s.width, s.height),
                WindowEvent::Focused(false) => input.held.clear(),
                WindowEvent::KeyboardInput { event, .. } => {
                    if let PhysicalKey::Code(code) = event.physical_key {
                        if code == KeyCode::F11 && event.state == ElementState::Pressed && !event.repeat {
                            window.set_fullscreen(if window.fullscreen().is_some() { None } else { Some(Fullscreen::Borderless(None)) });
                        }
                        if code == KeyCode::KeyM && event.state == ElementState::Pressed && !event.repeat {
                            audio.toggle_mute();
                        }
                        input.key(code, event.state == ElementState::Pressed, event.repeat);
                    }
                }
                WindowEvent::MouseInput { button: MouseButton::Right, state, .. } => input.dragging = state == ElementState::Pressed,
                WindowEvent::CursorMoved { position, .. } => input.cursor(position.x as f32, position.y as f32),
                WindowEvent::MouseWheel { delta, .. } => {
                    input.scroll += match delta {
                        MouseScrollDelta::LineDelta(_, y) => y,
                        MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
                    }
                }
                WindowEvent::RedrawRequested => {
                    let now = Instant::now();
                    let dt = (now - last).as_secs_f32();
                    last = now;
                    let (w, h) = renderer.size();
                    game.update(dt, &input, w as f32 / h.max(1) as f32);
                    input.end_frame();
                    if game.quit {
                        elwt.exit();
                        return;
                    }
                    for s in game.sfx.drain(..) {
                        audio.play(s);
                    }
                    audio.music(game.music);
                    game.sync_gpu(&mut renderer);
                    game.prepare(w, h);
                    match renderer.render_frame(&game.frame_data()) {
                        Ok(()) => {}
                        Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => renderer.resize(w, h),
                        Err(wgpu::SurfaceError::OutOfMemory) => elwt.exit(),
                        Err(e) => log::warn!("surface error: {e:?}"),
                    }
                    fps_t += dt;
                    fps_n += 1;
                    if fps_t > 1.0 {
                        window.set_title(&game.title(fps_n as f32 / fps_t));
                        fps_t = 0.0;
                        fps_n = 0;
                    }
                }
                _ => {}
            },
            Event::AboutToWait => window.request_redraw(),
            _ => {}
        })
        .unwrap();
}
