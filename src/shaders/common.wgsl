// Shared by every scene shader: global uniforms, shadow lookup, lighting, fog.

struct PointLight {
    pos_radius: vec4<f32>,       // xyz position, w radius
    color_intensity: vec4<f32>,  // rgb colour, w intensity
};

struct Globals {
    view_proj: mat4x4<f32>,
    light_view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,       // xyz, w = time (s)
    billboard_right: vec4<f32>,
    billboard_up: vec4<f32>,
    sun_dir: vec4<f32>,          // xyz direction TO the light, w intensity
    sun_color: vec4<f32>,
    sky_ambient: vec4<f32>,      // rgb, w ambient intensity
    ground_ambient: vec4<f32>,
    horizon_color: vec4<f32>,    // rgb, w fog density
    zenith_color: vec4<f32>,
    params: vec4<f32>,           // x shadow texel, y light count, z night factor, w shadow strength
    extra: vec4<f32>,            // x eclipse amount, y aspect
    focus: vec4<f32>,            // xyz hero position, w = 1 to see-through occluders
    lights: array<PointLight, 16>,
};

@group(0) @binding(0) var<uniform> G: Globals;
@group(2) @binding(0) var shadow_tex: texture_depth_2d;
@group(2) @binding(1) var shadow_samp: sampler_comparison;

fn hash21(p: vec2<f32>) -> f32 {
    var q = fract(p * vec2<f32>(123.34, 456.21));
    q = q + dot(q, q + 45.32);
    return fract(q.x * q.y);
}

fn shadow_factor(wp: vec3<f32>) -> f32 {
    let lp = G.light_view_proj * vec4<f32>(wp, 1.0);
    let ndc = lp.xyz / lp.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 || ndc.z > 1.0) {
        return 1.0;
    }
    let texel = G.params.x;
    var s = 0.0;
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            let o = vec2<f32>(f32(i), f32(j)) * texel;
            s += textureSampleCompareLevel(shadow_tex, shadow_samp, uv + o, ndc.z - 0.0006);
        }
    }
    return s / 9.0;
}

fn point_light_sum(n: vec3<f32>, world: vec3<f32>, wrap: f32) -> vec3<f32> {
    var acc = vec3<f32>(0.0);
    let count = i32(G.params.y);
    for (var i = 0; i < count; i++) {
        let l = G.lights[i];
        let to = l.pos_radius.xyz - world;
        let d = max(length(to), 0.001);
        let r = l.pos_radius.w;
        let att = clamp(1.0 - (d * d) / (r * r), 0.0, 1.0);
        let ndl = clamp((dot(n, to / d) + wrap) / (1.0 + wrap), 0.0, 1.0);
        acc = acc + l.color_intensity.rgb * l.color_intensity.w * att * att * ndl;
    }
    return acc;
}

// Hemisphere ambient + shadowed sun + point lights.  `wrap` softens the terminator (used by sprites).
fn shade(albedo: vec3<f32>, n: vec3<f32>, world: vec3<f32>, shadow_pos: vec3<f32>, wrap: f32) -> vec3<f32> {
    let L = normalize(G.sun_dir.xyz);
    let hemi = mix(G.ground_ambient.rgb, G.sky_ambient.rgb, n.y * 0.5 + 0.5) * G.sky_ambient.w;
    let ndl = clamp((dot(n, L) + wrap) / (1.0 + wrap), 0.0, 1.0);
    let sh = mix(1.0, shadow_factor(shadow_pos), G.params.w);
    let sun = G.sun_color.rgb * G.sun_dir.w * ndl * sh;
    let pl = point_light_sum(n, world, wrap);
    return albedo * (hemi + sun + pl);
}

// Dithered see-through for geometry standing between the camera and the hero.
fn occludes_hero(world: vec3<f32>, frag: vec4<f32>) -> bool {
    if (G.focus.w < 0.5) {
        return false;
    }
    let hp = G.view_proj * vec4<f32>(G.focus.xyz + vec3<f32>(0.0, 0.9, 0.0), 1.0);
    let fp = G.view_proj * vec4<f32>(world, 1.0);
    if (fp.w > hp.w - 0.8 || world.y < G.focus.y + 0.25) {
        return false;
    }
    let d = (fp.xy / fp.w - hp.xy / hp.w) * vec2<f32>(G.extra.y, 1.0);
    if (length(d) > 0.26) {
        return false;
    }
    let p = vec2<u32>(frag.xy);
    return ((p.x + p.y) % 2u) == 0u;
}

fn apply_fog(col: vec3<f32>, world: vec3<f32>) -> vec3<f32> {
    let d = length(G.camera_pos.xyz - world);
    let f = 1.0 - exp(-d * G.horizon_color.w);
    return mix(col, G.horizon_color.rgb, f);
}
