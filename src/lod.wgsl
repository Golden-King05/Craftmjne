// The far terrain's fragment shader (`far.rs`): the blocks' textures fading to their average
// colours with distance, lit by the sky, fogged and graded like the chunks, and hidden
// wherever a real chunk is drawn.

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
    // x: pixels per tile, y: tiles per atlas row, z: fade start, w: fade end.
    detail: vec4<f32>,
}

@group(2) @binding(0) var<uniform> params: FarParams;
// One texel per chunk, wrapping every 64: set where a real chunk is drawn.
@group(2) @binding(1) var coverage: texture_2d<f32>;
@group(2) @binding(2) var atlas: texture_2d<f32>;
// One texel per atlas tile: its average colour, and the share of it that's solid.
@group(2) @binding(3) var averages: texture_2d<f32>;

// Where tile `tile` sits in a grid that wraps every `params.detail.y` tiles.
fn cell_of(tile: i32) -> vec2<i32> {
    let row = i32(params.detail.y);
    return vec2<i32>(tile % row, tile / row);
}

fn texel(tile: i32, uv: vec2<f32>) -> vec4<f32> {
    let size = i32(params.detail.x);
    let at = min(vec2<i32>(uv * f32(size)), vec2<i32>(size - 1));
    return textureLoad(atlas, cell_of(tile) * size + at, 0);
}

// The same grade as `chunk.wgsl`, `skydome.wgsl` and `look::WorldLook::grade`.
fn grade(color: vec3<f32>) -> vec3<f32> {
    let c = (color * params.grade.x * params.filter_color.rgb - vec3<f32>(0.18)) * params.grade.y + vec3<f32>(0.18);
    let luma = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    return max(mix(vec3<f32>(luma), c, params.grade.z), vec3<f32>(0.0));
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    // Which way the face looks, from how its position changes across the screen.
    let world = in.world_position.xyz;
    let facing = abs(normalize(cross(dpdx(world), dpdy(world))));
    // `uv` is the middle of the square this face belongs to, in world blocks.
    let chunk = vec2<i32>(floor(in.uv / 16.0));
    let away = abs(chunk - vec2<i32>(params.fog.zw));
    if (away.x < 32 && away.y < 32) {
        let at = ((chunk % vec2<i32>(64)) + vec2<i32>(64)) % vec2<i32>(64);
        if (textureLoad(coverage, at, 0).r > 0.5) {
            discard;
        }
    }
    var uv = fract(world.xz);
    if (facing.x > 0.5) {
        uv = vec2<f32>(fract(world.z), 1.0 - fract(world.y));
    } else if (facing.z > 0.5) {
        uv = vec2<f32>(fract(world.x), 1.0 - fract(world.y));
    }
    let tile = i32(in.uv_b.x + 0.5);
    let overlay = i32(floor(in.uv_b.y + 0.5));
    let tint = in.color.rgb;
    let dist = distance(view.world_position, world);

    // Close up, the texture itself; far off, its average. Gaps in leaves read as shadow.
    let average = textureLoad(averages, cell_of(tile), 0);
    var flat_colour = average.rgb * mix(0.5, 1.0, average.a);
    let sample = texel(tile, uv);
    var fine = select(average.rgb * 0.45, sample.rgb, sample.a >= 0.5);
    if (overlay < 0) {
        flat_colour *= tint;
        fine *= tint;
    } else {
        let over = textureLoad(averages, cell_of(overlay), 0);
        flat_colour = mix(flat_colour, over.rgb * tint, over.a);
        let fringe = texel(overlay, uv);
        fine = select(fine, fringe.rgb * tint, fringe.a >= 0.5);
    }
    let albedo = mix(fine, flat_colour, smoothstep(params.detail.z, params.detail.w, dist));

    let lit = albedo * in.color.a * params.sky_light.rgb;
    let fog = smoothstep(params.fog.x, params.fog.y, dist);
    return vec4<f32>(grade(mix(lit, params.fog_color.rgb, fog)), 1.0);
}
