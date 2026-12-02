// Post processing: bloom (bright pass + blur) and the final composite with
// tilt-shift / depth-of-field, vignette, colour grading and tone mapping.

struct Post {
    resolution: vec4<f32>,  // w, h, 1/w, 1/h
    dof: vec4<f32>,         // x focus distance, y focus range, z max blur (px), w tilt strength
    fx: vec4<f32>,          // x bloom intensity, y vignette, z exposure, w saturation
    grade: vec4<f32>,       // rgb tint, w contrast
    misc: vec4<f32>,        // x time, y near, z far, w bloom threshold
    flags: vec4<f32>,       // x dof on, y bloom on, z fade to black
    flash: vec4<f32>,       // rgb flash colour, w amount
};

@group(0) @binding(0) var tex0: texture_2d<f32>;
@group(0) @binding(1) var tex1: texture_2d<f32>;
@group(0) @binding(2) var depth_tex: texture_depth_2d;
@group(0) @binding(3) var samp: sampler;
@group(0) @binding(4) var<uniform> P: Post;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_full(@builtin(vertex_index) vi: u32) -> VOut {
    var p = array<vec2<f32>, 3>(vec2<f32>(-1.0, -1.0), vec2<f32>(3.0, -1.0), vec2<f32>(-1.0, 3.0));
    var o: VOut;
    let v = p[vi];
    o.pos = vec4<f32>(v, 0.0, 1.0);
    o.uv = vec2<f32>(v.x * 0.5 + 0.5, 0.5 - v.y * 0.5);
    return o;
}

// ---- bloom -----------------------------------------------------------------

@fragment
fn fs_bright(in: VOut) -> @location(0) vec4<f32> {
    let texel = 1.0 / vec2<f32>(textureDimensions(tex0));
    var c = vec3<f32>(0.0);
    c = c + textureSampleLevel(tex0, samp, in.uv + vec2<f32>(-1.0, -1.0) * texel, 0.0).rgb;
    c = c + textureSampleLevel(tex0, samp, in.uv + vec2<f32>(1.0, -1.0) * texel, 0.0).rgb;
    c = c + textureSampleLevel(tex0, samp, in.uv + vec2<f32>(-1.0, 1.0) * texel, 0.0).rgb;
    c = c + textureSampleLevel(tex0, samp, in.uv + vec2<f32>(1.0, 1.0) * texel, 0.0).rgb;
    c = min(c * 0.25, vec3<f32>(24.0));
    let br = max(c.r, max(c.g, c.b));
    let th = P.misc.w;
    let knee = th * 0.6;
    var soft = clamp(br - th + knee, 0.0, 2.0 * knee);
    soft = soft * soft / (4.0 * knee + 0.0001);
    let w = max(soft, br - th) / max(br, 0.0001);
    return vec4<f32>(c * w, 1.0);
}

fn blur(uv: vec2<f32>, dir: vec2<f32>) -> vec3<f32> {
    let texel = 1.0 / vec2<f32>(textureDimensions(tex0));
    var c = textureSampleLevel(tex0, samp, uv, 0.0).rgb * 0.2270270270;
    c = c + textureSampleLevel(tex0, samp, uv + dir * texel * 1.3846153846, 0.0).rgb * 0.3162162162;
    c = c + textureSampleLevel(tex0, samp, uv - dir * texel * 1.3846153846, 0.0).rgb * 0.3162162162;
    c = c + textureSampleLevel(tex0, samp, uv + dir * texel * 3.2307692308, 0.0).rgb * 0.0702702703;
    c = c + textureSampleLevel(tex0, samp, uv - dir * texel * 3.2307692308, 0.0).rgb * 0.0702702703;
    return c;
}

@fragment
fn fs_blur_h(in: VOut) -> @location(0) vec4<f32> {
    return vec4<f32>(blur(in.uv, vec2<f32>(1.0, 0.0)), 1.0);
}

@fragment
fn fs_blur_v(in: VOut) -> @location(0) vec4<f32> {
    return vec4<f32>(blur(in.uv, vec2<f32>(0.0, 1.0)), 1.0);
}

// ---- composite -------------------------------------------------------------

fn lin_depth(d: f32) -> f32 {
    let n = P.misc.y;
    let f = P.misc.z;
    return n * f / (f - d * (f - n));
}

// Circle of confusion in pixels: a tilt-shift band (sharp in the middle of the screen,
// blurred towards top and bottom) combined with true depth-based blur.
fn coc_at(pix: vec2<i32>, uv: vec2<f32>) -> f32 {
    let d = textureLoad(depth_tex, pix, 0);
    let z = lin_depth(d);
    let depth_coc = clamp(abs(z - P.dof.x) / P.dof.y, 0.0, 1.0);
    let band = clamp((abs(uv.y - 0.5) - 0.16) / 0.34, 0.0, 1.0);
    let tilt = band * band * P.dof.w;
    return clamp(max(tilt, depth_coc * 0.8), 0.0, 1.0) * P.dof.z;
}

fn aces(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

@fragment
fn fs_composite(in: VOut) -> @location(0) vec4<f32> {
    let dims = vec2<i32>(textureDimensions(depth_tex));
    let pix = vec2<i32>(in.pos.xy);
    let center = textureSampleLevel(tex0, samp, in.uv, 0.0).rgb;
    var col = center;

    if (P.flags.x > 0.5) {
        let R = coc_at(pix, in.uv);
        if (R > 0.6) {
            var acc = center;
            var wsum = 1.0;
            let n = 32;
            for (var i = 0; i < n; i++) {
                let fi = f32(i) + 0.5;
                let r = sqrt(fi / f32(n));
                let th = fi * 2.39996323;
                let off = vec2<f32>(cos(th), sin(th)) * r * R;
                let sp = clamp(pix + vec2<i32>(round(off)), vec2<i32>(0), dims - vec2<i32>(1));
                let suv = (vec2<f32>(sp) + 0.5) * P.resolution.zw;
                let sc = coc_at(sp, suv);
                // gather weight: a neighbour only contributes if its own blur reaches us
                let w = clamp(sc - r * R + 1.0, 0.0, 1.0);
                acc = acc + textureSampleLevel(tex0, samp, suv, 0.0).rgb * w;
                wsum = wsum + w;
            }
            col = acc / wsum;
        }
    }

    if (P.flags.y > 0.5) {
        col = col + textureSampleLevel(tex1, samp, in.uv, 0.0).rgb * P.fx.x;
    }

    col = col * P.fx.z;

    // vignette
    let q = in.uv - vec2<f32>(0.5);
    col = col * clamp(1.0 - dot(q, q) * P.fx.y * 1.9, 0.0, 1.0);

    col = aces(col);

    // grade: tint, saturation, contrast (in gamma space)
    col = col * P.grade.rgb;
    let lum = dot(col, vec3<f32>(0.2126, 0.7152, 0.0722));
    col = mix(vec3<f32>(lum), col, P.fx.w);
    col = pow(max(col, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.2));
    col = (col - vec3<f32>(0.5)) * P.grade.w + vec3<f32>(0.5);
    col = pow(max(col, vec3<f32>(0.0)), vec3<f32>(2.2));

    // screen flash (damage / bursts of light) and fade to black
    col = mix(col, P.flash.rgb, clamp(P.flash.w, 0.0, 1.0));
    col = col * (1.0 - clamp(P.flags.z, 0.0, 1.0));

    // dither against banding in the smooth gradients
    let nz = hash21(in.pos.xy + vec2<f32>(P.misc.x * 13.0, 0.0)) - 0.5;
    col = col + vec3<f32>(nz / 255.0);
    return vec4<f32>(col, 1.0);
}

fn hash21(p: vec2<f32>) -> f32 {
    var q = fract(p * vec2<f32>(123.34, 456.21));
    q = q + dot(q, q + 45.32);
    return fract(q.x * q.y);
}
