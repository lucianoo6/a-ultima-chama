// Sky dome (drawn first, fullscreen) and soft/pixel particles.

struct FsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_sky(@builtin(vertex_index) vi: u32) -> FsOut {
    var p = array<vec2<f32>, 3>(vec2<f32>(-1.0, -1.0), vec2<f32>(3.0, -1.0), vec2<f32>(-1.0, 3.0));
    var o: FsOut;
    let v = p[vi];
    o.clip = vec4<f32>(v, 1.0, 1.0);
    o.uv = vec2<f32>(v.x * 0.5 + 0.5, 0.5 - v.y * 0.5);
    return o;
}

fn vnoise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash21(i);
    let b = hash21(i + vec2<f32>(1.0, 0.0));
    let c = hash21(i + vec2<f32>(0.0, 1.0));
    let d = hash21(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

@fragment
fn fs_sky(in: FsOut) -> @location(0) vec4<f32> {
    let ndc = vec2<f32>(in.uv.x * 2.0 - 1.0, 1.0 - in.uv.y * 2.0);
    let a = G.inv_view_proj * vec4<f32>(ndc, 0.0, 1.0);
    let b = G.inv_view_proj * vec4<f32>(ndc, 1.0, 1.0);
    let dir = normalize(b.xyz / b.w - a.xyz / a.w);
    let t = G.camera_pos.w;
    let night = G.params.z;
    let day = 1.0 - night;

    let hgt = clamp(dir.y, 0.0, 1.0);
    var col = mix(G.horizon_color.rgb, G.zenith_color.rgb, pow(hgt, 0.55));

    // sun / moon disc and glow
    let sd = max(dot(dir, normalize(G.sun_dir.xyz)), 0.0);
    let ecl = G.extra.x;
    col = col + G.sun_color.rgb * (pow(sd, 48.0) * 0.35 + pow(sd, 1800.0) * 14.0) * (1.0 - ecl);
    // eclipse: a black disc wrapped in a violet corona
    let ang = acos(clamp(dot(dir, normalize(G.sun_dir.xyz)), -1.0, 1.0));
    let ring = exp(-pow((ang - 0.06) * 60.0, 2.0)) * 6.0 + exp(-max(ang - 0.06, 0.0) * 14.0) * 0.6;
    col = mix(col, vec3<f32>(0.01, 0.0, 0.02), ecl * step(ang, 0.06));
    col = col + vec3<f32>(0.75, 0.35, 1.0) * ring * ecl * step(0.06, ang);

    // stars
    let sp = floor(dir * 450.0);
    let sh = hash21(sp.xy + sp.z * 17.3);
    let star = step(0.9985, sh) * (0.6 + 0.4 * sin(t * 3.0 + sh * 80.0));
    col = col + vec3<f32>(1.0, 0.95, 0.9) * star * night * smoothstep(0.02, 0.25, dir.y) * 2.0;

    // flat, slow clouds
    let cuv = dir.xz / max(dir.y + 0.15, 0.05) * 0.8 + vec2<f32>(t * 0.02, 0.0);
    let cn = vnoise(cuv * 1.5) * 0.55 + vnoise(cuv * 3.1) * 0.3 + vnoise(cuv * 6.5) * 0.15;
    let cmask = smoothstep(0.52, 0.74, cn) * smoothstep(0.02, 0.2, dir.y);
    let cloud = G.sun_color.rgb * (0.12 + 0.88 * day) * 1.1 + G.zenith_color.rgb * 0.2;
    col = mix(col, cloud, cmask * 0.85);
    return vec4<f32>(col, 1.0);
}

struct PIn {
    @location(0) pos: vec3<f32>,
    @location(1) size: f32,
    @location(2) color: vec4<f32>,
    @location(3) params: vec4<f32>,   // x shape (0 soft, 1 square), y additive (0..1), z intensity
};

struct POut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) params: vec4<f32>,
};

@vertex
fn vs_particle(@builtin(vertex_index) vi: u32, p: PIn) -> POut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0)
    );
    let c = corners[vi];
    let right = G.billboard_right.xyz;
    let fwd = normalize(p.pos - G.camera_pos.xyz);
    let up = normalize(cross(right, fwd));
    let w = p.pos + (right * c.x + up * c.y) * p.size * 0.5;
    var o: POut;
    o.clip = G.view_proj * vec4<f32>(w, 1.0);
    o.uv = c;
    o.color = p.color;
    o.params = p.params;
    return o;
}

@fragment
fn fs_particle(in: POut) -> @location(0) vec4<f32> {
    var a = 0.0;
    if (in.params.x < 0.5) {
        a = pow(clamp(1.0 - length(in.uv), 0.0, 1.0), 2.0);
    } else {
        a = select(0.0, 1.0, max(abs(in.uv.x), abs(in.uv.y)) < 1.0);
    }
    let alpha = in.color.a * a;
    let rgb = in.color.rgb * in.params.z;
    // premultiplied output: y=1 -> purely additive glow, y=0 -> normal alpha blend
    return vec4<f32>(rgb * alpha, alpha * (1.0 - in.params.y));
}
