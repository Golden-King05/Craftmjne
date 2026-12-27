//! Dev mode's first tool: a block shader editor, open over the running world.
//!
//! Dev mode is the `--dev` flag (the launcher's "Dev mode" box). In it, F8 opens a panel that
//! changes how one block is coloured (`shaders.rs`), live, per part and per biome. The changes
//! are the *draft*: laid over whatever the packs say, kept in `shader_draft.json` beside the
//! keybinds, and written out as a resource pack with "Export".
//!
//! The panel has two sides: **Block** (this file) and **World** (`world_editor.rs`): sky,
//! sunrise and sunset, night, light and colour grade.
//!
//! Its text is deliberately English only: it is a tool for making content, not part of the game.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use bevy::input::mouse::MouseMotion;
use bevy::prelude::*;
use bevy::ui::RelativeCursorPosition;
use bevy::window::PrimaryWindow;

use crate::biome::{grass_tint, region_biome_at, Biome};
use crate::blocks::{BlockId, BlockRegistry, BlockTables, Tables};
use crate::interact::Target;
use crate::keybinds::{Action, Actions};
use crate::save::SaveStore;
use crate::shaders::{self, PackShaders, Part, ShaderSet, Tint, SHADER_BIOMES};
use crate::state::{AppState, DeathState, PauseState};
use crate::ui_theme::{self as theme, ButtonOpts, ButtonStyle};
use crate::sky::{DayNightClock, TimeFrozen};
use crate::world::{ChunkMap, WorldClimate};
use crate::world_editor::{self, Bar, BarFill, BarValue, Colour, ColourHex, ColourSwatch, HelpText, Page, View};

/// Whether the game was started with `--dev`.
#[derive(Resource, Clone, Copy, Default)]
pub struct DevMode(pub bool);

/// The folder (and file) name an export is written as.
pub const EXPORT_NAME: &str = "dev-shaders";
pub(crate) const PANEL_WIDTH: f32 = 400.0;
const SLIDER_WIDTH: f32 = 220.0;
const MAX_BRIGHTNESS: f32 = 2.0;
/// The least time between two redraws while a slider is being dragged.
const APPLY_EVERY: f32 = 0.15;

#[derive(Resource, Default)]
pub struct ShaderEditor {
    pub open: bool,
    was_grabbed: bool,
    /// Block id string, e.g. `grass`.
    pub block: String,
    /// `None` is "all".
    pub part: Option<Part>,
    /// `None` is every biome.
    pub biome: Option<Biome>,
    pub draft: ShaderSet,
    /// Which side is showing: blocks, or the world.
    pub world: bool,
    pub page: Page,
    /// The colour the RGB bars are working on.
    pub(crate) picked: Option<Colour>,
    /// The last world setting touched, for its help line and "Reset this".
    pub(crate) touched: Option<&'static str>,
    /// The block the Block light page is on.
    pub light_block: String,
    /// Hold the clock while the World side is open.
    pub freeze: bool,
    /// Bumped on every change to the draft.
    revision: u64,
    status: String,
}

impl ShaderEditor {
    fn part_name(&self) -> &'static str {
        self.part.map_or("all", Part::name)
    }

    fn change(&mut self, change: impl FnOnce(&mut Tint)) {
        let (block, part, biome) = (self.block.clone(), self.part_name(), self.biome);
        self.draft.edit(&block, part, biome, change);
        self.revision += 1;
        self.status.clear();
    }

    fn edit_draft(&mut self, change: impl FnOnce(&mut ShaderSet, &str)) {
        let block = self.light_block.clone();
        change(&mut self.draft, &block);
        self.revision += 1;
        self.status.clear();
    }

    /// Turns to a page of the World side.
    pub fn show_page(&mut self, page: Page) {
        self.world = true;
        self.page = page;
        self.picked = world_editor::first_colour(page);
        self.touched = None;
    }

    /// Changes one world setting, as dragging its bar would (the screenshot mode).
    pub fn set_world(&mut self, key: &str, value: crate::look::Value) {
        self.draft.world.insert(key.to_string(), value);
        self.revision += 1;
    }

    /// Opens on a block with a colour already set (the `CRAFT_SHOT=shader` preview).
    pub fn open_on(&mut self, block: &str, color: &str) {
        self.open = true;
        self.block = block.to_string();
        self.change(|t| t.color = Some(color.to_string()));
    }

    fn reset_all(&mut self) {
        self.draft = ShaderSet::default();
        self.revision += 1;
        self.status = "Draft cleared".into();
    }
}

/// The run condition of everything the open editor takes the mouse and keys from.
pub fn editor_closed(editor: Option<Res<ShaderEditor>>) -> bool {
    editor.is_none_or(|e| !e.open)
}

/// What `set` comes to for this selection, falling back the way the mesher does: the part's
/// biome, "all"'s biome, the part, then "all".
pub fn effective(set: &ShaderSet, block: &str, part: Option<Part>, biome: Option<Biome>) -> Tint {
    let name = part.map_or("all", Part::name);
    let mut order = Vec::new();
    if biome.is_some() {
        order.push((name, biome));
        order.push(("all", biome));
    }
    order.push((name, None));
    order.push(("all", None));
    let mut out = Tint::default();
    for (part, biome) in order {
        let t = set.get(block, part, biome);
        out.color = out.color.or(t.color);
        out.brightness = out.brightness.or(t.brightness);
    }
    out
}

/// The blocks there is anything to shade: real ones drawn by the game (a top half follows its
/// bottom, and a `block@water` variant its block).
pub fn editable_blocks(registry: &BlockRegistry, tables: &Tables) -> Vec<BlockId> {
    (1..registry.defs.len() as BlockId)
        .filter(|&id| {
            let i = id as usize;
            registry.defs[i].layered.is_none() && registry.defs[i].members.is_empty() && registry.family(i as BlockId) as usize == i
                && registry.lower_half(id).is_none()
                && !tables.model[i]
                && tables.pack_models[i].is_none()
        })
        .collect()
}

/// Writes `set` as a resource pack under `packs_dir`; returns the shader file.
pub fn export_pack(packs_dir: &Path, set: &ShaderSet) -> std::io::Result<PathBuf> {
    let root = packs_dir.join(EXPORT_NAME);
    let folder = root.join("shaders");
    std::fs::create_dir_all(&folder)?;
    let manifest = root.join(crate::packs::PACK_MANIFEST);
    if !manifest.exists() {
        std::fs::write(manifest, "{\n  \"name\": \"Dev shaders\",\n  \"description\": \"Exported from the dev mode shader editor\"\n}\n")?;
    }
    let file = folder.join(format!("{EXPORT_NAME}.json"));
    std::fs::write(&file, set.to_json() + "\n")?;
    Ok(file)
}

pub struct ShaderEditorPlugin;

impl Plugin for ShaderEditorPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DevMode>()
            .init_resource::<ShaderEditor>()
            .init_resource::<TimeFrozen>()
            .add_systems(Startup, load_draft)
            // After every `Update` system has seen the frame the way it started.
            .add_systems(PostUpdate, toggle_editor.run_if(in_state(AppState::InGame)).before(bevy::ui::UiSystem::Prepare))
            .add_systems(Update, (editor_buttons, editor_sliders, world_sliders, editor_look, hold_time, apply_draft).chain().run_if(in_state(AppState::InGame)))
            .add_systems(PostUpdate, (rebuild_panel, sync_panel, sync_world).chain().after(toggle_editor).before(bevy::ui::UiSystem::Prepare))
            .add_systems(OnExit(AppState::InGame), close_on_exit);
    }
}

fn draft_path(store: &SaveStore) -> PathBuf {
    store.keybinds_path().with_file_name("shader_draft.json")
}

fn load_draft(dev: Res<DevMode>, store: Option<Res<SaveStore>>, mut editor: ResMut<ShaderEditor>) {
    let (true, Some(store)) = (dev.0, store) else { return };
    let Ok(text) = std::fs::read_to_string(draft_path(&store)) else { return };
    match serde_json::from_str(&text) {
        Ok(draft) => {
            editor.draft = draft;
            editor.revision += 1;
        }
        Err(e) => warn!("shader draft couldn't be read: {e}"),
    }
}

fn set_cursor(window: &mut Window, grabbed: bool) {
    use bevy::window::CursorGrabMode;
    window.cursor_options.grab_mode = if grabbed { CursorGrabMode::Locked } else { CursorGrabMode::None };
    window.cursor_options.visible = !grabbed;
}

#[allow(clippy::too_many_arguments)]
fn toggle_editor(
    dev: Res<DevMode>,
    act: Actions,
    chat: Option<Res<crate::chat::ChatState>>,
    inventory: Option<Res<crate::inventory::InventoryState>>,
    paused: Res<PauseState>,
    death: Res<DeathState>,
    target: Option<Res<Target>>,
    map: Res<ChunkMap>,
    registry: Option<Res<BlockRegistry>>,
    tables: Option<Res<BlockTables>>,
    mut editor: ResMut<ShaderEditor>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
) {
    let (true, Some(registry), Some(tables)) = (dev.0, registry, tables) else { return };
    let pressed = act.just_pressed(Action::ShaderEditor);
    if editor.open {
        if pressed || act.just_pressed(Action::Pause) || death.open {
            editor.open = false;
            if editor.was_grabbed && !death.open {
                if let Ok(mut window) = windows.single_mut() {
                    set_cursor(&mut window, true);
                }
            }
        }
        return;
    }
    let busy = chat.is_some_and(|c| c.open) || inventory.is_some_and(|i| i.open) || paused.open || death.open;
    if !pressed || busy {
        return;
    }
    let blocks = editable_blocks(&registry, &tables.0);
    // The block being looked at (its bottom half, its dry form); otherwise the last one.
    let aimed = target.and_then(|t| t.0.as_ref().map(|hit| map.get_block(hit.pos))).map(|id| {
        let dry = tables.0.base_of[id as usize];
        registry.lower_half(dry).unwrap_or(dry)
    });
    if let Some(id) = aimed.filter(|id| blocks.contains(id)) {
        editor.block = registry.defs[id as usize].id.clone();
    }
    if registry.by_name(&editor.block).is_err() {
        editor.block = blocks.first().map(|&id| registry.defs[id as usize].id.clone()).unwrap_or_default();
    }
    if registry.by_name(&editor.light_block).is_err() {
        editor.light_block = "torch".into();
    }
    if editor.picked.is_none() {
        editor.picked = world_editor::first_colour(editor.page);
    }
    editor.open = true;
    editor.status.clear();
    if let Ok(mut window) = windows.single_mut() {
        editor.was_grabbed = window.cursor_options.grab_mode != bevy::window::CursorGrabMode::None;
        set_cursor(&mut window, false);
    }
}

fn close_on_exit(mut commands: Commands, mut editor: ResMut<ShaderEditor>, roots: Query<Entity, With<EditorRoot>>) {
    editor.open = false;
    for root in &roots {
        commands.entity(root).despawn();
    }
}

/// Holding the right button outside the panel turns the view, to see a change from elsewhere.
fn editor_look(
    editor: Res<ShaderEditor>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut motion: EventReader<MouseMotion>,
    panel: Query<&RelativeCursorPosition, With<EditorPanel>>,
    mut players: Query<&mut crate::player::Player>,
) {
    let over_panel = panel.iter().any(RelativeCursorPosition::mouse_over);
    let delta: Vec2 = motion.read().map(|e| e.delta).sum();
    if !editor.open || over_panel || !mouse.pressed(MouseButton::Right) {
        return;
    }
    let Ok(mut player) = players.single_mut() else { return };
    player.yaw -= delta.x * 0.0025;
    player.pitch = (player.pitch - delta.y * 0.0025).clamp(-1.553, 1.553);
}

#[derive(Component)]
struct EditorRoot;
#[derive(Component)]
struct EditorPanel;

#[derive(Component, Clone, Copy, PartialEq, Debug)]
pub(crate) enum EditorButton {
    Side(bool),
    Page(Page),
    Jump(crate::look::Tab),
    Freeze,
    Pick(Colour),
    ResetPage,
    PreviousBlock,
    NextBlock,
    Part(Option<Part>),
    Biome(Option<Biome>),
    ClearColor,
    Reset,
    ResetAll,
    Export,
    Copy,
    Close,
}

#[derive(Component, Clone, Copy, PartialEq, Debug)]
enum Channel {
    Red,
    Green,
    Blue,
    Brightness,
}

impl Channel {
    const ALL: [Channel; 4] = [Channel::Red, Channel::Green, Channel::Blue, Channel::Brightness];

    fn name(self) -> &'static str {
        match self {
            Channel::Red => "Red",
            Channel::Green => "Green",
            Channel::Blue => "Blue",
            Channel::Brightness => "Bright",
        }
    }

    /// How full the bar is, 0 to 1.
    fn fraction(self, color: [u8; 3], brightness: f32) -> f32 {
        match self {
            Channel::Red => color[0] as f32 / 255.0,
            Channel::Green => color[1] as f32 / 255.0,
            Channel::Blue => color[2] as f32 / 255.0,
            Channel::Brightness => (brightness / MAX_BRIGHTNESS).clamp(0.0, 1.0),
        }
    }
}

#[derive(Component)]
struct Fill(Channel);
#[derive(Component)]
struct Value(Channel);
#[derive(Component)]
struct Swatch;
#[derive(Component)]
struct HexText;
#[derive(Component)]
struct StatusText;

pub(crate) fn text(parent: &mut ChildSpawnerCommands, s: &str, size: f32, color: Color, extra: impl Bundle) {
    parent.spawn((Text::new(s.to_string()), TextFont { font_size: size, ..default() }, TextColor(color), extra));
}

pub(crate) fn dev_button(parent: &mut ChildSpawnerCommands, action: EditorButton, label: &str, width: f32, selected: bool) {
    let style = match action {
        EditorButton::Part(_) | EditorButton::Biome(_) | EditorButton::Side(_) | EditorButton::Page(_) | EditorButton::Pick(_) | EditorButton::Freeze => {
            ButtonStyle::Choice
        }
        _ => ButtonStyle::Normal,
    };
    let opts = ButtonOpts::new(style).size(width, 28.0).font(12.0).selected(selected).grow();
    theme::button(parent, action, label, opts);
}

pub(crate) fn row() -> Node {
    Node { column_gap: Val::Px(4.0), row_gap: Val::Px(4.0), flex_wrap: FlexWrap::Wrap, align_items: AlignItems::Center, ..default() }
}

fn biome_label(biome: Biome) -> String {
    biome.name().replace('_', " ")
}

/// The panel is rebuilt only when what it offers changes, never while a slider is dragged.
#[allow(clippy::too_many_arguments)]
fn rebuild_panel(
    mut commands: Commands,
    editor: Res<ShaderEditor>,
    registry: Option<Res<BlockRegistry>>,
    tables: Option<Res<BlockTables>>,
    roots: Query<Entity, With<EditorRoot>>,
    mut built: Local<Option<String>>,
) {
    let (Some(registry), Some(tables)) = (registry, tables) else { return };
    let e = &*editor;
    let want = e.open.then(|| {
        format!("{} {:?} {:?} {} {:?} {:?} {} {}", e.block, e.part, e.biome, e.world, e.page, e.picked, e.light_block, e.freeze)
    });
    if *built == want && (want.is_none() || !roots.is_empty()) {
        return;
    }
    for root in &roots {
        commands.entity(root).despawn();
    }
    *built = want.clone();
    if want.is_none() {
        return;
    }
    let (block, part, biome) = (editor.block.clone(), editor.part, editor.biome);
    // (The World side doesn't care which block the Block side is on.)
    let id = registry.by_name(&block).ok();
    let tinted = |part| id.is_some_and(|id| shaders::part_is_tinted(&tables.0, id, part));
    let has_overlay = tinted(Part::Overlay);
    let biome_tinted = Part::ALL.into_iter().any(tinted);

    commands
        .spawn((
            EditorRoot,
            Node { position_type: PositionType::Absolute, right: Val::Px(8.0), top: Val::Px(8.0), ..default() },
            GlobalZIndex(20),
        ))
        .with_children(|root| {
            root.spawn((
                EditorPanel,
                RelativeCursorPosition::default(),
                Interaction::default(),
                Node { width: Val::Px(PANEL_WIDTH), flex_direction: FlexDirection::Column, row_gap: Val::Px(8.0), padding: UiRect::all(Val::Px(12.0)), ..default() },
                BackgroundColor(Color::srgba(0.07, 0.05, 0.035, 0.93)),
            ))
            .with_children(|p| {
                p.spawn(row()).with_children(|r| {
                    text(r, "Shaders (dev mode)", 16.0, theme::ACCENT, Node { margin: UiRect::right(Val::Px(12.0)), ..default() });
                    dev_button(r, EditorButton::Side(false), "Block", 70.0, !editor.world);
                    dev_button(r, EditorButton::Side(true), "World", 70.0, editor.world);
                });
                if editor.world {
                    world_editor::build(p, &editor, &registry, &tables.0);
                    footer(p, true);
                    return;
                }
                p.spawn(row()).with_children(|r| {
                    dev_button(r, EditorButton::PreviousBlock, "<", 34.0, false);
                    text(r, &block, 14.0, theme::TEXT, Node { width: Val::Px(PANEL_WIDTH - 130.0), ..default() });
                    dev_button(r, EditorButton::NextBlock, ">", 34.0, false);
                });
                p.spawn(row()).with_children(|r| {
                    dev_button(r, EditorButton::Part(None), "all", 56.0, part.is_none());
                    for each in Part::ALL.into_iter().filter(|&x| x != Part::Overlay || has_overlay) {
                        dev_button(r, EditorButton::Part(Some(each)), each.name(), 56.0, part == Some(each));
                    }
                });
                let what = if biome_tinted {
                    "Colour replaces the biome colour on the layers the biome colours (\"all\" means those)."
                } else {
                    "Colour multiplies the texture."
                };
                text(p, what, 11.0, theme::TEXT_DIM, ());
                p.spawn(row()).with_children(|r| {
                    dev_button(r, EditorButton::Biome(None), "every biome", 100.0, biome.is_none());
                    for each in SHADER_BIOMES {
                        dev_button(r, EditorButton::Biome(Some(each)), &biome_label(each), 70.0, biome == Some(each));
                    }
                });
                p.spawn(row()).with_children(|r| {
                    r.spawn((Swatch, Node { width: Val::Px(64.0), height: Val::Px(28.0), ..default() }, BackgroundColor(Color::WHITE)));
                    text(r, "", 13.0, theme::TEXT, HexText);
                });
                for channel in Channel::ALL {
                    p.spawn(row()).with_children(|r| {
                        text(r, channel.name(), 12.0, theme::TEXT, Node { width: Val::Px(48.0), ..default() });
                        r.spawn((
                            Button,
                            channel,
                            RelativeCursorPosition::default(),
                            Node { width: Val::Px(SLIDER_WIDTH), height: Val::Px(16.0), ..default() },
                            BackgroundColor(Color::srgb(0.18, 0.15, 0.12)),
                        ))
                        .with_children(|bar| {
                            let color = match channel {
                                Channel::Red => Color::srgb(0.8, 0.25, 0.2),
                                Channel::Green => Color::srgb(0.3, 0.7, 0.25),
                                Channel::Blue => Color::srgb(0.25, 0.45, 0.85),
                                Channel::Brightness => Color::srgb(0.85, 0.8, 0.65),
                            };
                            bar.spawn((Fill(channel), Node { width: Val::Percent(0.0), height: Val::Percent(100.0), ..default() }, BackgroundColor(color)));
                        });
                        text(r, "", 12.0, theme::TEXT, Value(channel));
                    });
                }
                footer(p, false);
            });
        });
}

/// The buttons both sides end with.
fn footer(p: &mut ChildSpawnerCommands, world: bool) {
    p.spawn(row()).with_children(|r| {
        dev_button(r, EditorButton::ClearColor, "Clear colour", 100.0, false);
        dev_button(r, EditorButton::Reset, "Reset this", 90.0, false);
        if world {
            dev_button(r, EditorButton::ResetPage, "Reset page", 90.0, false);
        }
        dev_button(r, EditorButton::ResetAll, "Reset all", 80.0, false);
    });
    p.spawn(row()).with_children(|r| {
        dev_button(r, EditorButton::Export, "Export pack", 110.0, false);
        dev_button(r, EditorButton::Copy, "Copy JSON", 100.0, false);
        dev_button(r, EditorButton::Close, "Close", 70.0, false);
    });
    text(p, "", 12.0, theme::WARN, (StatusText, Node { max_width: Val::Px(PANEL_WIDTH - 24.0), ..default() }));
    text(p, "Right-drag outside this panel to look around. F8 closes.", 11.0, theme::TEXT_DIM, ());
}

/// The colour shown for the selection: what is set, else what the game would use here.
fn shown(
    editor: &ShaderEditor,
    pack: Option<&PackShaders>,
    registry: &BlockRegistry,
    tables: &Tables,
    climate: Option<&WorldClimate>,
    at: (i32, i32),
) -> ([u8; 3], f32, bool) {
    let mut set = pack.map(|p| p.0.clone()).unwrap_or_default();
    set.merge(&editor.draft);
    let tint = effective(&set, &editor.block, editor.part, editor.biome);
    let brightness = tint.brightness.unwrap_or(1.0);
    if let Some(color) = tint.color.as_deref().and_then(shaders::parse_color) {
        return (color, brightness, true);
    }
    let tinted = registry.by_name(&editor.block).is_ok_and(|id| {
        let parts = editor.part.map_or(Part::ALL.to_vec(), |p| vec![p]);
        parts.into_iter().any(|p| shaders::part_is_tinted(tables, id, p))
    });
    let color = match climate {
        Some(c) if tinted => shaders::linear_to_srgb(grass_tint(&c.0, at.0, at.1)),
        _ => [255; 3],
    };
    (color, brightness, false)
}

fn column_of(players: &Query<&crate::player::Player>) -> (i32, i32) {
    players.single().map(|p| (p.pos.x.floor() as i32, p.pos.z.floor() as i32)).unwrap_or_default()
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn sync_panel(
    editor: Res<ShaderEditor>,
    pack: Option<Res<PackShaders>>,
    registry: Option<Res<BlockRegistry>>,
    tables: Option<Res<BlockTables>>,
    climate: Option<Res<WorldClimate>>,
    players: Query<&crate::player::Player>,
    mut fills: Query<(&Fill, &mut Node)>,
    mut texts: Query<(&mut Text, Option<&Value>, Has<HexText>, Has<StatusText>)>,
    mut swatch: Query<&mut BackgroundColor, With<Swatch>>,
) {
    if editor.open {
        for (mut text, _, _, status) in &mut texts {
            if status && text.0 != editor.status {
                text.0.clone_from(&editor.status);
            }
        }
    }
    let (true, Some(registry), Some(tables)) = (editor.open && !editor.world, registry, tables) else { return };
    let at = column_of(&players);
    let (color, brightness, set) = shown(&editor, pack.as_deref(), &registry, &tables.0, climate.as_deref(), at);
    for (fill, mut node) in &mut fills {
        let width = Val::Percent(fill.0.fraction(color, brightness) * 100.0);
        if node.width != width {
            node.width = width;
        }
    }
    for mut background in &mut swatch {
        let [r, g, b] = color;
        background.set_if_neq(BackgroundColor(Color::srgb_u8(r, g, b)));
    }
    let here = climate.map(|c| biome_label(region_biome_at(&c.0, at.0, at.1))).unwrap_or_default();
    for (mut text, value, hex, _) in &mut texts {
        let new = if let Some(Value(channel)) = value {
            match channel {
                Channel::Red => color[0].to_string(),
                Channel::Green => color[1].to_string(),
                Channel::Blue => color[2].to_string(),
                Channel::Brightness => format!("{brightness:.2}"),
            }
        } else if hex {
            let from = if set { "set" } else { "game's own" };
            format!("{}  ({from})   you're in: {here}", shaders::format_color(color))
        } else {
            continue;
        };
        if text.0 != new {
            text.0 = new;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn editor_sliders(
    mut editor: ResMut<ShaderEditor>,
    pack: Option<Res<PackShaders>>,
    registry: Option<Res<BlockRegistry>>,
    tables: Option<Res<BlockTables>>,
    climate: Option<Res<WorldClimate>>,
    players: Query<&crate::player::Player>,
    sliders: Query<(&Channel, &Interaction, &RelativeCursorPosition)>,
) {
    let (true, Some(registry), Some(tables)) = (editor.open && !editor.world, registry, tables) else { return };
    for (&channel, interaction, cursor) in &sliders {
        let (Interaction::Pressed, Some(at)) = (interaction, cursor.normalized) else { continue };
        let f = at.x.clamp(0.0, 1.0);
        let (mut color, brightness, _) =
            shown(&editor, pack.as_deref(), &registry, &tables.0, climate.as_deref(), column_of(&players));
        if channel == Channel::Brightness {
            let value = (f * MAX_BRIGHTNESS * 100.0).round() / 100.0;
            if (value - brightness).abs() > 1e-3 {
                editor.change(|t| t.brightness = Some(value));
            }
        } else {
            let i = Channel::ALL.iter().position(|&c| c == channel).unwrap_or(0);
            let value = (f * 255.0).round() as u8;
            if color[i] != value {
                color[i] = value;
                editor.change(|t| t.color = Some(shaders::format_color(color)));
            }
        }
    }
}

fn editor_buttons(
    mut editor: ResMut<ShaderEditor>,
    registry: Option<Res<BlockRegistry>>,
    tables: Option<Res<BlockTables>>,
    buttons: Query<(&Interaction, &EditorButton), Changed<Interaction>>,
    mut clock: Option<ResMut<DayNightClock>>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
) {
    let (true, Some(registry), Some(tables)) = (editor.open, registry, tables) else { return };
    for (_, &button) in buttons.iter().filter(|(i, _)| **i == Interaction::Pressed) {
        match button {
            EditorButton::Side(world) => {
                editor.world = world;
                editor.touched = None;
            }
            EditorButton::Page(page) => {
                editor.show_page(page);
                // Looking at a time of day's settings shows that time, held still.
                if let Page::Look(tab) = page {
                    if let (Some(time), Some(clock)) = (tab.time(), clock.as_mut()) {
                        clock.elapsed = time;
                        editor.freeze = true;
                    }
                }
            }
            EditorButton::Jump(tab) => {
                if let (Some(time), Some(clock)) = (tab.time(), clock.as_mut()) {
                    clock.elapsed = time;
                    editor.freeze = true;
                }
            }
            EditorButton::Freeze => editor.freeze = !editor.freeze,
            EditorButton::Pick(colour) => {
                editor.picked = Some(colour);
                editor.touched = match colour {
                    Colour::Knob(key) => Some(key),
                    _ => None,
                };
            }
            EditorButton::PreviousBlock | EditorButton::NextBlock if editor.world => {
                // Every block can glow, whatever draws it.
                let blocks: Vec<_> = (1..registry.defs.len()).filter(|&i| registry.defs[i].layered.is_none() && registry.defs[i].members.is_empty() && registry.family(i as BlockId) as usize == i).collect();
                let now = blocks.iter().position(|&i| registry.defs[i].id == editor.light_block).unwrap_or(0);
                let step = if button == EditorButton::NextBlock { 1 } else { blocks.len().saturating_sub(1) };
                if let Some(&i) = blocks.get((now + step) % blocks.len().max(1)) {
                    editor.light_block = registry.defs[i].id.clone();
                    editor.picked = Some(Colour::Light);
                }
            }
            EditorButton::PreviousBlock | EditorButton::NextBlock => {
                let blocks = editable_blocks(&registry, &tables.0);
                let now = registry.by_name(&editor.block).ok().and_then(|id| blocks.iter().position(|&b| b == id)).unwrap_or(0);
                let step = if button == EditorButton::NextBlock { 1 } else { blocks.len().saturating_sub(1) };
                if let Some(&id) = blocks.get((now + step) % blocks.len().max(1)) {
                    editor.block = registry.defs[id as usize].id.clone();
                    editor.part = None;
                }
            }
            EditorButton::Part(part) => editor.part = part,
            EditorButton::Biome(biome) => editor.biome = biome,
            EditorButton::ClearColor if editor.world => {
                if let Some(colour) = editor.picked {
                    editor.edit_draft(|d, block| world_editor::set_colour(d, block, colour, None));
                }
            }
            EditorButton::ClearColor => editor.change(|t| t.color = None),
            EditorButton::Reset if editor.world => {
                let (page, touched) = (editor.page, editor.touched);
                editor.edit_draft(|d, block| match (page, touched) {
                    (Page::Blocks, _) => {
                        d.lights.remove(block);
                    }
                    (_, Some(key)) => {
                        d.world.remove(key);
                    }
                    _ => {}
                });
            }
            EditorButton::Reset => editor.change(|t| *t = Tint::default()),
            EditorButton::ResetPage => {
                let page = editor.page;
                editor.edit_draft(|d, _| match page {
                    Page::Look(tab) => d.world.retain(|k, _| crate::look::knob(k).is_none_or(|k| k.tab != tab)),
                    Page::Blocks => d.lights.clear(),
                });
            }
            EditorButton::ResetAll => editor.reset_all(),
            EditorButton::Export => {
                editor.status = if editor.draft.is_empty() {
                    "Nothing to export yet".into()
                } else {
                    match export_pack(&crate::packs::user_packs_dir(), &editor.draft) {
                        Ok(file) => {
                            let file = std::fs::canonicalize(&file).unwrap_or(file);
                            format!("Saved {} (turn it on under Settings > Packs to use it outside dev mode)", file.display())
                        }
                        Err(e) => format!("Couldn't export: {e}"),
                    }
                };
            }
            EditorButton::Copy => {
                crate::chat::clipboard_copy(&editor.draft.to_json());
                editor.status = "Copied".into();
            }
            EditorButton::Close => {
                editor.open = false;
                if editor.was_grabbed {
                    if let Ok(mut window) = windows.single_mut() {
                        set_cursor(&mut window, true);
                    }
                }
            }
        }
    }
}

/// The World side's bars.
#[allow(clippy::too_many_arguments)]
fn world_sliders(
    mut editor: ResMut<ShaderEditor>,
    pack: Option<Res<PackShaders>>,
    registry: Option<Res<BlockRegistry>>,
    mut clock: Option<ResMut<DayNightClock>>,
    bars: Query<(&Bar, &Interaction, &RelativeCursorPosition)>,
) {
    let (true, Some(registry)) = (editor.open && editor.world, registry) else { return };
    for (&bar, interaction, cursor) in &bars {
        let (Interaction::Pressed, Some(at)) = (interaction, cursor.normalized) else { continue };
        let f = at.x.clamp(0.0, 1.0);
        let block = editor.light_block.clone();
        let view = world_view(&editor, pack.as_deref(), &registry, &block, clock.as_deref());
        match bar {
            Bar::Time => {
                if let Some(clock) = clock.as_mut() {
                    clock.elapsed = f * (crate::sky::CYCLE_SECONDS - 1.0);
                    editor.freeze = true;
                }
            }
            Bar::Channel(i) => {
                let Some(which) = editor.picked else { continue };
                let mut colour = view.colour(which).0;
                let value = (f * 255.0).round() as u8;
                if colour[i] != value {
                    colour[i] = value;
                    editor.edit_draft(|d, block| world_editor::set_colour(d, block, which, Some(colour)));
                }
            }
            _ => {
                let (now, min, max) = view.number(bar);
                let value = min + (max - min) * f;
                if let Bar::Number(key) = bar {
                    editor.touched = Some(key);
                }
                if (value - now).abs() > (max - min) * 0.004 {
                    editor.edit_draft(|d, block| world_editor::set_number(d, block, bar, value));
                }
            }
        }
    }
}

fn world_view<'a>(
    editor: &ShaderEditor,
    pack: Option<&PackShaders>,
    registry: &'a BlockRegistry,
    block: &'a str,
    clock: Option<&DayNightClock>,
) -> View<'a> {
    let mut set = pack.map(|p| p.0.clone()).unwrap_or_default();
    set.merge(&editor.draft);
    View { set, registry, block, elapsed: clock.map_or(0.0, |c| c.elapsed), daylight: clock.map_or(1.0, DayNightClock::daylight) }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn sync_world(
    editor: Res<ShaderEditor>,
    pack: Option<Res<PackShaders>>,
    registry: Option<Res<BlockRegistry>>,
    clock: Option<Res<DayNightClock>>,
    mut fills: Query<(&BarFill, &mut Node)>,
    mut texts: Query<(&mut Text, Option<&BarValue>, Option<&ColourHex>, Has<HelpText>)>,
    mut swatches: Query<(&ColourSwatch, &mut BackgroundColor)>,
) {
    let (true, Some(registry)) = (editor.open && editor.world, registry) else { return };
    let view = world_view(&editor, pack.as_deref(), &registry, &editor.light_block, clock.as_deref());
    world_editor::sync(&view, &editor, clock.as_deref(), &mut fills, &mut texts, &mut swatches);
}

/// The clock stands still only while the World side is open with "Stop time" on.
fn hold_time(editor: Res<ShaderEditor>, mut frozen: ResMut<TimeFrozen>) {
    let hold = editor.open && editor.world && editor.freeze;
    if frozen.0 != hold {
        frozen.0 = hold;
    }
}

/// Puts pack shaders plus the draft into the tables the mesher reads, and remeshes. Also
/// after the tables are replaced (entering a world, changing packs).
#[allow(clippy::too_many_arguments)]
fn apply_draft(
    dev: Res<DevMode>,
    time: Res<Time>,
    editor: Res<ShaderEditor>,
    pack: Option<Res<PackShaders>>,
    registry: Option<Res<BlockRegistry>>,
    tables: Option<ResMut<BlockTables>>,
    store: Option<Res<SaveStore>>,
    mouse: Option<Res<ButtonInput<MouseButton>>>,
    mut map: ResMut<ChunkMap>,
    mut applied: Local<Option<(Arc<Tables>, u64)>>,
    mut waited: Local<f32>,
    mut saved: Local<u64>,
) {
    *waited += time.delta_secs();
    let (true, Some(registry), Some(mut tables)) = (dev.0, registry, tables) else { return };
    let new_tables = applied.as_ref().is_none_or(|(t, _)| !Arc::ptr_eq(t, &tables.0));
    let changed = applied.as_ref().is_some_and(|&(_, r)| r != editor.revision);
    if !new_tables && !(changed && *waited >= APPLY_EVERY) {
        return;
    }
    let mut set = pack.map(|p| p.0.clone()).unwrap_or_default();
    set.merge(&editor.draft);
    let old = &tables.0;
    let mut next = (**old).clone();
    shaders::apply(&set, &registry, &mut next);
    let light = next.light != old.light || next.transmission != old.transmission || next.light_step != old.light_step;
    // Starting every chunk's light over is too slow to do while a bar is moving.
    if light && !new_tables && mouse.is_some_and(|m| m.pressed(MouseButton::Left)) {
        return;
    }
    let (a, b) = (&next.look, &old.look);
    let meshes = next.shaders != old.shaders
        || (a.ambient, a.corner_shadow, a.side_shadow) != (b.ambient, b.corner_shadow, b.side_shadow);
    if light || meshes || next.look != old.look {
        tables.0 = Arc::new(next);
        // (Light is started over by `light::relight_on_change`.)
        if meshes {
            map.remesh_all();
        }
    }
    *applied = Some((tables.0.clone(), editor.revision));
    *waited = 0.0;
    if changed && *saved != editor.revision {
        *saved = editor.revision;
        if let Some(store) = store {
            let path = draft_path(&store);
            let written = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&path, editor.draft.to_json()));
            if let Err(e) = written {
                warn!("shader draft couldn't be saved: {e}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shaders::compile_shaders;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    fn scratch() -> PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("craftmjne-editor-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn content() -> (BlockRegistry, Arc<Tables>) {
        let mut registry = BlockRegistry::with_defaults();
        let atlas = crate::atlas::build_atlas(&crate::atlas::default_painters());
        let tables = registry.compile(&atlas.indices, atlas.tile_size);
        (registry, tables)
    }

    #[test]
    fn an_exported_pack_is_a_resource_pack_the_game_loads() {
        let dir = scratch();
        let mut set = ShaderSet::default();
        set.edit("grass", "top", Some(Biome::Forest), |t| t.color = Some("#123456".into()));
        export_pack(&dir, &set).unwrap();
        let pack = crate::packs::read_pack(&dir.join(EXPORT_NAME));
        assert_eq!((pack.name.as_str(), pack.warning), ("Dev shaders", None));
        let content = crate::content::build_content(&crate::content::ContentPaths::vanilla().with_packs(&[dir.join(EXPORT_NAME)]));
        assert_eq!(content.shaders, set);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_block_list_leaves_out_top_halves_and_wet_variants() {
        let (registry, tables) = content();
        let names: Vec<_> = editable_blocks(&registry, &tables).iter().map(|&id| registry.defs[id as usize].id.as_str()).collect();
        assert!(names.contains(&"grass") && names.contains(&"grass_large"), "{names:?}");
        assert!(!names.contains(&"grass_large_top") && !names.contains(&"pebble@water"), "{names:?}");
    }

    #[test]
    fn a_top_half_is_shaded_like_its_bottom() {
        let (registry, tables) = content();
        let mut set = ShaderSet::default();
        set.edit("grass_large", "all", None, |t| t.brightness = Some(0.5));
        let compiled = compile_shaders(&set, &registry, &tables);
        let top = registry.id("grass_large_top") as usize;
        assert!(compiled[top].is_some());
        assert_eq!(compiled[top], compiled[registry.id("grass_large") as usize]);
    }

    #[test]
    fn the_shown_value_falls_back_the_way_the_mesher_does() {
        let mut set = ShaderSet::default();
        set.edit("grass", "all", None, |t| t.color = Some("#000001".into()));
        set.edit("grass", "top", None, |t| t.brightness = Some(1.5));
        set.edit("grass", "all", Some(Biome::Snow), |t| t.color = Some("#000002".into()));
        let at = |biome| effective(&set, "grass", Some(Part::Top), biome);
        assert_eq!(at(None).color.as_deref(), Some("#000001"));
        assert_eq!(at(None).brightness, Some(1.5));
        assert_eq!(at(Some(Biome::Snow)).color.as_deref(), Some("#000002"), "a biome beats the part's every-biome value");
    }

    /// An app with just enough to run the editor's systems against real content.
    fn app(dev: bool) -> (App, PathBuf) {
        let (registry, tables) = content();
        let dir = scratch();
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin))
            .insert_state(AppState::InGame)
            .add_event::<MouseMotion>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<PauseState>()
            .init_resource::<DeathState>()
            .init_resource::<ChunkMap>()
            .insert_resource(SaveStore::at(dir.clone()))
            .insert_resource(registry)
            .insert_resource(BlockTables(tables))
            .insert_resource(DevMode(dev))
            .add_plugins(ShaderEditorPlugin);
        app.update();
        (app, dir)
    }

    fn press(app: &mut App, key: KeyCode) {
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(key);
        app.update();
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.release(key);
        keys.clear();
        app.update();
    }

    #[test]
    fn f8_opens_the_editor_only_in_dev_mode_and_closes_it_again() {
        let (mut normal, a) = app(false);
        press(&mut normal, KeyCode::F8);
        assert!(!normal.world().resource::<ShaderEditor>().open);
        let (mut dev, b) = app(true);
        press(&mut dev, KeyCode::F8);
        assert!(dev.world().resource::<ShaderEditor>().open);
        assert_eq!(dev.world_mut().query::<&Channel>().iter(dev.world()).count(), 4, "the panel has its sliders");
        press(&mut dev, KeyCode::F8);
        assert!(!dev.world().resource::<ShaderEditor>().open);
        assert_eq!(dev.world_mut().query::<&EditorRoot>().iter(dev.world()).count(), 0);
        let _ = (std::fs::remove_dir_all(a), std::fs::remove_dir_all(b));
    }

    #[test]
    fn the_world_side_builds_whatever_block_the_block_side_is_on() {
        let (mut app, dir) = app(true);
        {
            let mut editor = app.world_mut().resource_mut::<ShaderEditor>();
            editor.open = true;
            editor.show_page(Page::Look(crate::look::Tab::Night));
        }
        app.update();
        let bars = app.world_mut().query::<&Bar>().iter(app.world()).count();
        assert!(bars > 3, "the night page's bars: {bars}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_world_setting_reaches_the_tables_and_stop_time_holds_the_clock() {
        let (mut app, dir) = app(true);
        {
            let mut editor = app.world_mut().resource_mut::<ShaderEditor>();
            editor.open = true;
            editor.show_page(Page::Look(crate::look::Tab::Night));
            editor.freeze = true;
            editor.set_world("night.stars", crate::look::Value::Number(1.0));
        }
        for _ in 0..3 {
            std::thread::sleep(std::time::Duration::from_secs_f32(APPLY_EVERY));
            app.update();
        }
        assert_eq!(app.world().resource::<BlockTables>().0.look.number("night.stars"), 1.0);
        assert!(app.world().resource::<TimeFrozen>().0);
        app.world_mut().resource_mut::<ShaderEditor>().open = false;
        app.update();
        assert!(!app.world().resource::<TimeFrozen>().0, "closing lets time run again");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_change_reaches_the_tables_is_kept_and_reset_takes_it_back() {
        let (mut app, dir) = app(true);
        let grass = app.world().resource::<BlockRegistry>().id("grass") as usize;
        let shaded = |app: &App| app.world().resource::<BlockTables>().0.shaders[grass].is_some();
        let settle = |app: &mut App| {
            for _ in 0..3 {
                std::thread::sleep(std::time::Duration::from_secs_f32(APPLY_EVERY));
                app.update();
            }
        };
        {
            let mut editor = app.world_mut().resource_mut::<ShaderEditor>();
            editor.block = "grass".into();
            editor.change(|t| t.color = Some("#00ff00".into()));
        }
        app.world_mut().resource_mut::<ChunkMap>().needs_scan = false;
        settle(&mut app);
        assert!(shaded(&app));
        assert!(app.world().resource::<ChunkMap>().needs_scan, "the world has to be told to redraw");
        let path = draft_path(app.world().resource::<SaveStore>());
        assert!(std::fs::read_to_string(&path).unwrap().contains("#00ff00"));
        app.world_mut().resource_mut::<ShaderEditor>().reset_all();
        settle(&mut app);
        assert!(!shaded(&app));
        let _ = std::fs::remove_dir_all(dir);
    }
}
