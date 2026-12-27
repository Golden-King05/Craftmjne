//! In-world inventory screen. Press E to open/close it (Escape also closes
//! it, taking priority over the pause menu), or right-click a crafting
//! station. Survival shows the hotbar plus three rows of personal storage -
//! both start empty in a new world and fill up as you pick up what you mine
//! (`items.rs`); both are saved with the world. Creative shows the same
//! view *or* a scrollable list of every item, switched with a button above
//! the grid; clicking an item there gives a full stack of it in the selected
//! hotbar slot. `Inventory` is one resource shared by both modes, so
//! switching modes (including mid-session via `/mode`) never touches its
//! contents. Hovering any occupied slot shows the item's name.
//!
//! **Moving items.** Click a slot to pick its stack up onto the cursor
//! ([`HeldStack`]); click another slot to put it down - into an empty slot,
//! onto a stack of the same item (as much as fits), or swapping with a
//! different one. Shift-click moves a stack straight across: from the
//! hotbar into storage, or from storage into the hotbar ([`quick_move`]).
//! Closing the screen with something on the cursor puts it back in your
//! inventory, dropping whatever doesn't fit.
//!
//! **Crafting** (`crafting.rs`) is the panel on the right: every recipe
//! you've discovered that can be made by hand or at a station within reach.
//! Click to craft one, shift-click to craft as many as you can.

use bevy::input::mouse::MouseWheel;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, PrimaryWindow};

use crate::bench_ui::{bench_clicks, bench_typing, scroll_recipe_list, spawn_bench, BenchState, HandList};
use crate::gui_skin::{Element, Skinned};
use crate::keybinds::{Action, Actions};
use crate::ui_theme::{self as theme, ButtonStyle, ThemedButton};
use crate::chat::ChatState;
use crate::knap_ui::{abandon_when_inventory_closes, knap_focus_ring, knap_input, sync_knap_screen, KnapState};
use crate::crafting::{can_start_knapping, craft, times_craftable, KnownItems, RecipeBook};
use crate::interact::Hotbar;
use crate::item_registry::{ItemId, ItemRegistry, ItemStack, NO_ITEM};
use crate::items::{give, SpawnDrop, THROWN_PICKUP_DELAY};
use crate::player::Player;
use crate::save::{GameMode, InventorySave, SlotSave};
use crate::state::{AppState, DeathState, PauseState};
use crate::ui::ItemIcons;
use crate::world::ChunkMap;

/// Personal storage beyond the hotbar: three rows of `STORAGE_ROW_WIDTH`,
/// Minecraft's classic layout. Just constants for now - "how much inventory
/// space" is meant to be easy to make configurable later without touching
/// anything else here.
pub const STORAGE_ROW_WIDTH: usize = 9;
pub const STORAGE_ROWS: usize = 3;
pub const INVENTORY_SIZE: usize = STORAGE_ROW_WIDTH * STORAGE_ROWS;

#[derive(Resource)]
pub struct Inventory {
    pub slots: Vec<ItemStack>,
}

impl Default for Inventory {
    fn default() -> Self {
        Self { slots: vec![ItemStack::EMPTY; INVENTORY_SIZE] }
    }
}

/// The stack picked up onto the cursor while the inventory screen is open.
#[derive(Resource, Default)]
pub struct HeldStack(pub ItemStack);

/// Which slot a click landed on.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub enum SlotRef {
    Hotbar(usize),
    Storage(usize),
    Offhand,
}

/// A plain click on a slot with `held` on the cursor: pick the slot's stack
/// up, put the held one down, add as much as fits onto the same item, or
/// swap two different ones. `max_stack` is for the held item.
pub fn click_slot(held: &mut ItemStack, slot: &mut ItemStack, max_stack: u32) {
    if held.is_empty() {
        *held = std::mem::take(slot);
    } else if slot.is_empty() {
        *slot = std::mem::take(held);
    } else if slot.same_item(held) {
        let moved = held.count.min(max_stack.saturating_sub(slot.count));
        slot.count += moved;
        held.count -= moved;
        if held.count == 0 {
            *held = ItemStack::EMPTY;
        }
    } else {
        std::mem::swap(held, slot);
    }
}

/// Shift-click: moves a stack from the hotbar into storage, or from storage
/// into the hotbar - topping up stacks of the same item first, then the
/// first empty slots. What doesn't fit stays where it was.
pub fn quick_move(from: SlotRef, hotbar: &mut Hotbar, storage: &mut [ItemStack], max_stack: impl Fn(ItemId) -> u32) {
    let (source, dest) = match from {
        SlotRef::Hotbar(i) => (&mut hotbar.slots[i], storage),
        SlotRef::Storage(i) => (&mut storage[i], &mut hotbar.slots[..]),
        SlotRef::Offhand => (&mut hotbar.offhand, storage),
    };
    if source.is_empty() {
        return;
    }
    let stack = std::mem::take(source);
    let left = give(dest, &mut [], stack, max_stack(stack.id));
    if left > 0 {
        *source = ItemStack { count: left, ..stack };
    }
}

/// Slots as saved: by item id, `None` for empty.
pub fn stacks_to_save(slots: &[ItemStack], registry: &ItemRegistry) -> Vec<Option<SlotSave>> {
    slots.iter().map(|s| stack_to_save(*s, registry)).collect()
}

fn stack_to_save(stack: ItemStack, registry: &ItemRegistry) -> Option<SlotSave> {
    (!stack.is_empty()).then(|| SlotSave { block: registry.def(stack.id).id.clone(), count: stack.count, quality: stack.quality })
}

fn stack_from_save(saved: &SlotSave, registry: &ItemRegistry) -> ItemStack {
    match registry.by_name(&saved.block) {
        Some(id) if id != NO_ITEM && saved.count > 0 => {
            registry.restore(id, saved.count, saved.quality)
        }
        _ => ItemStack::EMPTY,
    }
}

/// The inverse of [`stacks_to_save`], always exactly `len` slots long. An
/// item that no longer exists (a removed mod) comes back as an empty slot,
/// and a count is clamped to what one slot can hold, so a hand-edited or
/// out-of-date save can't put anything impossible in a slot.
pub fn stacks_from_save(saved: &[Option<SlotSave>], len: usize, registry: &ItemRegistry) -> Vec<ItemStack> {
    let mut slots = vec![ItemStack::EMPTY; len];
    for (slot, saved) in slots.iter_mut().zip(saved) {
        if let Some(saved) = saved {
            *slot = stack_from_save(saved, registry);
        }
    }
    slots
}

pub fn inventory_to_save(hotbar: &Hotbar, inventory: &Inventory, held: &HeldStack, registry: &ItemRegistry) -> InventorySave {
    InventorySave {
        hotbar: stacks_to_save(&hotbar.slots, registry),
        storage: stacks_to_save(&inventory.slots, registry),
        selected: hotbar.selected,
        held: stack_to_save(held.0, registry),
        offhand: stack_to_save(hotbar.offhand, registry),
    }
}

/// Restores a saved hotbar and storage, or empties both for a world that
/// has none saved (a new world, or one from before inventories were saved).
/// A stack saved on the cursor goes back into the inventory, since the
/// screen is closed on load; if somehow there's no room, it stays held and
/// returns the next time the screen closes.
pub fn restore_inventory(
    saved: Option<&InventorySave>,
    hotbar: &mut Hotbar,
    inventory: &mut Inventory,
    held: &mut HeldStack,
    registry: &ItemRegistry,
) {
    *hotbar = Hotbar::default();
    *inventory = Inventory::default();
    held.0 = ItemStack::EMPTY;
    let Some(saved) = saved else { return };
    hotbar.slots = stacks_from_save(&saved.hotbar, hotbar.slots.len(), registry);
    inventory.slots = stacks_from_save(&saved.storage, inventory.slots.len(), registry);
    hotbar.selected = saved.selected.min(hotbar.slots.len() - 1);
    hotbar.offhand = saved.offhand.as_ref().map(|s| stack_from_save(s, registry)).unwrap_or(ItemStack::EMPTY);
    if let Some(stack) = saved.held.as_ref().map(|s| stack_from_save(s, registry)).filter(|s| !s.is_empty()) {
        let left = give(&mut hotbar.slots, &mut inventory.slots, stack, registry.max_stack(stack.id));
        held.0 = ItemStack { count: left, ..stack };
        if left == 0 {
            held.0 = ItemStack::EMPTY;
        }
    }
}

/// Which panel Creative's inventory screen shows - toggled by
/// `CreativeTabButton`, independent of the survival-only hotbar+storage
/// view (which has no tab, since it's the only thing Survival ever shows).
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum CreativeTab {
    #[default]
    Blocks,
    Inventory,
}

#[derive(Resource, Default)]
pub struct InventoryState {
    pub open: bool,
    /// The station this was opened at (the crafting bench screen); `None` for the plain inventory.
    pub bench: Option<crate::blocks::BlockId>,
    /// The small crafting list is minimised.
    pub crafting_hidden: bool,
    was_grabbed: bool,
    tooltip: Option<Tip>,
    creative_tab: CreativeTab,
}

/// Opens the screen, freeing the cursor - from E, or from right-clicking a
/// crafting station (`interact.rs`).
pub fn open_inventory(inv: &mut InventoryState, window: &mut Window) {
    inv.was_grabbed = window.cursor_options.grab_mode != CursorGrabMode::None;
    inv.open = true;
    window.cursor_options.grab_mode = CursorGrabMode::None;
    window.cursor_options.visible = true;
}

fn close(inv: &mut InventoryState, window: &mut Window) {
    inv.bench = None;
    inv.open = false;
    inv.tooltip = None;
    if inv.was_grabbed {
        window.cursor_options.grab_mode = CursorGrabMode::Locked;
        window.cursor_options.visible = false;
    }
}

#[derive(Component)]
struct InventoryRoot;
/// The item a slot shows (and, for a tool, its quality), for its tooltip.
#[derive(Component)]
struct SlotItem(ItemId, u8);

/// What the tooltip says and the colour it's drawn in.
#[derive(Clone, PartialEq, Debug)]
struct Tip {
    text: String,
    color: [f32; 3],
    /// The item's own `font` tag, if it has one.
    font: Option<String>,
}

/// The tooltip for an item: its name, and for a tool a second line naming
/// its quality (Trash..Legendary - never the number) with both lines drawn
/// in that quality's colour.
fn tip_for(registry: &ItemRegistry, id: ItemId, quality: u8) -> Tip {
    let name = registry.def(id).display();
    let font = registry.def(id).font.clone();
    if registry.tool(id).is_none() {
        return Tip { text: name, color: [1.0; 3], font };
    }
    let r = registry.rarity(quality);
    Tip { text: format!("{name}\n{}", r.display()), color: r.color, font }
}
/// A cell in Creative's item list.
#[derive(Component)]
struct CreativeCell;
#[derive(Component)]
struct CreativeListRoot;
/// Switches Creative's inventory screen between the block list and the
/// hotbar+storage view (see `CreativeTab`).
#[derive(Component)]
struct CreativeTabButton;
#[derive(Component)]
struct TooltipText;
/// The held stack, drawn under the cursor.
#[derive(Component)]
struct HeldIcon;
/// A row in the crafting panel: the recipe's index in `RecipeBook`.
#[derive(Component)]
struct CraftButton(usize);
/// On a [`CraftButton`] that makes as many as it can.
#[derive(Component)]
struct CraftAll;
/// Minimises or restores the inventory's crafting list.
#[derive(Component)]
struct CraftingToggle;


fn reset_on_enter(mut inv: ResMut<InventoryState>, mut bench: ResMut<BenchState>) {
    *bench = BenchState::default();
    inv.open = false;
    inv.tooltip = None;
    inv.creative_tab = CreativeTab::default();
}

fn despawn_inventory_ui(mut commands: Commands, roots: Query<Entity, With<InventoryRoot>>) {
    for e in &roots {
        commands.entity(e).despawn();
    }
}

/// E opens the screen (unless chat, the pause menu or the death screen is
/// up) and frees the cursor; closing restores whatever grab state it found,
/// same pattern as `chat::toggle_chat`.
fn toggle_inventory(
    act: Actions,
    chat: Res<ChatState>,
    paused: Res<PauseState>,
    death: Res<DeathState>,
    knap: Res<KnapState>,
    bench: Res<BenchState>,
    mut inv: ResMut<InventoryState>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
) {
    if bench.typing || chat.open || paused.open || death.open || knap.is_open() || !act.just_pressed(Action::Inventory) {
        return;
    }
    let Ok(mut window) = windows.single_mut() else { return };
    if inv.open {
        close(&mut inv, &mut window);
    } else {
        open_inventory(&mut inv, &mut window);
    }
}

fn inventory_escape(
    keys: Res<ButtonInput<KeyCode>>,
    pad: Option<Res<crate::gamepad::PadState>>,
    knap: Res<KnapState>,
    bench: Res<BenchState>,
    mut inv: ResMut<InventoryState>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
) {
    // In the search box, Escape only leaves the box.
    if bench.typing {
        return;
    }
    // Escape closes the knapping screen first (`knap_ui`), not the inventory under it.
    let back = keys.just_pressed(KeyCode::Escape) || pad.as_deref().is_some_and(|p| p.started(crate::gamepad::PadButton::East));
    if !inv.open || knap.is_open() || !back {
        return;
    }
    let Ok(mut window) = windows.single_mut() else { return };
    close(&mut inv, &mut window);
}

/// With the screen closed (however that happened), a stack left on the
/// cursor goes back into the inventory; whatever doesn't fit is dropped at
/// the player's feet.
fn return_held_stack(
    inv: Res<InventoryState>,
    registry: Res<ItemRegistry>,
    mut held: ResMut<HeldStack>,
    mut hotbar: ResMut<Hotbar>,
    mut inventory: ResMut<Inventory>,
    players: Query<&Player>,
    mut drops: EventWriter<SpawnDrop>,
) {
    if inv.open || held.0.is_empty() {
        return;
    }
    let stack = std::mem::take(&mut held.0);
    let left = give(&mut hotbar.slots, &mut inventory.slots, stack, registry.max_stack(stack.id));
    if left > 0 {
        if let Ok(player) = players.single() {
            drops.write(SpawnDrop {
                pos: player.eye() - Vec3::Y * 0.3 + player.look_dir() * 0.4,
                stack: ItemStack { count: left, ..stack },
                vel: player.look_dir() * 2.0,
                pickup_delay: THROWN_PICKUP_DELAY,
            });
        }
    }
}

/// Applied unconditionally to the (single) creative list while it exists -
/// nothing else is visible/scrollable at the same time, so there's no need
/// to hit-test which panel is under the cursor first.
fn scroll_creative_list(
    mut wheel: EventReader<MouseWheel>,
    mut lists: Query<&mut ScrollPosition, With<CreativeListRoot>>,
) {
    let dy: f32 = wheel.read().map(|e| e.y).sum();
    if dy == 0.0 {
        return;
    }
    for mut pos in &mut lists {
        pos.offset_y -= dy * 24.0;
    }
}

fn click_slots(
    keys: Res<ButtonInput<KeyCode>>,
    focus: Option<Res<crate::menu_nav::MenuFocus>>,
    registry: Res<ItemRegistry>,
    mut held: ResMut<HeldStack>,
    mut hotbar: ResMut<Hotbar>,
    mut inventory: ResMut<Inventory>,
    clicks: Query<(&Interaction, &SlotRef), Changed<Interaction>>,
) {
    // X on a controller is a shift-click.
    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight) || focus.is_some_and(|f| f.secondary);
    for (interaction, &slot) in &clicks {
        if *interaction != Interaction::Pressed {
            continue;
        }
        if shift && held.0.is_empty() {
            quick_move(slot, &mut hotbar, &mut inventory.slots, |id| registry.max_stack(id));
            continue;
        }
        let target = match slot {
            SlotRef::Hotbar(i) => &mut hotbar.slots[i],
            SlotRef::Storage(i) => &mut inventory.slots[i],
            SlotRef::Offhand => &mut hotbar.offhand,
        };
        let max = registry.max_stack(if held.0.is_empty() { target.id } else { held.0.id });
        click_slot(&mut held.0, target, max);
    }
}

fn handle_creative_click(
    registry: Res<ItemRegistry>,
    mut hotbar: ResMut<Hotbar>,
    clicks: Query<(&Interaction, &SlotItem), (Changed<Interaction>, With<CreativeCell>)>,
) {
    for (interaction, item) in &clicks {
        if *interaction == Interaction::Pressed {
            let selected = hotbar.selected;
            hotbar.slots[selected] = registry.stack(item.0, registry.max_stack(item.0));
        }
    }
}

/// Crafts the clicked recipe once, or as many times as possible with shift.
#[allow(clippy::too_many_arguments)]
fn craft_clicks(
    keys: Res<ButtonInput<KeyCode>>,
    focus: Option<Res<crate::menu_nav::MenuFocus>>,
    book: Res<RecipeBook>,
    registry: Res<ItemRegistry>,
    mut hotbar: ResMut<Hotbar>,
    mut inventory: ResMut<Inventory>,
    players: Query<&Player>,
    mut drops: EventWriter<SpawnDrop>,
    mut knap: ResMut<KnapState>,
    clicks: Query<(&Interaction, &CraftButton, Has<CraftAll>), Changed<Interaction>>,
) {
    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight) || focus.is_some_and(|f| f.secondary);
    for (interaction, button, all) in &clicks {
        if *interaction != Interaction::Pressed {
            continue;
        }
        let recipe = &book.recipes[button.0];
        if let Some(spec) = &recipe.knap {
            // Shaped by hand on its own screen instead of crafted at once.
            if !knap.is_open() && can_start_knapping(recipe, &hotbar.slots, &inventory.slots) {
                knap.open(button.0, spec.outline.clone());
            }
            continue;
        }
        let max = registry.max_stack(recipe.output.id);
        let times = if shift || all { times_craftable(recipe, &hotbar.slots, &inventory.slots) } else { 1 };
        let mut overflow = 0;
        for _ in 0..times {
            match craft(recipe, &mut hotbar.slots, &mut inventory.slots, max) {
                Some(left) => overflow += left,
                None => break,
            }
        }
        if overflow > 0 {
            if let Ok(player) = players.single() {
                drops.write(SpawnDrop {
                    pos: player.pos + Vec3::Y * 0.5,
                    stack: ItemStack::new(recipe.output.id, overflow),
                    vel: Vec3::ZERO,
                    pickup_delay: THROWN_PICKUP_DELAY,
                });
            }
        }
    }
}

fn toggle_crafting(mut inv: ResMut<InventoryState>, clicks: Query<&Interaction, (Changed<Interaction>, With<CraftingToggle>)>) {
    if clicks.iter().any(|i| *i == Interaction::Pressed) {
        inv.crafting_hidden = !inv.crafting_hidden;
    }
}

fn track_hovered_item(
    registry: Res<ItemRegistry>,
    mut inv: ResMut<InventoryState>,
    focus: Option<Res<crate::menu_nav::MenuFocus>>,
    slots: Query<(Entity, &Interaction, &SlotItem)>,
) {
    if !inv.open {
        return;
    }
    let keyed = focus.and_then(|f| f.entity);
    let hovered = slots.iter().find_map(|(entity, interaction, slot)| {
        (slot.0 != NO_ITEM && (matches!(interaction, Interaction::Hovered | Interaction::Pressed) || keyed == Some(entity)))
            .then(|| tip_for(&registry, slot.0, slot.1))
    });
    if inv.tooltip != hovered {
        inv.tooltip = hovered;
    }
}

/// An item icon of `size` pixels, with a count badge above 1.
fn spawn_stack(parent: &mut ChildSpawnerCommands, icons: &ItemIcons, stack: ItemStack, size: f32) {
    let Some(icon) = (!stack.is_empty()).then(|| icons.icon(stack.id)).flatten() else { return };
    parent.spawn((icon, Node { width: Val::Px(size), height: Val::Px(size), ..default() }));
    if stack.count > 1 {
        parent.spawn((
            Text::new(stack.count.to_string()),
            TextFont { font_size: 12.0, ..default() },
            TextColor(Color::WHITE),
            Node { position_type: PositionType::Absolute, right: Val::Px(3.0), bottom: Val::Px(1.0), ..default() },
        ));
    }
}

fn spawn_slot_row(
    parent: &mut ChildSpawnerCommands,
    icons: &ItemIcons,
    slots: impl Iterator<Item = (SlotRef, ItemStack)>,
) {
    parent
        .spawn(Node { column_gap: Val::Px(4.0), ..default() })
        .with_children(|row| {
            for (slot, stack) in slots {
                row.spawn((
                    Button,
                    slot,
                    SlotItem(stack.id, stack.quality),
                    Node {
                        width: Val::Px(48.0),
                        height: Val::Px(48.0),
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    Skinned::new(Element::Slot).hover(Element::SlotHover),
                ))
                .with_children(|cell| spawn_stack(cell, icons, stack, 34.0));
            }
        });
}

/// The hotbar+storage view shared by Survival (its only screen) and
/// Creative's "Inventory" tab - one `Inventory` resource either way, so
/// contents survive a mode switch untouched.
fn spawn_hotbar_and_storage(panel: &mut ChildSpawnerCommands, icons: &ItemIcons, hotbar: &Hotbar, inventory: &Inventory) {
    let label = |panel: &mut ChildSpawnerCommands, text: &str| {
        panel.spawn((
            Text::new(text),
            TextFont { font_size: 12.0, ..default() },
            TextColor(Color::srgba(1.0, 1.0, 1.0, 0.6)),
        ));
    };
    label(panel, "Storage");
    for (row, slots) in inventory.slots.chunks(STORAGE_ROW_WIDTH).enumerate() {
        let start = row * STORAGE_ROW_WIDTH;
        let slots = slots.iter().enumerate().map(|(i, s)| (SlotRef::Storage(start + i), *s));
        spawn_slot_row(panel, icons, slots);
    }
    label(panel, "Hotbar");
    spawn_slot_row(panel, icons, hotbar.slots.iter().enumerate().map(|(i, s)| (SlotRef::Hotbar(i), *s)));
    label(panel, &crate::lang::tr("Offhand"));
    spawn_slot_row(panel, icons, std::iter::once((SlotRef::Offhand, hotbar.offhand)));
}

/// A plain labelled button.
fn text_button(parent: &mut ChildSpawnerCommands, marker: impl Bundle, label: String) {
    parent
        .spawn((
            Button,
            marker,
            Node { padding: UiRect::axes(Val::Px(14.0), Val::Px(6.0)), justify_content: JustifyContent::Center, ..default() },
            ThemedButton { style: ButtonStyle::Normal, selected: false, accent: None },
        ))
        .with_children(|b| {
            b.spawn((Text::new(label), TextFont { font_size: 14.0, ..default() }, TextColor(Color::WHITE)));
        });
}

/// The inventory's crafting panel: what can be made by hand, craftable ones lit.
fn spawn_crafting_panel(
    parent: &mut ChildSpawnerCommands,
    icons: &ItemIcons,
    book: &RecipeBook,
    known: &KnownItems,
    hotbar: &Hotbar,
    inventory: &Inventory,
    scroll: f32,
) {
    parent
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                padding: UiRect::axes(Val::Px(34.0), Val::Px(30.0)),
                row_gap: Val::Px(6.0),
                width: Val::Px(360.0),
                height: Val::Px(600.0),
                ..default()
            },
            Skinned::new(Element::Panel),
        ))
        .with_children(|panel| {
            panel.spawn((Text::new(crate::lang::tr("Crafting")), TextFont { font_size: 24.0, ..default() }, crate::fonts::FontTag::new("title"), TextColor(theme::TEXT), theme::shadow()));
            text_button(panel, CraftingToggle, crate::lang::tr("Minimize"));
            panel.spawn((
                Text::new(crate::lang::tr("By hand")),
                TextFont { font_size: 12.0, ..default() },
                TextColor(Color::srgba(1.0, 1.0, 1.0, 0.6)),
            ));
            panel
                .spawn((
                    HandList,
                    ScrollPosition { offset_x: 0.0, offset_y: scroll },
                    Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(6.0), flex_grow: 1.0, min_height: Val::Px(0.0), overflow: Overflow::scroll_y(), ..default() },
                ))
                .with_children(|panel| {
            let mut any = false;
            for (index, recipe) in book.visible(&Default::default(), &known.0) {
                any = true;
                let craftable = times_craftable(recipe, &hotbar.slots, &inventory.slots) > 0;
                let dim = if craftable { 1.0 } else { 0.45 };
                panel
                    .spawn((
                        Button,
                        CraftButton(index),
                        Node {
                            align_items: AlignItems::Center,
                            column_gap: Val::Px(8.0),
                            padding: UiRect::all(Val::Px(4.0)),
                            flex_shrink: 0.0,
                            ..default()
                        },
                        ThemedButton { style: ButtonStyle::Normal, selected: false, accent: if craftable { None } else { Some(Color::srgb(0.55, 0.55, 0.55)) } },
                    ))
                    .with_children(|row| {
                        row.spawn(Node {
                            width: Val::Px(40.0),
                            height: Val::Px(40.0),
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::Center,
                            ..default()
                        })
                        .with_children(|cell| spawn_stack(cell, icons, recipe.output, 32.0));
                        row.spawn(Node { flex_direction: FlexDirection::Column, ..default() }).with_children(|text| {
                            text.spawn((
                                Text::new(icons.name(recipe.output.id)),
                                TextFont { font_size: 15.0, ..default() },
                                TextColor(Color::srgba(1.0, 1.0, 1.0, dim)),
                            ));
                            text.spawn(Node { column_gap: Val::Px(6.0), ..default() }).with_children(|inputs| {
                                for &tool in &recipe.tools {
                                    let have = crate::crafting::count_of(hotbar.slots.iter().chain(&inventory.slots), tool) > 0;
                                    inputs.spawn((
                                        Text::new(icons.name(tool)),
                                        TextFont { font_size: 12.0, ..default() },
                                        TextColor(if have { Color::srgba(0.75, 0.95, 0.75, dim) } else { Color::srgba(1.0, 0.55, 0.5, 0.9) }),
                                    ));
                                }
                                for input in &recipe.inputs {
                                    let have = crate::crafting::count_of(
                                        hotbar.slots.iter().chain(&inventory.slots),
                                        input.id,
                                    );
                                    let color = if have >= input.count {
                                        Color::srgba(0.75, 0.95, 0.75, dim)
                                    } else {
                                        Color::srgba(1.0, 0.55, 0.5, 0.9)
                                    };
                                    inputs.spawn((
                                        Text::new(format!("{} {}", input.count, icons.name(input.id))),
                                        TextFont { font_size: 12.0, ..default() },
                                        TextColor(color),
                                    ));
                                }
                            });
                        });
                    });
            }
            if !any {
                panel.spawn((
                    Text::new(crate::lang::tr("Nothing yet - pick things up to discover what you can make.")),
                    TextFont { font_size: 13.0, ..default() },
                    TextColor(Color::srgba(1.0, 1.0, 1.0, 0.6)),
                ));
            }
                });
        });
}

/// Resources the inventory screen is drawn from - rebuilt when any changes.
#[derive(bevy::ecs::system::SystemParam)]
struct ScreenState<'w> {
    inv: Res<'w, InventoryState>,
    hotbar: Res<'w, Hotbar>,
    inventory: Res<'w, Inventory>,
    held: Res<'w, HeldStack>,
    book: Res<'w, RecipeBook>,
    known: Res<'w, KnownItems>,
    bench: Res<'w, BenchState>,
    mode: Res<'w, GameMode>,
}

impl ScreenState<'_> {
    fn changed(&self) -> bool {
        self.inv.is_changed()
            || self.hotbar.is_changed()
            || self.inventory.is_changed()
            || self.held.is_changed()
            || self.known.is_changed()
            || self.bench.is_changed()
            || self.mode.is_changed()
    }
}

fn sync_inventory_screen(
    mut commands: Commands,
    state: ScreenState,
    icons: ItemIcons,
    roots: Query<Entity, With<InventoryRoot>>,
) {
    if !state.inv.open {
        for e in &roots {
            commands.entity(e).despawn();
        }
        return;
    }
    if !icons.ready() || (!state.changed() && !roots.is_empty()) {
        return;
    }
    for e in &roots {
        commands.entity(e).despawn();
    }

    commands
        .spawn((
            InventoryRoot,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                position_type: PositionType::Absolute,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                column_gap: Val::Px(12.0),
                ..default()
            },
            BackgroundColor(theme::OVERLAY),
        ))
        .with_children(|root| {
            let show_crafting = *state.mode == GameMode::Survival || state.inv.creative_tab == CreativeTab::Inventory;
            if let Some(station) = state.inv.bench {
                let have: Vec<ItemStack> = state.hotbar.slots.iter().chain(&state.inventory.slots).copied().collect();
                spawn_bench(root, &icons, &state.book, &state.known, &state.bench, station, &have, |panel, index, all, label| {
                    let label = crate::lang::tr(label);
                    if all {
                        text_button(panel, (CraftButton(index), CraftAll), label);
                    } else {
                        text_button(panel, CraftButton(index), label);
                    }
                });
            }
            root.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    padding: UiRect::axes(Val::Px(36.0), Val::Px(32.0)),
                    row_gap: Val::Px(12.0),
                    ..default()
                },
                Skinned::new(Element::Panel),
            ))
            .with_children(|panel| match *state.mode {
                _ if state.inv.bench.is_some() => {
                    panel.spawn((Text::new(crate::lang::tr("Inventory")), TextFont { font_size: 24.0, ..default() }, crate::fonts::FontTag::new("title"), TextColor(theme::TEXT), theme::shadow()));
                    spawn_hotbar_and_storage(panel, &icons, &state.hotbar, &state.inventory);
                }
                GameMode::Survival => {
                    panel.spawn((Text::new(crate::lang::tr("Inventory")), TextFont { font_size: 24.0, ..default() }, crate::fonts::FontTag::new("title"), TextColor(theme::TEXT), theme::shadow()));
                    spawn_hotbar_and_storage(panel, &icons, &state.hotbar, &state.inventory);
                }
                GameMode::Creative => {
                    let title = match state.inv.creative_tab {
                        CreativeTab::Blocks => "Items",
                        CreativeTab::Inventory => "Inventory",
                    };
                    panel.spawn((Text::new(crate::lang::tr(title)), TextFont { font_size: 24.0, ..default() }, crate::fonts::FontTag::new("title"), TextColor(theme::TEXT), theme::shadow()));
                    let tab_label = match state.inv.creative_tab {
                        CreativeTab::Blocks => "Show Inventory",
                        CreativeTab::Inventory => "Show Items",
                    };
                    panel
                        .spawn((
                            Button,
                            CreativeTabButton,
                            Node { padding: UiRect::axes(Val::Px(18.0), Val::Px(8.0)), ..default() },
                            ThemedButton { style: ButtonStyle::Normal, selected: false, accent: None },
                        ))
                        .with_children(|b| {
                            b.spawn((Text::new(crate::lang::tr(tab_label)), TextFont { font_size: 14.0, ..default() }, TextColor(Color::WHITE)));
                        });
                    match state.inv.creative_tab {
                        CreativeTab::Blocks => {
                            panel
                                .spawn((
                                    CreativeListRoot,
                                    ScrollPosition::default(),
                                    Node {
                                        width: Val::Px(9.0 * 50.0),
                                        height: Val::Px(400.0),
                                        flex_direction: FlexDirection::Row,
                                        flex_wrap: FlexWrap::Wrap,
                                        align_content: AlignContent::FlexStart,
                                        overflow: Overflow::scroll_y(),
                                        ..default()
                                    },
                                ))
                                .with_children(|grid| {
                                    for id in 1..icons.items.defs.len() as ItemId {
                                        grid.spawn((
                                            Button,
                                            SlotItem(id, icons.items.stack(id, 1).quality),
                                            CreativeCell,
                                            Node {
                                                width: Val::Px(46.0),
                                                height: Val::Px(46.0),
                                                margin: UiRect::all(Val::Px(2.0)),
                                                align_items: AlignItems::Center,
                                                justify_content: JustifyContent::Center,
                                                ..default()
                                            },
                                            Skinned::new(Element::Slot).hover(Element::SlotHover),
                                        ))
                                        .with_children(|cell| {
                                            spawn_stack(cell, &icons, ItemStack::new(id, 1), 34.0)
                                        });
                                    }
                                });
                        }
                        CreativeTab::Inventory => {
                            spawn_hotbar_and_storage(panel, &icons, &state.hotbar, &state.inventory);
                        }
                    }
                }
            });
            if show_crafting && state.inv.bench.is_none() {
                if state.inv.crafting_hidden {
                    text_button(root, CraftingToggle, crate::lang::tr("Show crafting"));
                } else {
                    spawn_crafting_panel(root, &icons, &state.book, &state.known, &state.hotbar, &state.inventory, state.bench.hand_scroll);
                }
            }

            root.spawn((
                TooltipText,
                crate::fonts::FontTag::new("tooltip"),
                Text::new(""),
                TextFont { font_size: 14.0, ..default() },
                TextColor(Color::WHITE),
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(0.0),
                    top: Val::Px(0.0),
                    padding: UiRect::axes(Val::Px(6.0), Val::Px(3.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.85)),
                Visibility::Hidden,
            ));
            root.spawn((
                HeldIcon,
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Px(40.0),
                    height: Val::Px(40.0),
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                // Clicks go to the slot underneath, not the icon.
                bevy::ui::FocusPolicy::Pass,
            ))
            .with_children(|cell| spawn_stack(cell, &icons, state.held.0, 34.0));
        });
}

fn sync_cursor_ui(
    inv: Res<InventoryState>,
    windows: Query<&Window, With<PrimaryWindow>>,
    focus: Option<Res<crate::menu_nav::MenuFocus>>,
    spots: Query<(&GlobalTransform, &ComputedNode)>,
    mut tooltips: Query<(&mut Text, &mut Node, &mut Visibility, &mut TextColor, &mut crate::fonts::FontTag), (With<TooltipText>, Without<HeldIcon>)>,
    mut held_icons: Query<&mut Node, (With<HeldIcon>, Without<TooltipText>)>,
) {
    // With a controller (or the keyboard) driving the highlight there is no pointer: the held
    // stack and the tooltip hang off the highlighted slot instead.
    let keyed = focus.and_then(|f| f.entity).and_then(|e| spots.get(e).ok()).map(|(gt, n)| gt.translation().truncate() * n.inverse_scale_factor());
    let cursor = keyed.or_else(|| windows.single().ok().and_then(|w| w.cursor_position()));
    if let (Ok(mut node), Some(cursor)) = (held_icons.single_mut(), cursor) {
        node.left = Val::Px(cursor.x - 20.0);
        node.top = Val::Px(cursor.y - 20.0);
    }
    let Ok((mut text, mut node, mut vis, mut color, mut tag)) = tooltips.single_mut() else { return };
    let Some(tip) = &inv.tooltip else {
        *vis = Visibility::Hidden;
        return;
    };
    *vis = Visibility::Visible;
    if text.0 != tip.text {
        text.0 = tip.text.clone();
    }
    let want = tip.font.as_deref().unwrap_or("tooltip");
    if tag.0 != want {
        tag.0 = want.to_string();
    }
    let [r, g, b] = tip.color;
    color.0 = Color::srgb(r, g, b);
    if let Some(cursor) = cursor {
        node.left = Val::Px(cursor.x + 16.0);
        node.top = Val::Px(cursor.y + 16.0);
    }
}

fn toggle_creative_tab(
    mut inv: ResMut<InventoryState>,
    clicks: Query<&Interaction, (Changed<Interaction>, With<CreativeTabButton>)>,
) {
    for interaction in &clicks {
        if *interaction == Interaction::Pressed {
            inv.creative_tab = match inv.creative_tab {
                CreativeTab::Blocks => CreativeTab::Inventory,
                CreativeTab::Inventory => CreativeTab::Blocks,
            };
        }
    }
}

pub struct InventoryPlugin;

impl Plugin for InventoryPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<crate::ui_theme::ThemePlugin>() {
            app.add_plugins(crate::ui_theme::ThemePlugin);
        }
        app.init_resource::<Inventory>()
            .init_resource::<InventoryState>()
            .init_resource::<HeldStack>()
            .init_resource::<KnownItems>()
            .init_resource::<BenchState>()
            .add_event::<bevy::input::keyboard::KeyboardInput>()
            .init_resource::<DeathState>()
            .add_event::<SpawnDrop>()
            .add_systems(OnEnter(AppState::InGame), reset_on_enter)
            .add_systems(OnExit(AppState::InGame), despawn_inventory_ui)
            .add_systems(
                Update,
                (
                    toggle_inventory.run_if(crate::shader_editor::editor_closed),
                    inventory_escape,
                    // After the two above, so the key that leaves the search box does nothing else.
                    bench_typing,
                    bench_clicks,
                    scroll_recipe_list,
                    return_held_stack,
                    scroll_creative_list,
                    click_slots,
                    handle_creative_click,
                    craft_clicks,
                    toggle_creative_tab,
                    toggle_crafting,
                    track_hovered_item,
                    sync_inventory_screen,
                    sync_cursor_ui,
                    abandon_when_inventory_closes,
                    knap_input,
                    sync_knap_screen,
                    knap_focus_ring,
                )
                    .chain()
                    .run_if(in_state(AppState::InGame)),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hands(slots: Vec<ItemStack>) -> Hotbar {
        Hotbar { slots, selected: 0, offhand: ItemStack::EMPTY }
    }

    fn stack(id: ItemId, count: u32) -> ItemStack {
        ItemStack::new(id, count)
    }

    #[test]
    fn clicking_picks_up_puts_down_merges_and_swaps() {
        let mut held = ItemStack::EMPTY;
        let mut a = stack(3, 10);
        let mut b = ItemStack::EMPTY;
        click_slot(&mut held, &mut a, 64);
        assert_eq!((held, a), (stack(3, 10), ItemStack::EMPTY), "picked up");
        click_slot(&mut held, &mut b, 64);
        assert_eq!((held, b), (ItemStack::EMPTY, stack(3, 10)), "put down");

        let mut held = stack(3, 60);
        let mut c = stack(3, 10);
        click_slot(&mut held, &mut c, 64);
        assert_eq!((held, c), (stack(3, 6), stack(3, 64)), "merged as much as fits");

        let mut held = stack(5, 2);
        let mut d = stack(3, 7);
        click_slot(&mut held, &mut d, 64);
        assert_eq!((held, d), (stack(3, 7), stack(5, 2)), "swapped");

        let mut held = ItemStack::EMPTY;
        let mut e = ItemStack::EMPTY;
        click_slot(&mut held, &mut e, 64);
        assert!(held.is_empty() && e.is_empty(), "empty on empty does nothing");
    }

    #[test]
    fn the_offhand_takes_a_click_and_a_shift_click_sends_it_back_to_storage() {
        let mut hotbar = hands(vec![stack(3, 1)]);
        let mut storage = vec![ItemStack::EMPTY];
        hotbar.swap_offhand();
        assert_eq!((hotbar.offhand, hotbar.slots[0]), (stack(3, 1), ItemStack::EMPTY));
        quick_move(SlotRef::Offhand, &mut hotbar, &mut storage, |_| 64);
        assert_eq!((hotbar.offhand, storage[0]), (ItemStack::EMPTY, stack(3, 1)));
    }

    #[test]
    fn shift_click_moves_between_hotbar_and_storage() {
        let mut hotbar = hands(vec![stack(3, 10), stack(4, 1), ItemStack::EMPTY]);
        let mut storage = vec![ItemStack::EMPTY, stack(3, 60), ItemStack::EMPTY];
        quick_move(SlotRef::Hotbar(0), &mut hotbar, &mut storage, |_| 64);
        assert_eq!(storage[1], stack(3, 64), "topped up the matching stack first");
        assert_eq!(storage[0], stack(3, 6), "then the first empty slot");
        assert!(hotbar.slots[0].is_empty());

        quick_move(SlotRef::Storage(1), &mut hotbar, &mut storage, |_| 64);
        assert_eq!(hotbar.slots[0], stack(3, 64), "storage -> hotbar's first empty slot");
        assert!(storage[1].is_empty());
        assert_eq!(hotbar.slots[1], stack(4, 1), "an unrelated hotbar stack is untouched");
    }

    #[test]
    fn shift_click_into_a_full_area_leaves_the_rest_where_it_was() {
        let mut hotbar = hands(vec![stack(3, 10)]);
        let mut storage = vec![stack(3, 60), stack(9, 1)];
        quick_move(SlotRef::Hotbar(0), &mut hotbar, &mut storage, |_| 64);
        assert_eq!(storage[0], stack(3, 64));
        assert_eq!(hotbar.slots[0], stack(3, 6), "the 6 that didn't fit stay put");
    }

    #[test]
    fn slots_round_trip_through_the_save_and_bad_entries_come_back_empty() {
        let blocks = crate::blocks::BlockRegistry::with_defaults();
        let registry = ItemRegistry::with_defaults(&blocks);
        let dirt = registry.id("dirt");
        let stick = registry.id("stick");
        let slots = vec![stack(dirt, 12), ItemStack::EMPTY, stack(stick, 1)];
        let saved = stacks_to_save(&slots, &registry);
        assert_eq!(saved[1], None);
        assert_eq!(stacks_from_save(&saved, 3, &registry), slots);

        let odd = vec![
            Some(SlotSave { block: "no_such_item".into(), count: 3, quality: 0 }),
            Some(SlotSave { block: "dirt".into(), count: 100_000, quality: 0 }),
            Some(SlotSave { block: "air".into(), count: 3, quality: 0 }),
            Some(SlotSave { block: "dirt".into(), count: 4, quality: 0 }),
        ];
        let back = stacks_from_save(&odd, 3, &registry);
        assert_eq!(back.len(), 3, "a longer saved list is cut to the slots that exist");
        assert!(back[0].is_empty(), "unknown item");
        assert_eq!(back[1], stack(dirt, registry.max_stack(dirt)), "count clamped");
        assert!(back[2].is_empty(), "air isn't an item");
    }

    #[test]
    fn the_offhand_is_saved_and_a_new_world_starts_with_it_empty() {
        let blocks = crate::blocks::BlockRegistry::with_defaults();
        let registry = ItemRegistry::with_defaults(&blocks);
        let (mut hotbar, mut inventory, mut held) = (Hotbar::default(), Inventory::default(), HeldStack::default());
        hotbar.offhand = stack(registry.id("flint"), 1);
        let saved = inventory_to_save(&hotbar, &inventory, &held, &registry);
        let flint = hotbar.offhand;
        restore_inventory(Some(&saved), &mut hotbar, &mut inventory, &mut held, &registry);
        assert_eq!(hotbar.offhand, flint);
        restore_inventory(None, &mut hotbar, &mut inventory, &mut held, &registry);
        assert!(hotbar.offhand.is_empty());
    }

    #[test]
    fn a_stack_saved_on_the_cursor_comes_back_into_the_inventory() {
        let blocks = crate::blocks::BlockRegistry::with_defaults();
        let registry = ItemRegistry::with_defaults(&blocks);
        let saved = InventorySave {
            hotbar: vec![],
            storage: vec![],
            selected: 0,
            offhand: None,
            held: Some(SlotSave { block: "stick".into(), count: 5, quality: 0 }),
        };
        let (mut hotbar, mut inventory, mut held) = (Hotbar::default(), Inventory::default(), HeldStack::default());
        restore_inventory(Some(&saved), &mut hotbar, &mut inventory, &mut held, &registry);
        assert!(held.0.is_empty());
        assert_eq!(hotbar.slots[0], stack(registry.id("stick"), 5));
    }

    #[test]
    fn default_inventory_is_empty() {
        let inv = Inventory::default();
        assert_eq!(inv.slots.len(), INVENTORY_SIZE);
        assert!(inv.slots.iter().all(|s| s.is_empty()));
    }

    fn tool(quality: u8) -> ItemStack {
        ItemStack::new(7, 1).with_quality(quality)
    }

    #[test]
    fn clicking_never_merges_tools_of_different_quality() {
        // Even with room for more than one in a slot.
        let (mut held, mut slot) = (tool(80), tool(20));
        click_slot(&mut held, &mut slot, 5);
        assert_eq!((held, slot), (tool(20), tool(80)), "swapped, not merged");

        let (mut held, mut slot) = (tool(80), tool(80));
        click_slot(&mut held, &mut slot, 5);
        assert_eq!(slot.count, 2, "identical ones still merge");
    }

    #[test]
    fn shift_click_carries_quality_and_only_tops_up_the_same_quality() {
        let mut hotbar = hands(vec![tool(33), ItemStack::EMPTY]);
        let mut storage = vec![tool(90), ItemStack::EMPTY];
        quick_move(SlotRef::Hotbar(0), &mut hotbar, &mut storage, |_| 5);
        assert_eq!(storage[0], tool(90), "the other quality is left alone");
        assert_eq!(storage[1], tool(33), "and the moved tool kept its own");
    }

    #[test]
    fn a_tool_that_doesnt_fit_stays_behind_with_its_quality() {
        let mut hotbar = hands(vec![tool(61)]);
        let mut storage = vec![tool(10)];
        quick_move(SlotRef::Hotbar(0), &mut hotbar, &mut storage, |_| 1);
        assert_eq!(hotbar.slots[0], tool(61));
    }

    #[test]
    fn saved_slots_keep_a_tools_quality_and_old_saves_without_it_read_as_zero() {
        let items = ItemRegistry::with_defaults(&crate::blocks::BlockRegistry::with_defaults());
        let pick = items.id("stone_pickaxe");
        let slots = [ItemStack::new(pick, 1).with_quality(83), ItemStack::new(items.id("dirt"), 4), ItemStack::EMPTY];
        let saved = stacks_to_save(&slots, &items);
        assert_eq!(stacks_from_save(&saved, 3, &items), slots);

        let json = serde_json::to_string(&saved[1]).unwrap();
        assert!(!json.contains("quality"), "an ordinary stack saves no quality: {json}");
        let old: SlotSave = serde_json::from_str(r#"{ "block": "stone_pickaxe", "count": 1 }"#).unwrap();
        assert_eq!(items.restore(pick, old.count, old.quality).quality, 0);
    }

    #[test]
    fn a_tools_tooltip_names_its_quality_in_its_colour_and_never_shows_the_number() {
        let items = ItemRegistry::with_defaults(&crate::blocks::BlockRegistry::with_defaults());
        let pick = items.id("stone_pickaxe");
        let tip = tip_for(&items, pick, 100);
        assert_eq!(tip.text, "Stone Pickaxe\nLegendary");
        assert_eq!(tip.color, items.rarity(100).color);
        assert!(!tip_for(&items, pick, 42).text.contains("42"));
        assert_eq!(tip_for(&items, pick, 5).text, "Stone Pickaxe\nTrash");
        let plain = tip_for(&items, items.id("stick"), 0);
        assert_eq!((plain.text.as_str(), plain.color), ("Stick", [1.0; 3]), "plain items show just a name");
    }

    /// The whole controller path through the inventory: D-pad highlights a slot, A picks the stack
    /// up, X shift-clicks it across, and the highlight survives the screen being rebuilt.
    #[test]
    fn a_controller_can_pick_up_and_shift_click_stacks() {
        use crate::gamepad::{PadButton, PadState};
        use crate::menu_nav::{MenuFocus, MenuNavPlugin};
        let blocks = crate::blocks::BlockRegistry::with_defaults();
        let items = ItemRegistry::with_defaults(&blocks);
        let stone = items.id("stone");
        let mut app = App::new();
        app.add_plugins(bevy::input::InputPlugin);
        app.insert_resource(items).init_resource::<PadState>().init_resource::<HeldStack>().init_resource::<MenuFocus>();
        app.insert_resource(Hotbar { slots: vec![ItemStack::EMPTY; 9], selected: 0, offhand: ItemStack::EMPTY });
        let mut inv = Inventory::default();
        inv.slots[0] = ItemStack::new(stone, 12);
        app.insert_resource(inv);
        app.add_systems(PreUpdate, crate::menu_nav::menu_nav_for_tests.after(bevy::ui::UiSystem::Focus));
        app.add_systems(Update, click_slots);
        let _ = MenuNavPlugin; // (the real plugin gates on app state; the test drives the system directly)
        let slot = |app: &mut App, r: SlotRef, x: f32, y: f32| {
            app.world_mut()
                .spawn((Button, r, GlobalTransform::from_xyz(x, y, 0.0), ComputedNode { size: Vec2::new(40.0, 40.0), inverse_scale_factor: 1.0, ..default() }))
                .id()
        };
        let a = slot(&mut app, SlotRef::Storage(0), 100.0, 100.0);
        let _b = slot(&mut app, SlotRef::Storage(1), 150.0, 100.0);
        let _h = slot(&mut app, SlotRef::Hotbar(0), 100.0, 200.0);
        let tap = |app: &mut App, b: PadButton| {
            let mut p = PadState::default();
            p.just_pressed.insert(b);
            p.pressed.insert(b);
            *app.world_mut().resource_mut::<PadState>() = p;
            app.update();
            *app.world_mut().resource_mut::<PadState>() = PadState::default();
            app.update(); // releases the fake press
        };
        tap(&mut app, PadButton::DPadDown); // first slot in reading order
        assert_eq!(app.world().resource::<MenuFocus>().entity, Some(a));
        tap(&mut app, PadButton::South); // A: pick the stack up
        assert_eq!(app.world().resource::<HeldStack>().0.count, 12);
        assert!(app.world().resource::<Inventory>().slots[0].is_empty());
        tap(&mut app, PadButton::South); // A again: put it back
        assert_eq!(app.world().resource::<Inventory>().slots[0].count, 12);
        tap(&mut app, PadButton::West); // X: shift-click, straight to the hotbar
        assert!(app.world().resource::<HeldStack>().0.is_empty(), "a quick move doesn't pick the stack up");
        assert_eq!(app.world().resource::<Hotbar>().slots[0].count, 12);
        assert!(app.world().resource::<Inventory>().slots[0].is_empty());
    }
}
