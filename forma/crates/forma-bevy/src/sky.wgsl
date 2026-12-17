#import bevy_pbr::forward_io::VertexOutput

struct SkyUniforms {
    zenith: vec4<f32>,
    horizon: vec4<f32>,
    ground: vec4<f32>,
    sun_color: vec4<f32>,
    cloud_color: vec4<f32>,
    sun_dir: vec4<f32>,
    camera_pos: vec4<f32>,
    // x = time, y = glow, z = clouds (0 or 1), w = unused
    params: vec4<f32>,
};

@group(#{MATERIAL_BIND_GROUP}) @binding(0)
var<uniform> sky: SkyUniforms;

fn hash2(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453);
}

fn noise2(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash2(i);
    let b = hash2(i + vec2<f32>(1.0, 0.0));
    let c = hash2(i + vec2<f32>(0.0, 1.0));
    let d = hash2(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let dir = normalize(in.world_position.xyz - sky.camera_pos.xyz);
    let h = dir.y;
    let sun_dir = normalize(sky.sun_dir.xyz);
    let sun = max(dot(dir, sun_dir), 0.0);
    let time = sky.params.x;
    let glow = sky.params.y;
    let clouds = sky.params.z;

    let zenith = sky.zenith.rgb;
    let horizon = sky.horizon.rgb;
    let ground = sky.ground.rgb;
    let sun_color = sky.sun_color.rgb;
    let cloud_color = sky.cloud_color.rgb;

    var col = mix(horizon, zenith, pow(smoothstep(0.0, 1.0, max(h, 0.0)), 0.5));
    col = mix(
        col,
        mix(horizon, sun_color, 0.55),
        pow(sun, 4.5) * 0.72 * (1.0 - smoothstep(0.0, 0.55, h)),
    );
    if (h < 0.0) {
        col = mix(horizon, ground, smoothstep(0.0, 0.25, -h));
    }
    if (clouds > 0.0 && h > 0.0) {
        let uv = dir.xz / (h + 0.12) * 1.6 + vec2<f32>(time * 0.004, 0.0);
        var c = noise2(uv * vec2<f32>(1.0, 3.5)) * 0.6
            + noise2(uv * vec2<f32>(2.3, 7.0)) * 0.3
            + noise2(uv * 6.0) * 0.1;
        c = smoothstep(0.58, 0.88, c)
            * smoothstep(0.02, 0.12, h)
            * (1.0 - smoothstep(0.25, 0.6, h));
        let lit = mix(cloud_color * 0.85, sun_color * 1.30, pow(sun, 4.0));
        col = mix(col, lit, c * 0.24 * clouds);
    }
    let disc = smoothstep(0.99935, 0.99965, sun);
    col += sun_color * (disc * 3.2 + pow(sun, 220.0) * 1.2 * glow + pow(sun, 18.0) * 0.36 * glow);
    col *= 1.18;
    return vec4<f32>(col, 1.0);
}
