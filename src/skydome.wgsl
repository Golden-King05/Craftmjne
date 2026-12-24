// The sky: a sphere around the camera, horizon colour blending to the colour overhead, with a
// glow around the sun (sunrise and sunset) and stars. With the two colours equal, no glow and
// no stars it is the same flat colour the game used to clear to. See `sky.rs`.

#import bevy_pbr::forward_io::VertexOutput
#import bevy_pbr::mesh_view_bindings::view

struct SkyDomeParams {
    zenith: vec4<f32>,
    horizon: vec4<f32>,
    // xyz: towards the sun (below the horizon at night). w: unused.
    sun: vec4<f32>,
    // rgb: glow colour times strength. a: unused.
    glow: vec4<f32>,
    // x: exposure, y: contrast, z: saturation, w: star brightness.
    grade: vec4<f32>,
    filter_color: vec4<f32>,
}

@group(2) @binding(0) var<uniform> params: SkyDomeParams;

// The same grade as `chunk.wgsl` (and `look::WorldLook::grade`).
fn grade(color: vec3<f32>) -> vec3<f32> {
    let c = (color * params.grade.x * params.filter_color.rgb - vec3<f32>(0.18)) * params.grade.y + vec3<f32>(0.18);
    let luma = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    return max(mix(vec3<f32>(luma), c, params.grade.z), vec3<f32>(0.0));
}

fn hash(p: vec3<f32>) -> f32 {
    return fract(sin(dot(p, vec3<f32>(127.1, 311.7, 74.7))) * 43758.5453);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let dir = normalize(in.world_position.xyz - view.world_position);
    let up = sqrt(clamp(dir.y, 0.0, 1.0));
    var color = mix(params.horizon.rgb, params.zenith.rgb, up);
    let towards = max(dot(dir, params.sun.xyz), 0.0);
    // Widest near the horizon, so it reads as a band of evening light.
    color += params.glow.rgb * pow(towards, 6.0) * (1.0 - 0.7 * up);
    if (params.grade.w > 0.0 && dir.y > 0.0) {
        let cell = floor(dir * 160.0);
        if (hash(cell) > 0.996) {
            color += vec3<f32>(params.grade.w * (0.35 + 0.65 * hash(cell + vec3<f32>(17.0))) * min(dir.y * 6.0, 1.0));
        }
    }
    return vec4<f32>(grade(color), 1.0);
}
