//! OCTO-ENGINE: an HD-2D (pixel-art sprites in a 3D diorama) engine in Rust + wgpu.
//!
//! Run the interactive demo:   cargo run --release
//! Render a screenshot:        cargo run --release -- --screenshot out.png --time 18.6 --size 1920x1080

mod camera;
mod demo;
mod gfx;
mod input;
mod mesh;
mod particles;
mod renderer;
mod shaders;
mod sky;
mod texture;
mod util;
mod world;

use std::sync::Arc;
use std::time::Instant;
use winit::{
    dpi::LogicalSize,
    event::{ElementState, Event, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ControlFlow, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::WindowBuilder,
};

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned())
}

fn build(gfx: gfx::Gfx) -> (renderer::Renderer, demo::Demo) {
    let (atlas, aw, ah) = texture::terrain_atlas();
    let sheet = texture::build_sprite_sheet();
    let demo = demo::Demo::new(sheet);
    let terrain = demo.world.terrain_mesh();
    let water = demo.world.water_mesh();
    // the demo keeps its own copy of the sheet's rects; rebuild the pixels for the GPU
    let sheet_gpu = texture::build_sprite_sheet();
    let renderer = renderer::Renderer::new(gfx, &terrain, &water, (&atlas, aw, ah), &sheet_gpu);
    (renderer, demo)
}

fn screenshot(args: &[String]) {
    let path = arg(args, "--screenshot").unwrap_or_else(|| "screenshot.png".into());
    let (w, h) = arg(args, "--size")
        .and_then(|s| s.split_once('x').map(|(a, b)| (a.parse().unwrap_or(1280), b.parse().unwrap_or(720))))
        .unwrap_or((1280u32, 720u32));
    let gfx = gfx::Gfx::new_headless(w, h);
    println!("adapter: {}", gfx.adapter_name);
    let (mut renderer, mut demo) = build(gfx);
    if let Some(t) = arg(args, "--time").and_then(|s| s.parse::<f32>().ok()) {
        demo.time_of_day = t;
    }
    demo.settings.auto_time = false;
    if let Some(v) = arg(args, "--yaw").and_then(|s| s.parse::<f32>().ok()) {
        demo.camera.yaw = v.to_radians();
    }
    if let Some(v) = arg(args, "--pitch").and_then(|s| s.parse::<f32>().ok()) {
        demo.camera.pitch = v.to_radians();
    }
    if let Some(v) = arg(args, "--zoom").and_then(|s| s.parse::<f32>().ok()) {
        demo.camera.distance = v;
    }
    if let (Some(x), Some(z)) = (arg(args, "--x").and_then(|s| s.parse::<f32>().ok()), arg(args, "--z").and_then(|s| s.parse::<f32>().ok())) {
        demo.camera.target = glam::Vec3::new(x, 2.5, z);
    }
    let input = input::Input::default();
    // warm up a few seconds so particles, NPCs and the camera settle
    for _ in 0..180 {
        demo.update(1.0 / 60.0, &input, w as f32 / h as f32);
    }
    if arg(args, "--x").is_some() {
        demo.camera.target = glam::Vec3::new(arg(args, "--x").unwrap().parse().unwrap(), 2.5, arg(args, "--z").and_then(|s| s.parse().ok()).unwrap_or(28.0));
    }
    demo.prepare();
    let pixels = renderer.render_to_image(&demo.frame_data());
    let file = std::fs::File::create(&path).expect("create png");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&pixels).unwrap();
    println!("wrote {path} ({w}x{h})");
}

fn main() {
    env_logger::init();
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--screenshot") {
        screenshot(&args);
        return;
    }

    println!("OCTO-ENGINE HD-2D demo\n  WASD/arrows move (Shift runs)   Q/E rotate camera   R/F tilt   wheel zoom   right-drag orbit\n  1 DoF  2 Bloom  3 Shadows  4 Vignette  T pause time  5 fast time  [ ] scrub time  O auto-orbit  Esc quit");

    let event_loop = EventLoop::new().unwrap();
    event_loop.set_control_flow(ControlFlow::Poll);
    let window = Arc::new(WindowBuilder::new().with_title("OCTO-ENGINE").with_inner_size(LogicalSize::new(1280.0, 720.0)).build(&event_loop).unwrap());
    let gfx = gfx::Gfx::new_windowed(window.clone());
    println!("adapter: {}", gfx.adapter_name);
    let (mut renderer, mut demo) = build(gfx);
    let mut input = input::Input::default();
    let mut last = Instant::now();
    let (mut fps_t, mut fps_n, mut fps) = (0.0f32, 0u32, 60.0f32);

    event_loop
        .run(move |event, elwt| match event {
            Event::WindowEvent { event, .. } => match event {
                WindowEvent::CloseRequested => elwt.exit(),
                WindowEvent::Resized(s) => renderer.resize(s.width, s.height),
                WindowEvent::KeyboardInput { event, .. } => {
                    if let PhysicalKey::Code(code) = event.physical_key {
                        if code == KeyCode::Escape {
                            elwt.exit();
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
                    demo.update(dt, &input, w as f32 / h as f32);
                    input.end_frame();
                    demo.prepare();
                    match renderer.render_frame(&demo.frame_data()) {
                        Ok(()) => {}
                        Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => renderer.resize(w, h),
                        Err(wgpu::SurfaceError::OutOfMemory) => elwt.exit(),
                        Err(e) => log::warn!("surface error: {e:?}"),
                    }
                    fps_t += dt;
                    fps_n += 1;
                    if fps_t > 0.5 {
                        fps = fps_n as f32 / fps_t;
                        fps_t = 0.0;
                        fps_n = 0;
                        window.set_title(&demo.title(fps));
                    }
                }
                _ => {}
            },
            Event::AboutToWait => window.request_redraw(),
            _ => {}
        })
        .unwrap();
}
