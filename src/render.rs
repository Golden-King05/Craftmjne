//! Rendering: the chunk material/shader, atlas GPU image, and camera fog.
//!
//! Rendering strategy (for speed):
//!  - All lighting is pre-baked into vertex colors by the mesher, so the chunk
//!    shader is fully unlit — no lights, no normals, no shadow passes. That
//!    includes the propagated colored voxel light (`light.rs`): block light in
//!    the vertex RGB, sky light in the vertex alpha, combined per fragment
//!    against a single `sky_light` uniform so the day/night cycle needs no
//!    relighting.
//!  - One shared material for all solid geometry (shader-side alpha discard
//!    handles leaf/glass cutouts) and one for water: two pipeline states.
//!  - Distance fog toward the sky color is computed in the same fragment
//!    shader, hiding the streaming edge of the world.

use bevy::asset::embedded_asset;
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology};
use bevy::render::render_asset::RenderAssetUsages;
use bevy::render::render_resource::{
    AsBindGroup, Extent3d, RenderPipelineDescriptor, ShaderRef, ShaderType,
    SpecializedMeshPipelineError, TextureDimension, TextureFormat,
};

use std::collections::HashMap;

use crate::blocks::BlockId;
use crate::config::{WorldSettings, CHUNK_SIZE, SKY_COLOR};
use crate::mesher::MeshBucket;
use crate::world::{Atlas, IconAtlas};

#[derive(Clone, ShaderType)]
#[allow(dead_code)] // the ShaderType derive generates per-field check fns
pub struct ChunkMaterialParams {
    pub fog_color: LinearRgba,
    /// The sky's current light color *and* brightness, multiplied into each
    /// vertex's baked sky-light amount (`mesher.rs` puts that in the vertex
    /// alpha channel) before it's combined with block light in `chunk.wgsl`.
    /// White at noon, dim and blue-grey at night, and tinted by a special
    /// moon - which is how a red moon casts red light over the entire world
    /// for the cost of one uniform write. Alpha is unused. See `sky.rs`'s
    /// `update_sky`, the only system that ever writes this.
    ///
    /// This is deliberately RGB rather than the plain brightness scalar it
    /// started as: with real per-cell lighting there's an actual sky light
    /// term to color, where before there was only one global multiplier
    /// standing in for having no light source at all.
    pub sky_light: LinearRgba,
    pub fog_start: f32,
    pub fog_end: f32,
    /// Multiplied into texture alpha (water translucency).
    pub base_alpha: f32,
    /// Fragments below this alpha are discarded (leaf/glass cutouts).
    pub alpha_cutoff: f32,
    /// Exposure, contrast and saturation (`look.rs`'s colour grade); w unused.
    pub grade: Vec4,
    /// The grade's colour filter.
    pub filter_color: LinearRgba,
    /// Multiplied into all light from blocks.
    pub block_light: LinearRgba,
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct ChunkMaterial {
    #[texture(0)]
    #[sampler(1)]
    pub atlas: Handle<Image>,
    #[uniform(2)]
    pub params: ChunkMaterialParams,
    pub alpha_mode: AlphaMode,
}

impl Material for ChunkMaterial {
    fn fragment_shader() -> ShaderRef {
        "embedded://craftmjne/chunk.wgsl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        self.alpha_mode
    }

    fn specialize(
        _pipeline: &MaterialPipeline<Self>,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        // Water surfaces must be visible from below; solid geometry has no
        // reachable backfaces anyway (interior faces are culled by the mesher).
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

/// Shared handles used by every chunk entity.
#[derive(Resource)]
pub struct ChunkMaterials {
    pub solid: Handle<ChunkMaterial>,
    pub water: Handle<ChunkMaterial>,
}

/// The atlas as a GPU image (nearest-neighbour sampled, sRGB).
#[derive(Resource)]
pub struct AtlasImage(pub Handle<Image>);

/// The baked icon atlas (`icons.rs`) as a GPU image, plus which grid cell
/// each `item_model: "default"` block landed in - `ui::block_icon` is the
/// one place that reads this.
#[derive(Resource)]
pub struct IconAtlasImage {
    pub image: Handle<Image>,
    pub index: HashMap<BlockId, u16>,
    /// Each icon's canvas size in pixels (`icons::IconAtlasData::icon_size`)
    /// - `ui::icon_tile_rect` needs this to crop the right region.
    pub icon_size: usize,
}

pub fn bucket_to_mesh(bucket: MeshBucket) -> Mesh {
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, bucket.positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, bucket.uvs);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, bucket.colors);
    // Not texture coordinates: sky light's green and blue channels (see
    // `MeshBucket::sky_gb`). Inserting this is also what makes Bevy's mesh
    // pipeline define `VERTEX_UVS_B` and pass `uv_b` through to the fragment
    // stage, which is why `chunk.wgsl` can read it with no custom vertex
    // shader and no `specialize` changes.
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, bucket.sky_gb);
    // Not a real surface normal - biome tint (see `MeshBucket::tint`).
    // Inserting this is what makes Bevy's mesh pipeline define
    // VERTEX_NORMALS and pass world_normal through to the fragment stage,
    // same free-attribute trick as ATTRIBUTE_UV_1 above.
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, bucket.tint);
    mesh.insert_indices(Indices::U32(bucket.indices));
    mesh
}

/// Startup (after `world::compile_content`): upload the atlas and icon
/// atlas, and create the two chunk materials.
/// The [`LoadedContent::generation`] the GPU atlas and materials were built from.
#[derive(Resource, Default)]
struct UploadedContent(u64);

/// Whether the content has been replaced since it was last uploaded.
fn content_replaced(loaded: Res<crate::mods::LoadedContent>, uploaded: Res<UploadedContent>) -> bool {
    loaded.generation != uploaded.0
}

fn setup_render(
    mut commands: Commands,
    loaded: Res<crate::mods::LoadedContent>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<ChunkMaterial>>,
    atlas: Res<Atlas>,
    icon_atlas: Res<IconAtlas>,
    settings: Res<WorldSettings>,
    existing: Option<Res<ChunkMaterials>>,
) {
    let atlas_px = atlas.0.atlas_px() as u32;
    let mut image = Image::new(
        Extent3d { width: atlas_px, height: atlas_px, depth_or_array_layers: 1 },
        TextureDimension::D2,
        atlas.0.pixels.clone(),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = bevy::image::ImageSampler::nearest();
    let atlas_handle = images.add(image);

    let icon_atlas_px = icon_atlas.0.icon_atlas_px() as u32;
    let mut icon_image = Image::new(
        Extent3d { width: icon_atlas_px, height: icon_atlas_px, depth_or_array_layers: 1 },
        TextureDimension::D2,
        icon_atlas.0.pixels.clone(),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    icon_image.sampler = bevy::image::ImageSampler::nearest();
    let icon_atlas_handle = images.add(icon_image);

    let view_dist = (settings.render_distance * CHUNK_SIZE) as f32;
    let fog_color = LinearRgba::from(SKY_COLOR);
    let fog = |base_alpha: f32, alpha_cutoff: f32| ChunkMaterialParams {
        fog_color,
        // `sky::update_sky` takes over every frame once a world's loaded.
        sky_light: LinearRgba::WHITE,
        fog_start: view_dist * 0.55,
        fog_end: view_dist * 0.95,
        base_alpha,
        alpha_cutoff,
        grade: Vec4::new(1.0, 1.0, 1.0, 0.0),
        filter_color: LinearRgba::WHITE,
        block_light: LinearRgba::WHITE,
    };

    // Chunks already on screen hold these materials, so a re-upload (new packs, a world's mods)
    // swaps the atlas inside them rather than making new ones.
    if let Some(existing) = existing {
        for handle in [&existing.solid, &existing.water] {
            if let Some(m) = materials.get_mut(handle) {
                m.atlas = atlas_handle.clone();
            }
        }
        commands.insert_resource(AtlasImage(atlas_handle));
        commands.insert_resource(IconAtlasImage {
            image: icon_atlas_handle,
            index: icon_atlas.0.index.clone(),
            icon_size: icon_atlas.0.icon_size,
        });
        commands.insert_resource(UploadedContent(loaded.generation));
        return;
    }
    let solid = materials.add(ChunkMaterial {
        atlas: atlas_handle.clone(),
        params: fog(1.0, 0.5),
        alpha_mode: AlphaMode::Opaque,
    });
    let water = materials.add(ChunkMaterial {
        atlas: atlas_handle.clone(),
        params: fog(0.72, 0.0),
        alpha_mode: AlphaMode::Blend,
    });

    commands.insert_resource(AtlasImage(atlas_handle));
    commands.insert_resource(IconAtlasImage {
        image: icon_atlas_handle,
        index: icon_atlas.0.index.clone(),
        icon_size: icon_atlas.0.icon_size,
    });
    commands.insert_resource(ChunkMaterials { solid, water });
    commands.insert_resource(UploadedContent(loaded.generation));
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::render::render_resource::ShaderSize;

    #[test]
    fn chunk_params_matches_the_layout_chunk_wgsl_declares() {
        // `ChunkParams` in `chunk.wgsl` must stay field-for-field identical
        // to `ChunkMaterialParams`, and a mismatch shows up only as a GPU
        // binding error at runtime - which no test here can reach without a
        // real device. Pinning the size is the part that *can* be checked
        // automatically: two vec4s (fog_color, sky_light), four f32s, three more vec4s.
        // If this fails, the shader's struct needs the same edit the Rust
        // one just got.
        assert_eq!(ChunkMaterialParams::SHADER_SIZE.get(), 16 + 16 + 4 * 4 + 3 * 16);
    }
}

pub struct RenderSetupPlugin;

impl Plugin for RenderSetupPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "chunk.wgsl");
        app.add_plugins(MaterialPlugin::<ChunkMaterial>::default())
            .insert_resource(ClearColor(SKY_COLOR))
            .init_resource::<UploadedContent>()
            .add_systems(Startup, setup_render.after(crate::world::compile_content))
            // A world with its own mods rebuilt the content; upload it again
            // (before `enter_world` starts the world's chunks using it).
            .add_systems(
                OnEnter(crate::state::AppState::InGame),
                setup_render.run_if(content_replaced).after(crate::world::WorldContentSet).before(crate::world::EnterWorldSet),
            )
            // Packs changed while playing: `world::refresh_content_live` rebuilt the content.
            .add_systems(
                Update,
                setup_render
                    .run_if(content_replaced.and(in_state(crate::state::AppState::InGame)))
                    .after(crate::world::LiveContentSet),
            );
    }
}
