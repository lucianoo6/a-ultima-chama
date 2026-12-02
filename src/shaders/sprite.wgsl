// Camera-facing, upright pixel-art billboards (characters, trees, props).

@group(1) @binding(0) var sprite_tex: texture_2d<f32>;
@group(1) @binding(1) var sprite_samp: sampler;

struct SIn {
    @location(0) pos: vec3<f32>,
    @location(1) emissive: f32,
    @location(2) size: vec2<f32>,
    @location(3) flip: f32,
    @location(4) sway: f32,
    @location(5) uv_rect: vec4<f32>,
    @location(6) tint: vec4<f32>,
};

struct SOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) world: vec3<f32>,
    @location(2) tint: vec4<f32>,
    @location(3) emissive: f32,
    @location(4) sbias: f32,
};

@vertex
fn vs_sprite(@builtin(vertex_index) vi: u32, inst: SIn) -> SOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 1.0), vec2<f32>(0.0, 1.0)
    );
    let c = corners[vi];
    let right = G.billboard_right.xyz;
    // tint.w = how much this sprite turns to face the camera (1 = fully, small for tall trees)
    let up = normalize(mix(vec3<f32>(0.0, 1.0, 0.0), G.billboard_up.xyz, clamp(inst.tint.w, 0.0, 1.0)));
    var w = inst.pos + right * ((c.x - 0.5) * inst.size.x) + up * (c.y * inst.size.y);
    // wind: the top of the sprite sways, the base stays planted
    let phase = G.camera_pos.w * 1.6 + inst.pos.x * 0.7 + inst.pos.z * 0.9;
    w = w + right * (inst.sway * c.y * c.y * sin(phase));
    let ux = select(c.x, 1.0 - c.x, inst.flip > 0.5);
    var o: SOut;
    o.clip = G.view_proj * vec4<f32>(w, 1.0);
    o.uv = vec2<f32>(mix(inst.uv_rect.x, inst.uv_rect.z, ux), mix(inst.uv_rect.w, inst.uv_rect.y, c.y));
    o.world = w;
    o.tint = inst.tint;
    o.emissive = inst.emissive;
    // sprites are flat, so push the shadow lookup toward the light to avoid self-shadowing
    o.sbias = inst.size.x * 0.5 + 0.2;
    return o;
}

@fragment
fn fs_sprite(in: SOut) -> @location(0) vec4<f32> {
    let t = textureSampleLevel(sprite_tex, sprite_samp, in.uv, 0.0);
    if (t.a < 0.9 || occludes_hero(in.world, in.clip)) {
        discard;
    }
    let em = select(0.0, 1.0, t.a < 0.999);
    let albedo = t.rgb * in.tint.rgb;
    var bn = normalize(cross(G.billboard_right.xyz, G.billboard_up.xyz));
    let to_cam = normalize(G.camera_pos.xyz - in.world);
    if (dot(bn, to_cam) < 0.0) {
        bn = -bn;
    }
    let n = normalize(vec3<f32>(0.0, 1.0, 0.0) * 0.5 + bn * 0.85);
    let L = normalize(G.sun_dir.xyz);
    var col = shade(albedo, n, in.world, in.world + L * in.sbias, 0.35);
    col = col + albedo * em * in.emissive;
    col = apply_fog(col, in.world);
    return vec4<f32>(col, 1.0);
}

@fragment
fn fs_sprite_shadow(in: SOut) {
    let t = textureSampleLevel(sprite_tex, sprite_samp, in.uv, 0.0);
    if (t.a < 0.9) {
        discard;
    }
}
