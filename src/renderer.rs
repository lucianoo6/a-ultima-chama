//! The HD-2D renderer.
//!
//! Frame pipeline:
//!   1. shadow pass    - terrain + alpha-tested sprites from the sun/moon (4096^2 depth map)
//!   2. scene pass     - sky, terrain/structures, billboard sprites, water, particles -> HDR target
//!   3. bloom          - bright pass (half res) + 3x separable gaussian
//!   4. composite      - tilt-shift/depth DoF, bloom, vignette, tone map, colour grade -> screen

use crate::camera::Camera;
use crate::gfx::Gfx;
use crate::mesh::{MeshBuilder, Vertex};
use crate::sky::SkyState;
use crate::texture::SpriteSheet;
use crate::ui::UiVertex;
use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use wgpu::util::DeviceExt;

const HDR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
pub const SHADOW_SIZE: u32 = 4096;
pub const MAX_LIGHTS: usize = 16;
const MAX_SPRITES: usize = 8192;
const MAX_PARTICLES: usize = 8192;
const MAX_UI_VERTS: usize = 120_000;
const MAX_DYN_VERTS: usize = 65_536;
const MAX_DYN_INDICES: usize = 98_304;

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct SpriteInstance {
    pub pos: [f32; 3],
    pub emissive: f32,
    pub size: [f32; 2],
    pub flip: f32,
    pub sway: f32,
    pub uv: [f32; 4],
    pub tint: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct ParticleInstance {
    pub pos: [f32; 3],
    pub size: f32,
    pub color: [f32; 4],
    pub params: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable, Default)]
struct GpuLight {
    pos_radius: [f32; 4],
    color_intensity: [f32; 4],
}

#[derive(Clone, Copy)]
pub struct PointLight {
    pub pos: Vec3,
    pub radius: f32,
    pub color: Vec3,
    pub intensity: f32,
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct Globals {
    view_proj: [[f32; 4]; 4],
    light_view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    camera_pos: [f32; 4],
    billboard_right: [f32; 4],
    billboard_up: [f32; 4],
    sun_dir: [f32; 4],
    sun_color: [f32; 4],
    sky_ambient: [f32; 4],
    ground_ambient: [f32; 4],
    horizon_color: [f32; 4],
    zenith_color: [f32; 4],
    params: [f32; 4],
    extra: [f32; 4],
    focus: [f32; 4],
    lights: [GpuLight; MAX_LIGHTS],
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct PostParams {
    resolution: [f32; 4],
    dof: [f32; 4],
    fx: [f32; 4],
    grade: [f32; 4],
    misc: [f32; 4],
    flags: [f32; 4],
    flash: [f32; 4],
}

#[derive(Clone, Copy)]
pub struct PostSettings {
    pub dof: bool,
    pub bloom: bool,
    pub shadows: bool,
    pub vignette: f32,
    pub bloom_intensity: f32,
    pub saturation: f32,
    pub contrast: f32,
}

pub struct FrameData<'a> {
    pub camera: &'a Camera,
    pub sky: SkyState,
    pub time: f32,
    pub lights: &'a [PointLight],
    pub sprites: &'a [SpriteInstance],
    pub particles: &'a [ParticleInstance],
    pub post: PostSettings,
    /// 0..1 how much the sky/sun is swallowed by the eclipse
    pub eclipse: f32,
    /// 0 = clear, 1 = black
    pub fade: f32,
    /// rgb + amount of a full-screen colour flash (damage, light bursts)
    pub flash: [f32; 4],
    pub ui: &'a [UiVertex],
    /// centre and half extent of the playable world (for the shadow map box)
    pub world_center: Vec3,
    pub world_radius: f32,
    /// hero position: geometry in front of it becomes see-through
    pub focus: Option<Vec3>,
}

struct GpuMesh {
    vb: wgpu::Buffer,
    ib: wgpu::Buffer,
    count: u32,
}

impl GpuMesh {
    fn new(device: &wgpu::Device, mb: &MeshBuilder, label: &str) -> Self {
        Self {
            vb: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents: bytemuck::cast_slice(&mb.vertices),
                usage: wgpu::BufferUsages::VERTEX,
            }),
            ib: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents: bytemuck::cast_slice(&mb.indices),
                usage: wgpu::BufferUsages::INDEX,
            }),
            count: mb.indices.len() as u32,
        }
    }
}

struct Targets {
    hdr: wgpu::TextureView,
    depth: wgpu::TextureView,
    bloom_a: wgpu::TextureView,
    bloom_b: wgpu::TextureView,
    bright_bg: wgpu::BindGroup,
    blur_h_bg: wgpu::BindGroup,
    blur_v_bg: wgpu::BindGroup,
    composite_bg: wgpu::BindGroup,
}

pub struct Renderer {
    pub gfx: Gfx,
    globals_buf: wgpu::Buffer,
    shadow_globals_buf: wgpu::Buffer,
    post_buf: wgpu::Buffer,
    globals_bg: wgpu::BindGroup,
    shadow_globals_bg: wgpu::BindGroup,
    terrain_tex_bg: wgpu::BindGroup,
    sprite_tex_bg: wgpu::BindGroup,
    shadow_bg: wgpu::BindGroup,
    shadow_view: wgpu::TextureView,
    post_bgl: wgpu::BindGroupLayout,
    post_sampler: wgpu::Sampler,
    terrain: GpuMesh,
    water: GpuMesh,
    dyn_vb: wgpu::Buffer,
    dyn_ib: wgpu::Buffer,
    dyn_count: u32,
    ui_buf: wgpu::Buffer,
    ui_uniform: wgpu::Buffer,
    ui_bg: wgpu::BindGroup,
    p_ui: wgpu::RenderPipeline,
    sprite_buf: wgpu::Buffer,
    particle_buf: wgpu::Buffer,
    p_terrain: wgpu::RenderPipeline,
    p_terrain_shadow: wgpu::RenderPipeline,
    p_water: wgpu::RenderPipeline,
    p_sprite: wgpu::RenderPipeline,
    p_sprite_shadow: wgpu::RenderPipeline,
    p_particle: wgpu::RenderPipeline,
    p_sky: wgpu::RenderPipeline,
    p_bright: wgpu::RenderPipeline,
    p_blur_h: wgpu::RenderPipeline,
    p_blur_v: wgpu::RenderPipeline,
    p_composite: wgpu::RenderPipeline,
    targets: Targets,
}

const VERTEX_ATTRS: [wgpu::VertexAttribute; 4] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32x4];
const SPRITE_ATTRS: [wgpu::VertexAttribute; 7] = wgpu::vertex_attr_array![
    0 => Float32x3, 1 => Float32, 2 => Float32x2, 3 => Float32, 4 => Float32, 5 => Float32x4, 6 => Float32x4
];
const PARTICLE_ATTRS: [wgpu::VertexAttribute; 4] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32, 2 => Float32x4, 3 => Float32x4];

fn uniform_entry(binding: u32, vis: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: vis,
        ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
        count: None,
    }
}
fn tex_entry(binding: u32, depth: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: if depth { wgpu::TextureSampleType::Depth } else { wgpu::TextureSampleType::Float { filterable: true } },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}
fn sampler_entry(binding: u32, comparison: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(if comparison { wgpu::SamplerBindingType::Comparison } else { wgpu::SamplerBindingType::Filtering }),
        count: None,
    }
}

fn upload_texture(gfx: &Gfx, rgba: &[u8], w: u32, h: u32, label: &str) -> wgpu::TextureView {
    let tex = gfx.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    gfx.queue.write_texture(
        wgpu::ImageCopyTexture { texture: &tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        rgba,
        wgpu::ImageDataLayout { offset: 0, bytes_per_row: Some(4 * w), rows_per_image: Some(h) },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    tex.create_view(&wgpu::TextureViewDescriptor::default())
}

impl Renderer {
    pub fn new(gfx: Gfx, terrain: &MeshBuilder, water: &MeshBuilder, atlas: (&[u8], u32, u32), sheet: &SpriteSheet) -> Self {
        let device = &gfx.device;
        let vs_f = wgpu::ShaderStages::VERTEX_FRAGMENT;

        // ---- layouts
        let globals_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("globals"),
            entries: &[uniform_entry(0, vs_f)],
        });
        let tex_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("tex"),
            entries: &[tex_entry(0, false), sampler_entry(1, false)],
        });
        let shadow_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shadow"),
            entries: &[tex_entry(0, true), sampler_entry(1, true)],
        });
        let post_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("post"),
            entries: &[tex_entry(0, false), tex_entry(1, false), tex_entry(2, true), sampler_entry(3, false), uniform_entry(4, wgpu::ShaderStages::FRAGMENT)],
        });
        let pl = |label: &str, layouts: &[&wgpu::BindGroupLayout]| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some(label), bind_group_layouts: layouts, push_constant_ranges: &[] })
        };
        let l_shadow_terrain = pl("l_shadow_terrain", &[&globals_bgl]);
        let l_shadow_sprite = pl("l_shadow_sprite", &[&globals_bgl, &tex_bgl]);
        let l_scene_tex = pl("l_scene_tex", &[&globals_bgl, &tex_bgl, &shadow_bgl]);
        let l_globals_only = pl("l_globals", &[&globals_bgl]);
        let l_post = pl("l_post", &[&post_bgl]);

        // ---- shaders
        let sm = |label: &str, src: String| device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some(label), source: wgpu::ShaderSource::Wgsl(src.into()) });
        let m_terrain = sm("terrain", crate::shaders::terrain());
        let m_sprite = sm("sprite", crate::shaders::sprite());
        let m_fx = sm("fx", crate::shaders::fx());
        let m_post = sm("post", crate::shaders::post());

        let vbuf = wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Vertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &VERTEX_ATTRS };
        let sbuf = wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<SpriteInstance>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &SPRITE_ATTRS };
        let pbuf = wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<ParticleInstance>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &PARTICLE_ATTRS };

        let prim = wgpu::PrimitiveState { cull_mode: None, ..Default::default() };
        let depth_state = |write: bool, cmp: wgpu::CompareFunction, bias: wgpu::DepthBiasState| wgpu::DepthStencilState {
            format: DEPTH,
            depth_write_enabled: write,
            depth_compare: cmp,
            stencil: wgpu::StencilState::default(),
            bias,
        };
        let no_bias = wgpu::DepthBiasState::default();
        let shadow_bias = wgpu::DepthBiasState { constant: 2, slope_scale: 2.0, clamp: 0.0 };
        let hdr_target = |blend: Option<wgpu::BlendState>| [Some(wgpu::ColorTargetState { format: HDR, blend, write_mask: wgpu::ColorWrites::ALL })];

        let p_terrain = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("terrain"),
            layout: Some(&l_scene_tex),
            vertex: wgpu::VertexState { module: &m_terrain, entry_point: "vs_terrain", buffers: &[vbuf.clone()] },
            fragment: Some(wgpu::FragmentState { module: &m_terrain, entry_point: "fs_terrain", targets: &hdr_target(None) }),
            primitive: prim,
            depth_stencil: Some(depth_state(true, wgpu::CompareFunction::Less, no_bias)),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
        });
        let p_terrain_shadow = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("terrain shadow"),
            layout: Some(&l_shadow_terrain),
            vertex: wgpu::VertexState { module: &m_terrain, entry_point: "vs_terrain_shadow", buffers: &[vbuf.clone()] },
            fragment: None,
            primitive: prim,
            depth_stencil: Some(depth_state(true, wgpu::CompareFunction::Less, shadow_bias)),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
        });
        let p_water = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("water"),
            layout: Some(&l_globals_only),
            vertex: wgpu::VertexState { module: &m_terrain, entry_point: "vs_terrain", buffers: &[vbuf] },
            fragment: Some(wgpu::FragmentState { module: &m_terrain, entry_point: "fs_water", targets: &hdr_target(Some(wgpu::BlendState::ALPHA_BLENDING)) }),
            primitive: prim,
            depth_stencil: Some(depth_state(false, wgpu::CompareFunction::LessEqual, no_bias)),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
        });
        let p_sprite = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sprite"),
            layout: Some(&l_scene_tex),
            vertex: wgpu::VertexState { module: &m_sprite, entry_point: "vs_sprite", buffers: &[sbuf.clone()] },
            fragment: Some(wgpu::FragmentState { module: &m_sprite, entry_point: "fs_sprite", targets: &hdr_target(None) }),
            primitive: prim,
            depth_stencil: Some(depth_state(true, wgpu::CompareFunction::Less, no_bias)),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
        });
        let p_sprite_shadow = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sprite shadow"),
            layout: Some(&l_shadow_sprite),
            vertex: wgpu::VertexState { module: &m_sprite, entry_point: "vs_sprite", buffers: &[sbuf] },
            fragment: Some(wgpu::FragmentState { module: &m_sprite, entry_point: "fs_sprite_shadow", targets: &[] }),
            primitive: prim,
            depth_stencil: Some(depth_state(true, wgpu::CompareFunction::Less, shadow_bias)),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
        });
        let premul = wgpu::BlendState {
            color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add },
            alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add },
        };
        let p_particle = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("particles"),
            layout: Some(&l_globals_only),
            vertex: wgpu::VertexState { module: &m_fx, entry_point: "vs_particle", buffers: &[pbuf] },
            fragment: Some(wgpu::FragmentState { module: &m_fx, entry_point: "fs_particle", targets: &hdr_target(Some(premul)) }),
            primitive: prim,
            depth_stencil: Some(depth_state(false, wgpu::CompareFunction::LessEqual, no_bias)),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
        });
        let p_sky = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sky"),
            layout: Some(&l_globals_only),
            vertex: wgpu::VertexState { module: &m_fx, entry_point: "vs_sky", buffers: &[] },
            fragment: Some(wgpu::FragmentState { module: &m_fx, entry_point: "fs_sky", targets: &hdr_target(None) }),
            primitive: prim,
            depth_stencil: Some(depth_state(false, wgpu::CompareFunction::Always, no_bias)),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
        });
        let post_pipe = |label: &str, entry: &str, format: wgpu::TextureFormat| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&l_post),
                vertex: wgpu::VertexState { module: &m_post, entry_point: "vs_full", buffers: &[] },
                fragment: Some(wgpu::FragmentState { module: &m_post, entry_point: entry, targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })] }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
            })
        };
        let p_bright = post_pipe("bright", "fs_bright", HDR);
        let p_blur_h = post_pipe("blur_h", "fs_blur_h", HDR);
        let p_blur_v = post_pipe("blur_v", "fs_blur_v", HDR);
        let p_composite = post_pipe("composite", "fs_composite", gfx.config.format);

        // ---- UI overlay (drawn straight onto the output after the composite)
        let ui_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ui"),
            entries: &[
                uniform_entry(0, wgpu::ShaderStages::VERTEX),
                wgpu::BindGroupLayoutEntry { binding: 1, ..tex_entry(0, false) },
                wgpu::BindGroupLayoutEntry { binding: 2, ..sampler_entry(0, false) },
            ],
        });
        let m_ui = sm("ui", crate::shaders::ui());
        let ui_attrs = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x4];
        let p_ui = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ui"),
            layout: Some(&pl("l_ui", &[&ui_bgl])),
            vertex: wgpu::VertexState {
                module: &m_ui,
                entry_point: "vs_ui",
                buffers: &[wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<UiVertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &ui_attrs }],
            },
            fragment: Some(wgpu::FragmentState {
                module: &m_ui,
                entry_point: "fs_ui",
                targets: &[Some(wgpu::ColorTargetState { format: gfx.config.format, blend: Some(wgpu::BlendState::ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
        });

        // ---- buffers / textures
        let ubuf = |label: &str, size: usize| {
            device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: size as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })
        };
        let globals_buf = ubuf("globals", std::mem::size_of::<Globals>());
        let shadow_globals_buf = ubuf("shadow globals", std::mem::size_of::<Globals>());
        let post_buf = ubuf("post", std::mem::size_of::<PostParams>());
        let mk_globals_bg = |buf: &wgpu::Buffer| {
            device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("globals bg"), layout: &globals_bgl, entries: &[wgpu::BindGroupEntry { binding: 0, resource: buf.as_entire_binding() }] })
        };
        let globals_bg = mk_globals_bg(&globals_buf);
        let shadow_globals_bg = mk_globals_bg(&shadow_globals_buf);

        let nearest = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("nearest"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let atlas_view = upload_texture(&gfx, atlas.0, atlas.1, atlas.2, "terrain atlas");
        let sheet_view = upload_texture(&gfx, &sheet.rgba, sheet.w, sheet.h, "sprite sheet");
        let mk_tex_bg = |view: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("tex bg"),
                layout: &tex_bgl,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&nearest) }],
            })
        };
        let terrain_tex_bg = mk_tex_bg(&atlas_view);
        let sprite_tex_bg = mk_tex_bg(&sheet_view);

        let shadow_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("shadow map"),
            size: wgpu::Extent3d { width: SHADOW_SIZE, height: SHADOW_SIZE, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let shadow_view = shadow_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let shadow_samp = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("shadow sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });
        let shadow_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shadow bg"),
            layout: &shadow_bgl,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&shadow_view) }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&shadow_samp) }],
        });
        let post_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("post sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });

        let font = crate::ui::Font::new();
        let font_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("font"),
            size: wgpu::Extent3d { width: crate::ui::ATLAS_W as u32, height: crate::ui::ATLAS_H as u32, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        gfx.queue.write_texture(
            wgpu::ImageCopyTexture { texture: &font_tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            &font.rgba,
            wgpu::ImageDataLayout { offset: 0, bytes_per_row: Some(4 * crate::ui::ATLAS_W as u32), rows_per_image: None },
            wgpu::Extent3d { width: crate::ui::ATLAS_W as u32, height: crate::ui::ATLAS_H as u32, depth_or_array_layers: 1 },
        );
        let font_view = font_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let ui_uniform = ubuf("ui uniform", 16);
        let ui_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ui bg"),
            layout: &ui_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: ui_uniform.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&font_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&nearest) },
            ],
        });
        let ui_buf = device.create_buffer(&wgpu::BufferDescriptor { label: Some("ui verts"), size: (MAX_UI_VERTS * std::mem::size_of::<UiVertex>()) as u64, usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let dyn_vb = device.create_buffer(&wgpu::BufferDescriptor { label: Some("dyn vb"), size: (MAX_DYN_VERTS * std::mem::size_of::<Vertex>()) as u64, usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let dyn_ib = device.create_buffer(&wgpu::BufferDescriptor { label: Some("dyn ib"), size: (MAX_DYN_INDICES * 4) as u64, usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });

        let terrain_gpu = GpuMesh::new(device, terrain, "terrain");
        let water_gpu = GpuMesh::new(device, water, "water");
        let sprite_buf = device.create_buffer(&wgpu::BufferDescriptor { label: Some("sprites"), size: (MAX_SPRITES * std::mem::size_of::<SpriteInstance>()) as u64, usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let particle_buf = device.create_buffer(&wgpu::BufferDescriptor { label: Some("particles"), size: (MAX_PARTICLES * std::mem::size_of::<ParticleInstance>()) as u64, usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });

        let targets = Self::make_targets(device, &gfx.config, &post_bgl, &post_sampler, &post_buf);

        Self {
            gfx, globals_buf, shadow_globals_buf, post_buf, globals_bg, shadow_globals_bg, terrain_tex_bg, sprite_tex_bg, shadow_bg, shadow_view,
            post_bgl, post_sampler, terrain: terrain_gpu, water: water_gpu, dyn_vb, dyn_ib, dyn_count: 0, ui_buf, ui_uniform, ui_bg, p_ui, sprite_buf, particle_buf,
            p_terrain, p_terrain_shadow, p_water, p_sprite, p_sprite_shadow, p_particle, p_sky, p_bright, p_blur_h, p_blur_v, p_composite, targets,
        }
    }

    fn make_targets(device: &wgpu::Device, cfg: &wgpu::SurfaceConfiguration, bgl: &wgpu::BindGroupLayout, samp: &wgpu::Sampler, post_buf: &wgpu::Buffer) -> Targets {
        let mk = |w: u32, h: u32, format: wgpu::TextureFormat, label: &str| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&wgpu::TextureViewDescriptor::default())
        };
        let (w, h) = (cfg.width, cfg.height);
        let hdr = mk(w, h, HDR, "hdr");
        let depth = mk(w, h, DEPTH, "depth");
        let bloom_a = mk(w / 2, h / 2, HDR, "bloom a");
        let bloom_b = mk(w / 2, h / 2, HDR, "bloom b");
        let bg = |t0: &wgpu::TextureView, t1: &wgpu::TextureView, depth: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("post bg"),
                layout: bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(t0) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(t1) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(depth) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(samp) },
                    wgpu::BindGroupEntry { binding: 4, resource: post_buf.as_entire_binding() },
                ],
            })
        };
        Targets {
            bright_bg: bg(&hdr, &hdr, &depth),
            blur_h_bg: bg(&bloom_a, &bloom_a, &depth),
            blur_v_bg: bg(&bloom_b, &bloom_b, &depth),
            composite_bg: bg(&hdr, &bloom_a, &depth),
            hdr,
            depth,
            bloom_a,
            bloom_b,
        }
    }

    pub fn resize(&mut self, w: u32, h: u32) {
        self.gfx.resize(w, h);
        self.targets = Self::make_targets(&self.gfx.device, &self.gfx.config, &self.post_bgl, &self.post_sampler, &self.post_buf);
    }

    /// Swap the static world geometry (used when a new level is loaded).
    pub fn set_world(&mut self, terrain: &MeshBuilder, water: &MeshBuilder) {
        self.terrain = GpuMesh::new(&self.gfx.device, terrain, "terrain");
        self.water = GpuMesh::new(&self.gfx.device, water, "water");
    }

    /// Upload the small per-level dynamic mesh (moving blocks, gates...).
    pub fn set_dynamic(&mut self, mb: &MeshBuilder) {
        let nv = mb.vertices.len().min(MAX_DYN_VERTS);
        let ni = mb.indices.len().min(MAX_DYN_INDICES);
        if nv < mb.vertices.len() || ni < mb.indices.len() {
            log::warn!("dynamic mesh truncated");
        }
        if ni > 0 {
            self.gfx.queue.write_buffer(&self.dyn_vb, 0, bytemuck::cast_slice(&mb.vertices[..nv]));
            self.gfx.queue.write_buffer(&self.dyn_ib, 0, bytemuck::cast_slice(&mb.indices[..ni]));
        }
        self.dyn_count = if nv < mb.vertices.len() { 0 } else { ni as u32 };
    }

    pub fn size(&self) -> (u32, u32) {
        (self.gfx.config.width, self.gfx.config.height)
    }

    fn build_globals(&self, f: &FrameData, shadow_pass: bool, light_vp: Mat4) -> Globals {
        let cam = f.camera;
        let sky = &f.sky;
        let vp = cam.view_proj();
        let eye = cam.eye();
        let l = Vec3::new(sky.sun_dir.x, 0.0, sky.sun_dir.z).normalize_or_zero();
        let (right, up, view_proj) = if shadow_pass {
            // sprites cast shadows as flat cut-outs facing the light
            (Vec3::new(-l.z, 0.0, l.x), Vec3::Y, light_vp)
        } else {
            (cam.right_xz(), cam.billboard_up(), vp)
        };
        let mut lights = [GpuLight::default(); MAX_LIGHTS];
        let mut sorted: Vec<&PointLight> = f.lights.iter().collect();
        sorted.sort_by(|a, b| a.pos.distance(cam.target).partial_cmp(&b.pos.distance(cam.target)).unwrap());
        let count = sorted.len().min(MAX_LIGHTS);
        for (i, p) in sorted.iter().take(MAX_LIGHTS).enumerate() {
            lights[i] = GpuLight { pos_radius: [p.pos.x, p.pos.y, p.pos.z, p.radius], color_intensity: [p.color.x, p.color.y, p.color.z, p.intensity] };
        }
        let v4 = |v: Vec3, w: f32| [v.x, v.y, v.z, w];
        Globals {
            view_proj: view_proj.to_cols_array_2d(),
            light_view_proj: light_vp.to_cols_array_2d(),
            inv_view_proj: vp.inverse().to_cols_array_2d(),
            camera_pos: v4(eye, f.time),
            billboard_right: v4(right, 0.0),
            billboard_up: v4(up, 0.0),
            sun_dir: v4(sky.sun_dir, sky.sun_intensity),
            sun_color: v4(sky.sun_color, 0.0),
            sky_ambient: v4(sky.sky_ambient, sky.ambient),
            ground_ambient: v4(sky.ground_ambient, 0.0),
            horizon_color: v4(sky.horizon, sky.fog_density),
            zenith_color: v4(sky.zenith, 0.0),
            params: [1.0 / SHADOW_SIZE as f32, count as f32, sky.night, if f.post.shadows { 1.0 } else { 0.0 }],
            extra: [f.eclipse, cam.aspect, 0.0, 0.0],
            focus: match (f.focus, shadow_pass) {
                (Some(p), false) => [p.x, p.y, p.z, 1.0],
                _ => [0.0; 4],
            },
            lights,
        }
    }

    fn render_to(&mut self, view: &wgpu::TextureView, f: &FrameData) {
        let q = &self.gfx.queue;
        let (w, h) = self.size();

        // light matrix: orthographic box around the world, looking along the sun direction
        let center = f.world_center;
        let r = f.world_radius;
        let eye = center + f.sky.sun_dir * (r * 2.0 + 20.0);
        let light_vp = Mat4::orthographic_rh(-r, r, -r, r, 5.0, r * 4.0 + 40.0) * Mat4::look_at_rh(eye, center, Vec3::Y);

        q.write_buffer(&self.globals_buf, 0, bytemuck::bytes_of(&self.build_globals(f, false, light_vp)));
        q.write_buffer(&self.shadow_globals_buf, 0, bytemuck::bytes_of(&self.build_globals(f, true, light_vp)));
        let ns = f.sprites.len().min(MAX_SPRITES);
        let np = f.particles.len().min(MAX_PARTICLES);
        q.write_buffer(&self.sprite_buf, 0, bytemuck::cast_slice(&f.sprites[..ns]));
        q.write_buffer(&self.particle_buf, 0, bytemuck::cast_slice(&f.particles[..np]));
        let nu = f.ui.len().min(MAX_UI_VERTS) / 3 * 3;
        if nu > 0 {
            q.write_buffer(&self.ui_buf, 0, bytemuck::cast_slice(&f.ui[..nu]));
        }
        q.write_buffer(&self.ui_uniform, 0, bytemuck::cast_slice(&[w as f32, h as f32, 0.0, 0.0]));

        let night = f.sky.night;
        let tint = Vec3::ONE.lerp(f.sky.sun_color / f.sky.sun_color.max_element().max(0.001), 0.22);
        let post = PostParams {
            resolution: [w as f32, h as f32, 1.0 / w as f32, 1.0 / h as f32],
            dof: [f.camera.distance, f.camera.distance * 0.55, h as f32 * 0.013, 1.0],
            fx: [f.post.bloom_intensity, f.post.vignette, f.sky.exposure, f.post.saturation],
            grade: [tint.x, tint.y, tint.z, f.post.contrast],
            misc: [f.time, f.camera.near, f.camera.far, 1.5 - 0.7 * night],
            flags: [f.post.dof as u32 as f32, f.post.bloom as u32 as f32, f.fade, 0.0],
            flash: f.flash,
        };
        q.write_buffer(&self.post_buf, 0, bytemuck::bytes_of(&post));

        let mut enc = self.gfx.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("frame") });

        // 1. shadow pass
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("shadow"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.shadow_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.p_terrain_shadow);
            pass.set_bind_group(0, &self.shadow_globals_bg, &[]);
            pass.set_vertex_buffer(0, self.terrain.vb.slice(..));
            pass.set_index_buffer(self.terrain.ib.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..self.terrain.count, 0, 0..1);
            if self.dyn_count > 0 {
                pass.set_vertex_buffer(0, self.dyn_vb.slice(..));
                pass.set_index_buffer(self.dyn_ib.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..self.dyn_count, 0, 0..1);
            }
            if ns > 0 {
                pass.set_pipeline(&self.p_sprite_shadow);
                pass.set_bind_group(0, &self.shadow_globals_bg, &[]);
                pass.set_bind_group(1, &self.sprite_tex_bg, &[]);
                pass.set_vertex_buffer(0, self.sprite_buf.slice(..));
                pass.draw(0..6, 0..ns as u32);
            }
        }

        // 2. scene pass (HDR)
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.targets.hdr,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.targets.depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.p_sky);
            pass.set_bind_group(0, &self.globals_bg, &[]);
            pass.draw(0..3, 0..1);

            pass.set_pipeline(&self.p_terrain);
            pass.set_bind_group(0, &self.globals_bg, &[]);
            pass.set_bind_group(1, &self.terrain_tex_bg, &[]);
            pass.set_bind_group(2, &self.shadow_bg, &[]);
            pass.set_vertex_buffer(0, self.terrain.vb.slice(..));
            pass.set_index_buffer(self.terrain.ib.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..self.terrain.count, 0, 0..1);
            if self.dyn_count > 0 {
                pass.set_vertex_buffer(0, self.dyn_vb.slice(..));
                pass.set_index_buffer(self.dyn_ib.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..self.dyn_count, 0, 0..1);
            }

            if ns > 0 {
                pass.set_pipeline(&self.p_sprite);
                pass.set_bind_group(0, &self.globals_bg, &[]);
                pass.set_bind_group(1, &self.sprite_tex_bg, &[]);
                pass.set_bind_group(2, &self.shadow_bg, &[]);
                pass.set_vertex_buffer(0, self.sprite_buf.slice(..));
                pass.draw(0..6, 0..ns as u32);
            }

            pass.set_pipeline(&self.p_water);
            pass.set_bind_group(0, &self.globals_bg, &[]);
            pass.set_vertex_buffer(0, self.water.vb.slice(..));
            pass.set_index_buffer(self.water.ib.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..self.water.count, 0, 0..1);

            if np > 0 {
                pass.set_pipeline(&self.p_particle);
                pass.set_bind_group(0, &self.globals_bg, &[]);
                pass.set_vertex_buffer(0, self.particle_buf.slice(..));
                pass.draw(0..6, 0..np as u32);
            }
        }

        // 3. bloom chain
        let fullscreen = |enc: &mut wgpu::CommandEncoder, label: &str, target: &wgpu::TextureView, pipe: &wgpu::RenderPipeline, bg: &wgpu::BindGroup| {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(label),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: target, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, bg, &[]);
            pass.draw(0..3, 0..1);
        };
        if f.post.bloom {
            fullscreen(&mut enc, "bright", &self.targets.bloom_a, &self.p_bright, &self.targets.bright_bg);
            for _ in 0..3 {
                fullscreen(&mut enc, "blur h", &self.targets.bloom_b, &self.p_blur_h, &self.targets.blur_h_bg);
                fullscreen(&mut enc, "blur v", &self.targets.bloom_a, &self.p_blur_v, &self.targets.blur_v_bg);
            }
        }

        // 4. composite to the final target
        fullscreen(&mut enc, "composite", view, &self.p_composite, &self.targets.composite_bg);

        // 5. UI overlay
        if nu > 0 {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ui"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store } })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.p_ui);
            pass.set_bind_group(0, &self.ui_bg, &[]);
            pass.set_vertex_buffer(0, self.ui_buf.slice(..));
            pass.draw(0..nu as u32, 0..1);
        }

        self.gfx.queue.submit(Some(enc.finish()));
    }

    /// Render to the window surface.
    pub fn render_frame(&mut self, f: &FrameData) -> Result<(), wgpu::SurfaceError> {
        let out = self.gfx.surface.as_ref().expect("windowed renderer").get_current_texture()?;
        let view = out.texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.render_to(&view, f);
        out.present();
        Ok(())
    }

    /// Render offscreen and return tightly-packed RGBA8 (sRGB-encoded) pixels.
    pub fn render_to_image(&mut self, f: &FrameData) -> Vec<u8> {
        let (w, h) = self.size();
        let tex = self.gfx.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("offscreen"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.gfx.config.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        self.render_to(&view, f);

        let bpr = (w * 4 + 255) & !255;
        let buf = self.gfx.device.create_buffer(&wgpu::BufferDescriptor { label: Some("readback"), size: (bpr * h) as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
        let mut enc = self.gfx.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("readback") });
        enc.copy_texture_to_buffer(
            wgpu::ImageCopyTexture { texture: &tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::ImageCopyBuffer { buffer: &buf, layout: wgpu::ImageDataLayout { offset: 0, bytes_per_row: Some(bpr), rows_per_image: Some(h) } },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        self.gfx.queue.submit(Some(enc.finish()));
        let slice = buf.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        self.gfx.device.poll(wgpu::Maintain::Wait);
        let data = slice.get_mapped_range();
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for row in 0..h as usize {
            out.extend_from_slice(&data[row * bpr as usize..row * bpr as usize + (w * 4) as usize]);
        }
        let bgra = matches!(self.gfx.config.format, wgpu::TextureFormat::Bgra8UnormSrgb | wgpu::TextureFormat::Bgra8Unorm);
        if bgra {
            for px in out.chunks_mut(4) {
                px.swap(0, 2);
            }
        }
        out
    }
}
