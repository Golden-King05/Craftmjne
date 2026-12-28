//! What mobs look like: one box per model part, each face painted a pixel at a time in vertex
//! colours (so no textures to ship), and the parts swung about their pivots.

use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::mesh::{Indices, PrimitiveTopology};

use super::def::{Anim, MobRegistry, Part};
use super::{Mob, MobSet, DEATH_SECONDS};
use crate::noise::mulberry32;
use crate::render::{ChunkMaterial, ChunkMaterials};
use crate::state::AppState;
use crate::world::ChunkMap;

/// A part's flat vertex data, in blocks, relative to its pivot.
#[derive(Default)]
pub struct PartMesh {
    pub positions: Vec<[f32; 3]>,
    pub colors: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
}

impl PartMesh {
    fn quad(&mut self, corners: [Vec3; 4], rgb: [u8; 3], shade: f32) {
        let base = self.positions.len() as u32;
        let c = Color::srgb_u8(rgb[0], rgb[1], rgb[2]).to_linear();
        for p in corners {
            self.positions.push(p.to_array());
            self.colors.push([c.red * shade, c.green * shade, c.blue * shade, 1.0]);
        }
        self.indices.extend([0, 1, 2, 0, 2, 3].iter().map(|i| base + i));
    }
}

/// What a part turns about, in sixteenths.
pub fn pivot(part: &Part) -> Vec3 {
    if let Some(p) = part.pivot {
        return Vec3::from(p);
    }
    let (at, size) = (Vec3::from(part.at), Vec3::from(part.size));
    match part.anim {
        // A head turns about the middle of its back face.
        Anim::Head => at + Vec3::new(size.x / 2.0, size.y / 2.0, size.z),
        Anim::None => at + size / 2.0,
        _ => at + Vec3::new(size.x / 2.0, size.y, size.z / 2.0),
    }
}

/// The eye colour for pixel `(u, v)` of a front face `w` by `h`: two dark dots, or two 2x1
/// slits on a big face, a third of the way down.
fn eye(u: usize, v: usize, w: usize, h: usize) -> bool {
    let row = (h.saturating_sub(1)) / 3;
    let inset = if w >= 5 { 1 } else { 0 };
    let wide = if w >= 7 { 2 } else { 1 };
    v == row && ((inset..inset + wide).contains(&u) || (w - inset - wide..w - inset).contains(&u))
}

/// One part's box, painted. `eyes_only` / `no_eyes` let glowing eyes go in their own mesh.
pub fn part_mesh(part: &Part, seed: u32) -> (PartMesh, PartMesh) {
    let (mut body, mut eyes) = (PartMesh::default(), PartMesh::default());
    let mut rng = mulberry32(seed);
    let origin = Vec3::from(part.at) - pivot(part);
    let size = Vec3::from(part.size);
    // Each face: its corner, the two edges (u right, v down, seen from outside), and shading.
    let (w, h, d) = (size.x, size.y, size.z);
    let faces: [(Vec3, Vec3, Vec3, f32, bool); 6] = [
        (Vec3::new(0.0, h, 0.0), Vec3::new(w, 0.0, 0.0), Vec3::new(0.0, 0.0, d), 1.0, false), // top
        (Vec3::new(0.0, 0.0, d), Vec3::new(w, 0.0, 0.0), Vec3::new(0.0, 0.0, -d), 0.55, false), // bottom
        (Vec3::new(w, h, d), Vec3::new(0.0, 0.0, -d), Vec3::new(0.0, -h, 0.0), 0.8, false), // +x
        (Vec3::new(0.0, h, 0.0), Vec3::new(0.0, 0.0, d), Vec3::new(0.0, -h, 0.0), 0.8, false), // -x
        (Vec3::new(0.0, h, d), Vec3::new(w, 0.0, 0.0), Vec3::new(0.0, -h, 0.0), 0.7, false), // back
        (Vec3::new(w, h, 0.0), Vec3::new(-w, 0.0, 0.0), Vec3::new(0.0, -h, 0.0), 0.9, true), // front
    ];
    for (corner, u, v, shade, front) in faces {
        let (nu, nv) = (u.length().round().max(1.0) as usize, v.length().round().max(1.0) as usize);
        let (du, dv) = (u / nu as f32, v / nv as f32);
        for j in 0..nv {
            for i in 0..nu {
                let grain = 0.88 + rng() as f32 * 0.24;
                let a = origin + corner + du * i as f32 + dv * j as f32;
                let quad = [a, a + dv, a + dv + du, a + du].map(|p| p / 16.0);
                match part.eyes.filter(|_| front && eye(i, j, nu, nv)) {
                    Some(rgb) => eyes.quad(quad, rgb, 1.0),
                    None => body.quad(quad, part.color, if part.glow { 1.0 } else { shade * grain }),
                }
            }
        }
    }
    (body, eyes)
}

/// How a part is turned at this moment.
pub fn pose(anim: Anim, walked: f32, speed: f32, age: f32, head_yaw: f32, head_pitch: f32) -> Quat {
    // Legs swing with the ground covered, and only while moving.
    let swing = (walked * 6.0).sin() * (speed / 1.5).min(1.0) * 0.8;
    match anim {
        Anim::None => Quat::IDENTITY,
        Anim::Leg => Quat::from_rotation_x(swing),
        Anim::LegOther => Quat::from_rotation_x(-swing),
        Anim::Head => Quat::from_rotation_y(head_yaw) * Quat::from_rotation_x(head_pitch),
        Anim::Tail => Quat::from_rotation_y((age * 3.0).sin() * 0.35),
        Anim::Wing => Quat::from_rotation_z((age * 22.0).sin() * 0.9),
        Anim::WingOther => Quat::from_rotation_z(-(age * 22.0).sin() * 0.9),
    }
}

#[derive(Component)]
struct Looks {
    material: Handle<StandardMaterial>,
}

#[derive(Component)]
struct PartOf {
    mob: Entity,
    anim: Anim,
}

#[derive(Resource, Default)]
struct PartAssets {
    meshes: HashMap<(String, usize), (Handle<Mesh>, Option<Handle<Mesh>>)>,
    glow: Option<Handle<StandardMaterial>>,
}

fn mesh_of(data: PartMesh) -> Mesh {
    let n = data.positions.len();
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default());
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; n]);
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, data.positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, data.colors);
    mesh.insert_indices(Indices::U32(data.indices));
    mesh
}

#[allow(clippy::too_many_arguments)]
fn dress(
    mut commands: Commands,
    registry: Res<MobRegistry>,
    mut assets: ResMut<PartAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    bare: Query<(Entity, &Mob), Without<Looks>>,
) {
    if registry.is_changed() {
        assets.meshes.clear();
    }
    for (entity, mob) in &bare {
        let Some(def) = registry.defs.get(mob.kind) else { continue };
        let plain = StandardMaterial { unlit: true, alpha_mode: AlphaMode::Opaque, cull_mode: None, ..default() };
        let glow = assets.glow.get_or_insert_with(|| materials.add(plain.clone())).clone();
        let material = materials.add(plain);
        commands.entity(entity).insert(Looks { material: material.clone() });
        let mut spawned: Vec<Entity> = Vec::new();
        for (i, part) in def.model.iter().enumerate() {
            let (body, eyes) = assets
                .meshes
                .entry((def.id.clone(), i))
                .or_insert_with(|| {
                    let (body, eyes) = part_mesh(part, 0x51ed + i as u32 * 77);
                    let eyes = (!eyes.positions.is_empty()).then(|| meshes.add(mesh_of(eyes)));
                    (meshes.add(mesh_of(body)), eyes)
                })
                .clone();
            let parent = part.with.as_ref().and_then(|w| def.model.iter().position(|p| &p.name == w));
            let base = parent.map_or(Vec3::ZERO, |p| pivot(&def.model[p]));
            let material = if part.glow { glow.clone() } else { material.clone() };
            let child = commands
                .spawn((
                    Mesh3d(body),
                    MeshMaterial3d(material),
                    Transform::from_translation((pivot(part) - base) / 16.0),
                    PartOf { mob: entity, anim: if parent.is_some() { Anim::None } else { part.anim } },
                ))
                .id();
            if let Some(eyes) = eyes {
                let shine = commands.spawn((Mesh3d(eyes), MeshMaterial3d(glow.clone()), Transform::default())).id();
                commands.entity(child).add_child(shine);
            }
            spawned.push(child);
        }
        for (i, part) in def.model.iter().enumerate() {
            let parent = part.with.as_ref().and_then(|w| def.model.iter().position(|p| &p.name == w));
            commands.entity(parent.map_or(entity, |p| spawned[p])).add_child(spawned[i]);
        }
    }
}

#[allow(clippy::type_complexity)]
fn animate(
    map: Res<ChunkMap>,
    chunk_materials: Option<Res<ChunkMaterials>>,
    chunk_assets: Res<Assets<ChunkMaterial>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut mobs: Query<(&Mob, &Looks, &mut Transform), Without<PartOf>>,
    mut parts: Query<(&PartOf, &mut Transform)>,
) {
    let sky = chunk_materials
        .and_then(|m| chunk_assets.get(&m.solid).map(|a| a.params.sky_light))
        .map_or(Vec3::ONE, |c| Vec3::new(c.red, c.green, c.blue));
    for (mob, looks, mut transform) in &mut mobs {
        // A dead one keels over sideways.
        let fallen = mob.dying.map_or(0.0, |t| (t / (DEATH_SECONDS * 0.6)).min(1.0));
        transform.translation = mob.body.pos + Vec3::Y * fallen * mob.body.half;
        transform.rotation = Quat::from_rotation_y(mob.yaw) * Quat::from_rotation_z(fallen * std::f32::consts::FRAC_PI_2);
        let cell = (mob.body.pos + Vec3::Y * mob.body.height * 0.5).floor().as_ivec3();
        let mut color = crate::entities::light_color(&map, sky, cell).to_linear();
        if mob.hurt > 0.0 || mob.dying.is_some() {
            color = LinearRgba::rgb(color.red.max(0.35), color.green * 0.3, color.blue * 0.3);
        }
        if let Some(mat) = materials.get_mut(&looks.material) {
            if mat.base_color.to_linear() != color {
                mat.base_color = color.into();
            }
        }
    }
    for (part, mut transform) in &mut parts {
        let Ok((mob, _, _)) = mobs.get(part.mob) else { continue };
        let speed = Vec2::new(mob.body.vel.x, mob.body.vel.z).length();
        transform.rotation = pose(part.anim, mob.walked, speed, mob.age, mob.head_yaw, mob.head_pitch);
    }
}

pub struct MobVisualPlugin;

impl Plugin for MobVisualPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PartAssets>()
            .add_systems(Update, (dress, animate).chain().after(MobSet).run_if(in_state(AppState::InGame)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mobs::def::MobRegistry;

    #[test]
    fn every_face_winds_outward_and_is_painted_a_pixel_at_a_time() {
        let part = Part {
            name: "box".into(),
            size: [4.0, 3.0, 2.0],
            at: [-2.0, 0.0, -1.0],
            color: [100, 100, 100],
            anim: Anim::None,
            pivot: Some([0.0, 0.0, 0.0]),
            eyes: None,
            glow: false,
            with: None,
        };
        let (mesh, eyes) = part_mesh(&part, 1);
        assert!(eyes.positions.is_empty());
        assert_eq!(mesh.positions.len(), 4 * 2 * (4 * 2 + 4 * 3 + 2 * 3));
        let centre = Vec3::new(0.0, 1.5, 0.0) / 16.0;
        for tri in mesh.indices.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|i| Vec3::from(mesh.positions[tri[i] as usize]));
            assert!((b - a).cross(c - a).dot((a + b + c) / 3.0 - centre) > 0.0, "inward face at {a}");
        }
    }

    #[test]
    fn shipped_models_stand_on_their_feet_and_roughly_fit_their_boxes() {
        for def in &MobRegistry::with_defaults().defs {
            let low = def.model.iter().map(|p| p.at[1]).fold(f32::MAX, f32::min);
            let high = def.model.iter().map(|p| p.at[1] + p.size[1]).fold(f32::MIN, f32::max);
            assert!((0.0..=3.0).contains(&low), "{}: lowest part at {low}", def.id);
            assert!((high / 16.0 - def.height).abs() < 0.45, "{}: model {} tall, body {}", def.id, high / 16.0, def.height);
        }
    }

    #[test]
    fn eyes_come_in_pairs() {
        for (w, h) in [(3usize, 3usize), (6, 4), (7, 6), (8, 8)] {
            let dots = (0..h).flat_map(|v| (0..w).map(move |u| (u, v))).filter(|&(u, v)| eye(u, v, w, h)).count();
            assert!(dots == 2 || dots == 4, "{w}x{h}: {dots}");
        }
    }
}
