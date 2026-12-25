// The far terrain's fragment shader (`far.rs`): flat colour per square, lit by the sky, fogged
// and graded like the chunks, and hidden wherever a real chunk is drawn.

#import bevy_pbr::forward_io::VertexOutput
#import bevy_pbr::mesh_view_bindings::view

struct FarParams {
    fog_color: vec4<f32>,
    sky_light: vec4<f32>,
    filter_color: vec4<f32>,
    // x: exposure, y: contrast, z: saturation.
    grade: vec4<f32>,
    // x: fog start, y: fog end. zw: the player's chunk.
    fog: vec4<f32>,
}

@group(2) @binding(0) var<uniform> params: FarParams;
// One texel per chunk, wrapping every 64: set where a real chunk is drawn.
@group(2) @binding(1) var coverage: texture_2d<f32>;

// The same grade as `chunk.wgsl`, `skydome.wgsl` and `look::WorldLook::grade`.
fn grade(color: vec3<f32>) -> vec3<f32> {
    let c = (color * params.grade.x * params.filter_color.rgb - vec3<f32>(0.18)) * params.grade.y + vec3<f32>(0.18);
    let luma = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    return max(mix(vec3<f32>(luma), c, params.grade.z), vec3<f32>(0.0));
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    // `uv` is the middle of the square this face belongs to, in world blocks.
    let chunk = vec2<i32>(floor(in.uv / 16.0));
    let away = abs(chunk - vec2<i32>(params.fog.zw));
    if (away.x < 32 && away.y < 32) {
        let at = ((chunk % vec2<i32>(64)) + vec2<i32>(64)) % vec2<i32>(64);
        if (textureLoad(coverage, at, 0).r > 0.5) {
            discard;
        }
    }
    let lit = in.color.rgb * params.sky_light.rgb;
    let dist = distance(view.world_position, in.world_position.xyz);
    let fog = smoothstep(params.fog.x, params.fog.y, dist);
    return vec4<f32>(grade(mix(lit, params.fog_color.rgb, fog)), 1.0);
}
