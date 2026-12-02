// Screen-space UI: pixel font + flat rectangles, alpha blended over the final image.

@group(0) @binding(0) var<uniform> screen: vec4<f32>;  // w, h
@group(0) @binding(1) var font_tex: texture_2d<f32>;
@group(0) @binding(2) var font_samp: sampler;

struct UIn {
    @location(0) pos: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
};

struct UOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
};

@vertex
fn vs_ui(v: UIn) -> UOut {
    var o: UOut;
    let n = v.pos / screen.xy;
    o.clip = vec4<f32>(n.x * 2.0 - 1.0, 1.0 - n.y * 2.0, 0.0, 1.0);
    o.uv = v.uv;
    o.color = v.color;
    return o;
}

@fragment
fn fs_ui(in: UOut) -> @location(0) vec4<f32> {
    let a = textureSampleLevel(font_tex, font_samp, in.uv, 0.0).a * in.color.a;
    if (a <= 0.002) {
        discard;
    }
    // colours are authored in sRGB; the target is an sRGB surface
    let rgb = pow(max(in.color.rgb, vec3<f32>(0.0)), vec3<f32>(2.2));
    return vec4<f32>(rgb, a);
}
