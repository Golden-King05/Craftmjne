//! HUD: crosshair, hotbar with atlas-tile icons, start hint, F3 debug panel.
//! Everything here (except the update banner, which is meaningful in the
//! menus too) is spawned `OnEnter(AppState::InGame)` and despawned on exit.

use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use bevy::ecs::system::SystemParam;

use crate::keybinds::{Action, Actions};
use crate::blocks::{BlockId, BlockRegistry, BlockTables, ItemModel};
use crate::item_registry::{ItemId, ItemRegistry, NO_ITEM};
use crate::config::ATLAS_TILES;
use crate::interact::Hotbar;
use crate::player::{cursor_grabbed, Player};
use crate::render::{AtlasImage, IconAtlasImage};
use crate::save::GameMode;
use crate::state::AppState;
use crate::world::ChunkMap;

#[derive(Component)]
struct HudRoot;

#[derive(Component)]
struct HotbarRoot;

#[derive(Component)]
struct HotbarLabel;

#[derive(Resource, Default)]
struct HotbarLabelState {
    timer: f32,
}

/// How long the selected block's name stays visible above the hotbar after
/// the selection last changed (scroll, number keys, or the slot's contents
/// changing), Minecraft-style.
const HOTBAR_LABEL_DURATION: f32 = 1.6;

#[derive(Component)]
struct HintText;

#[derive(Component)]
struct DebugText;

#[derive(Resource, Default)]
struct DebugState {
    visible: bool,
    timer: f32,
}

pub(crate) fn tile_rect(tile: u16, tile_size: usize) -> Rect {
    let x = (tile as usize % ATLAS_TILES * tile_size) as f32;
    let y = (tile as usize / ATLAS_TILES * tile_size) as f32;
    Rect::new(x, y, x + tile_size as f32, y + tile_size as f32)
}

pub(crate) fn icon_tile_rect(tile: u16, icon_size: usize) -> Rect {
    let x = (tile as usize % ATLAS_TILES * icon_size) as f32;
    let y = (tile as usize / ATLAS_TILES * icon_size) as f32;
    Rect::new(x, y, x + icon_size as f32, y + icon_size as f32)
}

/// Picks the right `ImageNode` for a block's inventory/hotbar icon,
/// honoring its `item_model` (see `blocks::ItemModel`): `Default` uses the
/// baked isometric icon (`icons.rs`) if one exists for it; `Face` and
/// `Custom` (no model loader exists yet, so it renders the same as `Face`
/// for now) fall back to the plain single-face crop already used for
/// in-world rendering. Every call site that draws a block icon (the hotbar,
/// the inventory screen's slots, Creative's block grid) should go through
/// this instead of constructing an `ImageNode` by hand, so they all stay
/// consistent as `ItemModel` grows more variants.
pub(crate) fn block_icon(
    id: BlockId,
    registry: &BlockRegistry,
    tables: &BlockTables,
    atlas: &AtlasImage,
    icon_atlas: &IconAtlasImage,
) -> ImageNode {
    if registry.def(id).item_model == ItemModel::Default {
        if let Some(&tile) = icon_atlas.index.get(&id) {
            return ImageNode {
                image: icon_atlas.image.clone(),
                rect: Some(icon_tile_rect(tile, icon_atlas.icon_size)),
                ..default()
            };
        }
    }
    let tile = tables.0.tiles[id as usize * 6];
    ImageNode { image: atlas.0.clone(), rect: Some(tile_rect(tile, tables.0.tile_size)), ..default() }
}

/// Everything needed to draw an item's icon, as one system parameter.
/// `icon` is `None` until the atlas has been built, and for the empty item.
#[derive(SystemParam)]
pub struct ItemIcons<'w> {
    pub blocks: Res<'w, BlockRegistry>,
    pub items: Res<'w, ItemRegistry>,
    tables: Option<Res<'w, BlockTables>>,
    atlas: Option<Res<'w, AtlasImage>>,
    icon_atlas: Option<Res<'w, IconAtlasImage>>,
}

impl ItemIcons<'_> {
    pub fn ready(&self) -> bool {
        self.tables.is_some() && self.atlas.is_some() && self.icon_atlas.is_some()
    }

    /// A block item's icon is its block's (`block_icon`); a plain item's is
    /// its texture, flat.
    pub fn icon(&self, item: ItemId) -> Option<ImageNode> {
        let (Some(tables), Some(atlas), Some(icon_atlas)) = (&self.tables, &self.atlas, &self.icon_atlas) else {
            return None;
        };
        if item == NO_ITEM {
            return None;
        }
        Some(match self.items.block_of(item) {
            Some(block) => block_icon(block, &self.blocks, tables, atlas, icon_atlas),
            None => ImageNode {
                image: atlas.0.clone(),
                rect: Some(tile_rect(self.items.tile(item), tables.0.tile_size)),
                ..default()
            },
        })
    }

    pub fn name(&self, item: ItemId) -> String {
        self.items.def(item).display()
    }
}

fn setup_hud(mut commands: Commands) {
    commands
        .spawn((
            HudRoot,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                position_type: PositionType::Absolute,
                ..default()
            },
        ))
        .with_children(|root| {
            // Crosshair: two thin bars centered on screen.
            for (w, h) in [(2.0, 16.0), (16.0, 2.0)] {
                root.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Percent(50.0),
                        top: Val::Percent(50.0),
                        width: Val::Px(w),
                        height: Val::Px(h),
                        margin: UiRect {
                            left: Val::Px(-w / 2.0),
                            top: Val::Px(-h / 2.0),
                            ..default()
                        },
                        ..default()
                    },
                    BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.75)),
                ));
            }

            // Hotbar container (slots are (re)built by `rebuild_hotbar`).
            root.spawn((
                HotbarRoot,
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Percent(50.0),
                    bottom: Val::Px(14.0),
                    margin: UiRect { left: Val::Px(-9.0 * 27.0), ..default() },
                    column_gap: Val::Px(4.0),
                    padding: UiRect::all(Val::Px(4.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.35)),
            ));

            // Selected block's name, shown above the hotbar for a few
            // seconds whenever the selection (or its contents) changes. The
            // outer node is a full-width flex row so the label centers
            // itself regardless of how wide the name text ends up being.
            root.spawn((
                Node {
                    width: Val::Percent(100.0),
                    position_type: PositionType::Absolute,
                    // Clear of the hearts and air row (`health.rs`).
                    bottom: Val::Px(96.0),
                    justify_content: JustifyContent::Center,
                    ..default()
                },
            ))
            .with_children(|wrap| {
                wrap.spawn((
                    HotbarLabel,
                    crate::fonts::FontTag::new("hud"),
                    Text::new(""),
                    TextFont { font_size: 16.0, ..default() },
                    TextColor(Color::WHITE),
                    Node {
                        padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.55)),
                    Visibility::Hidden,
                ));
            });

            root.spawn((
                HintText,
                Text::new(crate::lang::tr("WASD move  Space jump  F fly (creative)  T chat  E inventory  1-9 blocks  Q drop  F3 debug  Esc pause")),
                TextFont { font_size: 14.0, ..default() },
                TextColor(Color::srgba(1.0, 1.0, 1.0, 0.9)),
                Node {
                    position_type: PositionType::Absolute,
                    top: Val::Px(10.0),
                    left: Val::Percent(50.0),
                    margin: UiRect { left: Val::Px(-360.0), ..default() },
                    ..default()
                },
            ));

            root.spawn((
                DebugText,
                crate::fonts::FontTag::new("hud"),
                Text::new(""),
                TextFont { font_size: 13.0, ..default() },
                TextColor(Color::WHITE),
                Node {
                    position_type: PositionType::Absolute,
                    top: Val::Px(10.0),
                    left: Val::Px(10.0),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.45)),
                Visibility::Hidden,
            ));
        });
}

fn despawn_charge(mut commands: Commands, shown: Query<Entity, With<ChargeIcon>>) {
    for e in &shown {
        commands.entity(e).despawn();
    }
}

fn despawn_hud(mut commands: Commands, roots: Query<Entity, With<HudRoot>>) {
    for e in &roots {
        commands.entity(e).despawn();
    }
}

/// Rebuilds hotbar slots whenever the hotbar changes (selection or contents).
fn rebuild_hotbar(
    mut commands: Commands,
    hotbar: Res<Hotbar>,
    icons: ItemIcons,
    roots: Query<Entity, With<HotbarRoot>>,
    mut built: Local<bool>,
) {
    if !icons.ready() {
        return;
    }
    // Once more the first frame the atlas is ready, in case the hotbar was
    // restored from a save before there were icons to draw it with.
    if !hotbar.is_changed() && *built {
        return;
    }
    let Ok(root) = roots.single() else { return };
    *built = true;
    commands.entity(root).despawn_related::<Children>();

    let offhand = (!hotbar.offhand.is_empty()).then_some((hotbar.offhand, false, 14.0));
    let slots = hotbar.slots.iter().enumerate().map(|(i, &stack)| (stack, i == hotbar.selected, 0.0));
    for (stack, selected, gap) in offhand.into_iter().chain(slots) {
        let slot = commands
            .spawn((
                Node {
                    width: Val::Px(46.0),
                    height: Val::Px(46.0),
                    margin: UiRect::right(Val::Px(gap)),
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                crate::gui_skin::Skinned::new(if selected { crate::gui_skin::Element::SlotHover } else { crate::gui_skin::Element::Slot }),
            ))
            .with_children(|parent| {
                if let Some(icon) = (!stack.is_empty()).then(|| icons.icon(stack.id)).flatten() {
                    parent.spawn((
                        icon,
                        Node {
                            width: Val::Px(34.0),
                            height: Val::Px(34.0),
                            ..default()
                        },
                    ));
                    if stack.count > 1 {
                        parent.spawn((
                            Text::new(stack.count.to_string()),
                            TextFont { font_size: 12.0, ..default() },
                            TextColor(Color::WHITE),
                            Node {
                                position_type: PositionType::Absolute,
                                right: Val::Px(3.0),
                                bottom: Val::Px(1.0),
                                ..default()
                            },
                        ));
                    }
                }
            })
            .id();
        commands.entity(root).add_child(slot);
    }
}

/// Shows the selected hotbar slot's block name for `HOTBAR_LABEL_DURATION`
/// seconds whenever the selection (scroll, number keys) or that slot's
/// contents last changed, then fades it back out.
fn hotbar_label(
    time: Res<Time>,
    hotbar: Res<Hotbar>,
    registry: Res<ItemRegistry>,
    mut state: ResMut<HotbarLabelState>,
    mut labels: Query<(&mut Text, &mut Visibility), With<HotbarLabel>>,
) {
    let Ok((mut text, mut vis)) = labels.single_mut() else { return };
    if hotbar.is_changed() {
        let stack = hotbar.slots[hotbar.selected];
        if stack.is_empty() {
            *vis = Visibility::Hidden;
            state.timer = 0.0;
        } else {
            text.0 = registry.def(stack.id).display();
            *vis = Visibility::Visible;
            state.timer = HOTBAR_LABEL_DURATION;
        }
        return;
    }
    if state.timer <= 0.0 {
        return;
    }
    state.timer -= time.delta_secs();
    if state.timer <= 0.0 {
        *vis = Visibility::Hidden;
    }
}

fn hint_visibility(
    windows: Query<&Window, With<PrimaryWindow>>,
    mut hints: Query<&mut Visibility, With<HintText>>,
) {
    let grabbed = cursor_grabbed(windows);
    for mut vis in &mut hints {
        *vis = if grabbed { Visibility::Hidden } else { Visibility::Visible };
    }
}

fn debug_panel(
    time: Res<Time>,
    act: Actions,
    mut state: ResMut<DebugState>,
    diagnostics: Res<DiagnosticsStore>,
    map: Res<ChunkMap>,
    game_mode: Res<GameMode>,
    players: Query<&Player>,
    mut texts: Query<(&mut Text, &mut Visibility), With<DebugText>>,
) {
    if act.just_pressed(Action::DebugOverlay) {
        state.visible = !state.visible;
        state.timer = 0.0;
    }
    let Ok((mut text, mut vis)) = texts.single_mut() else { return };
    *vis = if state.visible { Visibility::Visible } else { Visibility::Hidden };
    if !state.visible {
        return;
    }
    state.timer -= time.delta_secs();
    if state.timer > 0.0 {
        return;
    }
    state.timer = 0.25;

    let fps = diagnostics
        .get(&FrameTimeDiagnosticsPlugin::FPS)
        .and_then(|d| d.smoothed())
        .unwrap_or(0.0);
    let Ok(p) = players.single() else { return };
    let (generated, meshed) = map.stats();
    text.0 = format!(
        "fps      {fps:.0}\n\
         pos      {:.1} {:.1} {:.1}\n\
         chunk    {} {}\n\
         mode     {}\n\
         gamemode {}\n\
         chunks   {meshed} meshed / {generated} generated\n\
         jobs     gen {}  mesh {}",
        p.pos.x, p.pos.y, p.pos.z,
        (p.pos.x.floor() as i32).div_euclid(16),
        (p.pos.z.floor() as i32).div_euclid(16),
        if p.fly { "fly" } else if p.on_ground { "ground" } else { "air" },
        match *game_mode { GameMode::Survival => "survival", GameMode::Creative => "creative" },
        map.gen_in_flight, map.mesh_in_flight,
    );
}

/// The thing being drawn back to throw, raised beside the view like a spear: it
/// comes up and in as the draw grows.
#[derive(Component)]
struct ChargeIcon;

fn sync_charge(
    mut commands: Commands,
    charge: Option<Res<crate::interact::Charge>>,
    hotbar: Res<Hotbar>,
    icons: ItemIcons,
    mut shown: Query<(Entity, &mut Node), With<ChargeIcon>>,
) {
    let drawn = charge.filter(|c| c.held > 0.0).map(|c| c.drawn());
    let place = |node: &mut Node, drawn: f32| {
        node.right = Val::Percent(8.0 + 14.0 * drawn);
        node.bottom = Val::Percent(-6.0 + 30.0 * drawn);
    };
    let Some(drawn) = drawn else {
        for (e, _) in &shown {
            commands.entity(e).despawn();
        }
        return;
    };
    if let Ok((_, mut node)) = shown.single_mut() {
        place(&mut node, drawn);
    } else if let Some(mut image) = icons.icon(hotbar.slots[hotbar.selected].id) {
        // The icon runs bottom left to top right; flipped it points inwards.
        image.flip_x = true;
        let mut node = Node { position_type: PositionType::Absolute, width: Val::Px(280.0), height: Val::Px(280.0), ..default() };
        place(&mut node, drawn);
        commands.spawn((ChargeIcon, image, node));
    }
}

pub struct UiPlugin;

impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DebugState>()
            .init_resource::<HotbarLabelState>()
            .add_systems(OnEnter(AppState::InGame), setup_hud)
            .add_systems(OnExit(AppState::InGame), (despawn_hud, despawn_charge))
            .add_systems(
                Update,
                (rebuild_hotbar, hotbar_label, hint_visibility, debug_panel, sync_charge)
                    .run_if(in_state(AppState::InGame)),
            );
    }
}
