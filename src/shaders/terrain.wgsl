// Terrain, structures and water.  (common.wgsl is prepended)

struct TIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) tint: vec4<f32>,
};

struct TOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) tint: vec4<f32>,
};

@group(1) @binding(0) var atlas: texture_2d<f32>;
@group(1) @binding(1) var atlas_samp: sampler;

@vertex
fn vs_terrain(v: TIn) -> TOut {
    var o: TOut;
    o.clip = G.view_proj * vec4<f32>(v.pos, 1.0);
    o.world = v.pos;
    o.normal = v.normal;
    o.uv = v.uv;
    o.tint = v.tint;
    return o;
}

@vertex
fn vs_terrain_shadow(v: TIn) -> @builtin(position) vec4<f32> {
    return G.view_proj * vec4<f32>(v.pos, 1.0);
}

@fragment
fn fs_terrain(in: TOut) -> @location(0) vec4<f32> {
    let t = textureSampleLevel(atlas, atlas_samp, in.uv, 0.0);
    let albedo = t.rgb * in.tint.rgb;
    let n = normalize(in.normal);
    if (in.world.y > G.focus.y + 1.6 && occludes_hero(in.world, in.clip)) {
        discard;
    }
    let shadow_pos = in.world + n * 0.07;
    var col = shade(albedo, n, in.world, shadow_pos, 0.0);
    // Lit windows: the atlas alpha is an emissive mask, tint.w selects window faces.
    // tint.w in (0,1] = window (brighter at night); > 1 = constant glow (runes, plates)
    let win = min(in.tint.w, 1.0);
    let cst = max(in.tint.w - 1.0, 0.0);
    col = col + t.rgb * t.a * (win * (0.15 + 3.2 * G.params.z) + cst * 1.8);
    col = apply_fog(col, in.world);
    return vec4<f32>(col, 1.0);
}

@fragment
fn fs_water(in: TOut) -> @location(0) vec4<f32> {
    let t = G.camera_pos.w;
    // quantise to a pixel grid so the ripples stay "pixel art"
    let q = floor(in.world.xz * 12.0) / 12.0;
    let w1 = sin(q.x * 1.3 + t * 1.2 + sin(q.y * 0.9 + t * 0.6) * 1.8);
    let w2 = sin(q.y * 1.7 - t * 0.8 + sin(q.x * 1.1 - t * 0.4) * 1.4);
    let h = (w1 + w2) * 0.25 + 0.5;
    let depth = in.tint.x;

    let shallow = vec3<f32>(0.10, 0.42, 0.50);
    let deepc = vec3<f32>(0.02, 0.12, 0.28);
    var col = mix(shallow, deepc, smoothstep(0.0, 2.4, depth));
    col = col * (0.85 + 0.35 * h);

    let V = normalize(G.camera_pos.xyz - in.world);
    let n = normalize(vec3<f32>(w1 * 0.10, 1.0, w2 * 0.10));
    let fres = 0.03 + 0.97 * pow(1.0 - clamp(dot(n, V), 0.0, 1.0), 4.0);
    let L = normalize(G.sun_dir.xyz);
    let R = reflect(-V, n);
    let spec = pow(clamp(dot(R, L), 0.0, 1.0), 120.0) * G.sun_dir.w;

    let lum = G.sky_ambient.rgb * G.sky_ambient.w + G.sun_color.rgb * G.sun_dir.w * 0.30
        + point_light_sum(n, in.world, 0.5) * 0.6;
    col = col * lum;
    col = mix(col, G.horizon_color.rgb, fres * 0.55);
    col = col + G.sun_color.rgb * spec * 1.5;

    // stylised wave crests + sparkles
    let crest = smoothstep(0.86, 0.90, h);
    col = col + lum * crest * 0.10;
    let sp = hash21(floor(in.world.xz * 6.0) + floor(t * 1.5));
    col = col + step(0.992, sp) * G.sun_color.rgb * G.sun_dir.w * 0.3;

    // shore foam
    let fv = 1.0 - smoothstep(0.12, 0.55, depth + (h - 0.5) * 0.35 + sin(t * 1.4 + q.x * 2.0 + q.y * 1.5) * 0.06);
    let foam = step(0.55, fv);
    let foam_col = vec3<f32>(0.92, 0.96, 1.0) * (G.sky_ambient.rgb * G.sky_ambient.w * 1.3 + G.sun_color.rgb * G.sun_dir.w * 0.4);
    col = mix(col, foam_col, foam * 0.9);

    var a = mix(0.62, 0.97, smoothstep(0.0, 1.6, depth));
    a = max(a, foam * 0.95);
    col = apply_fog(col, in.world);
    return vec4<f32>(col, a);
}
