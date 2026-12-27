//! The crafting bench screen: every recipe it can make, sorted by type and searchable, and a
//! panel describing the selected one (what it needs, what it does) before you make it.
//! The inventory screen (`inventory.rs`) shows it in place of its small crafting list.

use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::mouse::MouseWheel;
use bevy::input::ButtonState;
use bevy::prelude::*;

use crate::blocks::{BlockRegistry, Shape};
use crate::crafting::{count_of, times_craftable, KnownItems, Recipe, RecipeBook};
use crate::gui_skin::{Element, Skinned};
use crate::item_registry::{ItemId, ItemRegistry, ItemStack};
use crate::lang::{tr, tr_args};
use crate::tools::ToolKind;
use crate::ui::ItemIcons;
use crate::ui_theme::{self as theme, ButtonStyle, ThemedButton};

/// What the bench screen is showing. It outlives the screen, so walking away and back
/// finds the same recipe selected.
#[derive(Resource, Default)]
pub struct BenchState {
    /// The selected recipe's id.
    pub selected: Option<String>,
    /// The type tab; `None` is "All".
    pub category: Option<String>,
    pub search: String,
    /// The search box has the keyboard.
    pub typing: bool,
    /// How far down the recipe list is scrolled.
    pub scroll: f32,
    /// Likewise the inventory's own crafting list.
    pub hand_scroll: f32,
}

#[derive(Component)]
pub(crate) struct SearchBox;
#[derive(Component)]
pub(crate) struct CategoryTab(Option<String>);
#[derive(Component)]
pub(crate) struct RecipeRow(String);
#[derive(Component)]
pub(crate) struct RecipeList;
/// The inventory's crafting list.
#[derive(Component)]
pub(crate) struct HandList;

/// The order the type tabs come in; a mod's own types follow these.
const CATEGORIES: [&str; 4] = ["tools", "building", "stations", "materials"];

fn category_label(category: &str) -> String {
    match category {
        "tools" => tr("Tools"),
        "building" => tr("Building"),
        "stations" => tr("Stations"),
        "materials" => tr("Materials"),
        other => other.to_string(),
    }
}

/// The type tabs for these recipes.
pub fn categories<'a>(recipes: impl Iterator<Item = &'a Recipe>) -> Vec<String> {
    let mut found: Vec<String> = recipes.map(|r| r.category.clone()).collect();
    found.sort_by_key(|c| (CATEGORIES.iter().position(|k| k == c).unwrap_or(CATEGORIES.len()), c.clone()));
    found.dedup();
    found
}

/// Whether a recipe belongs under the tab and matches what was typed (its name, or an
/// ingredient's).
pub fn matches(recipe: &Recipe, category: Option<&str>, search: &str, name: impl Fn(ItemId) -> String) -> bool {
    if category.is_some_and(|c| c != recipe.category) {
        return false;
    }
    let want = search.trim().to_lowercase();
    want.is_empty()
        || std::iter::once(recipe.output.id)
            .chain(recipe.inputs.iter().map(|i| i.id))
            .any(|id| name(id).to_lowercase().contains(&want))
}

fn number(v: f32) -> String {
    let s = format!("{v:.1}");
    s.strip_suffix(".0").map(str::to_string).unwrap_or(s)
}

/// What the item does, one fact a line.
pub fn stats(items: &ItemRegistry, blocks: &BlockRegistry, id: ItemId) -> Vec<String> {
    let mut out = Vec::new();
    if let (Some(spec), Some(tier)) = (items.tool(id), items.tier_of(id)) {
        let range = |low: f32, high: f32| tr_args("{low} to {high}", &[("low", &number(low)), ("high", &number(high))]);
        out.push(tr_args("Damage: {value}", &[("value", &range(tier.damage_at(0), tier.damage_at(100)))]));
        if matches!(spec.kind, ToolKind::Axe | ToolKind::Pickaxe | ToolKind::Shovel | ToolKind::Hoe) {
            out.push(tr_args("Mining speed: {value}", &[("value", &range(tier.mining_speed_at(0), tier.mining_speed_at(100)))]));
        }
        out.push(tr("The better you knap it, the higher these are."));
    }
    if let Some(block) = items.block_of(id) {
        let def = blocks.def(block);
        out.push(tr_args("Hardness: {value}", &[("value", &number(def.hardness))]));
        if let Some(tool) = def.tool {
            let name = match tool {
                ToolKind::Axe => tr("axe"),
                ToolKind::Pickaxe => tr("pickaxe"),
                ToolKind::Shovel => tr("shovel"),
                ToolKind::Hoe => tr("hoe"),
                ToolKind::Dagger => tr("dagger"),
                ToolKind::Longsword => tr("longsword"),
                ToolKind::Greatsword => tr("greatsword"),
            };
            let text = if def.requires_tool { "Needs a {tool} to drop" } else { "Mined faster with a {tool}" };
            out.push(tr_args(text, &[("tool", &name)]));
        }
        if def.light.level > 0 {
            out.push(tr_args("Light: {value}", &[("value", &def.light.level.to_string())]));
        }
        if let Some([w, h]) = def.size {
            out.push(tr_args("Takes {w} x {h} blocks", &[("w", &w.to_string()), ("h", &h.to_string())]));
        }
        if matches!(def.shape, Shape::Slab | Shape::Stairs) {
            out.push(tr("Hold Shift to place it sideways."));
        }
    }
    out.push(tr_args("Stacks to {count}", &[("count", &items.max_stack(id).to_string())]));
    out
}

/// Typing into the search box. While it has the keyboard, the inventory's own keys wait.
pub(crate) fn bench_typing(mut keys: EventReader<KeyboardInput>, mut state: ResMut<BenchState>) {
    if !state.typing {
        keys.clear();
        return;
    }
    for ev in keys.read() {
        if ev.state != ButtonState::Pressed {
            continue;
        }
        match &ev.logical_key {
            Key::Enter | Key::Escape => state.typing = false,
            Key::Backspace => {
                state.search.pop();
                state.scroll = 0.0;
            }
            _ => {
                let text = ev.text.as_deref().unwrap_or("");
                if state.search.chars().count() < 24 && !text.is_empty() && !text.chars().any(char::is_control) {
                    state.search.push_str(text);
                    state.scroll = 0.0;
                }
            }
        }
    }
}

#[allow(clippy::type_complexity)]
pub(crate) fn bench_clicks(
    mut state: ResMut<BenchState>,
    search: Query<&Interaction, (Changed<Interaction>, With<SearchBox>)>,
    tabs: Query<(&Interaction, &CategoryTab), Changed<Interaction>>,
    rows: Query<(&Interaction, &RecipeRow), Changed<Interaction>>,
) {
    let pressed = |i: &Interaction| *i == Interaction::Pressed;
    if search.iter().any(pressed) {
        state.typing = !state.typing;
    }
    if let Some((_, tab)) = tabs.iter().find(|(i, _)| pressed(i)) {
        state.category = tab.0.clone();
        state.scroll = 0.0;
        state.typing = false;
    }
    if let Some((_, row)) = rows.iter().find(|(i, _)| pressed(i)) {
        state.selected = Some(row.0.clone());
        state.typing = false;
    }
}

#[allow(clippy::type_complexity)]
pub(crate) fn scroll_recipe_list(
    mut wheel: EventReader<MouseWheel>,
    mut state: ResMut<BenchState>,
    mut lists: Query<(&mut ScrollPosition, &ComputedNode, Has<HandList>), Or<(With<RecipeList>, With<HandList>)>>,
) {
    let dy: f32 = wheel.read().map(|e| e.y).sum();
    for (mut pos, node, hand) in &mut lists {
        if dy != 0.0 {
            let most = ((node.content_size().y - node.size().y) * node.inverse_scale_factor()).max(0.0);
            pos.offset_y = (pos.offset_y - dy * 32.0).clamp(0.0, most);
        }
        // Remembered for the next rebuild, without causing one.
        let state = state.bypass_change_detection();
        if hand {
            state.hand_scroll = pos.offset_y;
        } else {
            state.scroll = pos.offset_y;
        }
    }
}

fn text(parent: &mut ChildSpawnerCommands, value: impl Into<String>, size: f32, color: Color) {
    parent.spawn((Text::new(value), TextFont { font_size: size, ..default() }, TextColor(color)));
}

const FAINT: Color = Color::srgba(1.0, 1.0, 1.0, 0.6);
const HAVE: Color = Color::srgb(0.75, 0.95, 0.75);
const MISSING: Color = Color::srgb(1.0, 0.55, 0.5);

fn icon_box(parent: &mut ChildSpawnerCommands, icons: &ItemIcons, id: ItemId, size: f32) {
    parent
        .spawn(Node { width: Val::Px(size), height: Val::Px(size), flex_shrink: 0.0, ..default() })
        .with_children(|cell| {
            if let Some(icon) = icons.icon(id) {
                cell.spawn((icon, Node { width: Val::Px(size), height: Val::Px(size), ..default() }));
            }
        });
}

fn button(parent: &mut ChildSpawnerCommands, marker: impl Bundle, selected: bool, node: Node, children: impl FnOnce(&mut ChildSpawnerCommands)) {
    parent
        .spawn((Button, marker, node, ThemedButton { style: ButtonStyle::Normal, selected, accent: None }))
        .with_children(children);
}

fn panel(parent: &mut ChildSpawnerCommands, width: f32, children: impl FnOnce(&mut ChildSpawnerCommands)) {
    parent
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                padding: UiRect::axes(Val::Px(24.0), Val::Px(24.0)),
                row_gap: Val::Px(8.0),
                width: Val::Px(width),
                height: Val::Px(600.0),
                ..default()
            },
            Skinned::new(Element::Panel),
        ))
        .with_children(children);
}

/// The recipe list and the details panel, side by side.
#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_bench(
    root: &mut ChildSpawnerCommands,
    icons: &ItemIcons,
    book: &RecipeBook,
    known: &KnownItems,
    state: &BenchState,
    station: crate::blocks::BlockId,
    have: &[ItemStack],
    craft_button: impl Fn(&mut ChildSpawnerCommands, usize, bool, &str),
) {
    let stations = std::collections::HashSet::from([station]);
    let visible: Vec<(usize, &Recipe)> = book.visible(&stations, &known.0).collect();
    let count = |id: ItemId| count_of(have.iter(), id);

    panel(root, 330.0, |list| {
        text(list, icons.blocks.def(station).display(), 22.0, theme::TEXT);
        let shown = match (state.search.is_empty(), state.typing) {
            (true, false) => tr("Search..."),
            (_, true) => format!("{}_", state.search),
            _ => state.search.clone(),
        };
        let wide = Node { padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)), ..default() };
        button(list, SearchBox, state.typing, wide, |b| text(b, shown, 15.0, Color::WHITE));
        list.spawn(Node { flex_wrap: FlexWrap::Wrap, column_gap: Val::Px(4.0), row_gap: Val::Px(4.0), ..default() }).with_children(|tabs| {
            let all = std::iter::once(None).chain(categories(visible.iter().map(|v| v.1)).into_iter().map(Some));
            for category in all {
                let label = category.as_deref().map_or_else(|| tr("All"), category_label);
                let selected = state.category == category;
                let small = Node { padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)), ..default() };
                button(tabs, CategoryTab(category), selected, small, |b| text(b, label, 13.0, Color::WHITE));
            }
        });
        list.spawn((
            RecipeList,
            ScrollPosition { offset_x: 0.0, offset_y: state.scroll },
            Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(4.0), flex_grow: 1.0, min_height: Val::Px(0.0), overflow: Overflow::scroll_y(), ..default() },
        ))
        .with_children(|rows| {
            let mut any = false;
            for &(_, recipe) in visible.iter().filter(|(_, r)| matches(r, state.category.as_deref(), &state.search, |id| icons.name(id))) {
                any = true;
                let craftable = times_craftable(recipe, have, &[]) > 0;
                let selected = state.selected.as_deref() == Some(recipe.id.as_str());
                let row = Node { align_items: AlignItems::Center, column_gap: Val::Px(8.0), padding: UiRect::all(Val::Px(4.0)), flex_shrink: 0.0, ..default() };
                button(rows, RecipeRow(recipe.id.clone()), selected, row, |b| {
                    icon_box(b, icons, recipe.output.id, 28.0);
                    text(b, icons.name(recipe.output.id), 15.0, Color::srgba(1.0, 1.0, 1.0, if craftable { 1.0 } else { 0.45 }));
                });
            }
            if !any {
                text(rows, tr("Nothing matches."), 13.0, FAINT);
            }
        });
    });

    panel(root, 300.0, |detail| {
        let chosen = visible.iter().find(|(_, r)| state.selected.as_deref() == Some(r.id.as_str()));
        let Some(&(index, recipe)) = chosen else {
            text(detail, tr("Pick something to see what it takes."), 14.0, FAINT);
            return;
        };
        let out = recipe.output;
        detail.spawn(Node { align_items: AlignItems::Center, column_gap: Val::Px(10.0), ..default() }).with_children(|head| {
            icon_box(head, icons, out.id, 56.0);
            head.spawn(Node { flex_direction: FlexDirection::Column, ..default() }).with_children(|names| {
                text(names, icons.name(out.id), 18.0, theme::TEXT);
                text(names, tr_args("Makes {count}", &[("count", &out.count.to_string())]), 13.0, FAINT);
            });
        });
        text(detail, tr("Needs"), 13.0, FAINT);
        for &tool in &recipe.tools {
            let color = if count(tool) > 0 { HAVE } else { MISSING };
            text(detail, tr_args("{name} (not used up)", &[("name", &icons.name(tool))]), 14.0, color);
        }
        for input in &recipe.inputs {
            let held = count(input.id);
            detail.spawn(Node { align_items: AlignItems::Center, column_gap: Val::Px(8.0), ..default() }).with_children(|line| {
                icon_box(line, icons, input.id, 22.0);
                let color = if held >= input.count { HAVE } else { MISSING };
                text(line, format!("{}  {held}/{}", icons.name(input.id), input.count), 14.0, color);
            });
        }
        text(detail, tr("About it"), 13.0, FAINT);
        for line in stats(&icons.items, &icons.blocks, out.id) {
            text(detail, line, 13.0, Color::WHITE);
        }
        detail.spawn(Node { flex_grow: 1.0, ..default() });
        if recipe.knap.is_some() {
            craft_button(detail, index, false, "Knap it");
        } else {
            craft_button(detail, index, false, "Craft");
            craft_button(detail, index, true, "Craft all");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shipped() -> (BlockRegistry, ItemRegistry, RecipeBook) {
        let blocks = BlockRegistry::with_defaults();
        let items = ItemRegistry::with_defaults(&blocks);
        let book = RecipeBook::with_defaults(&blocks, &items);
        (blocks, items, book)
    }

    #[test]
    fn recipes_filter_by_type_and_by_name_or_ingredient() {
        let (_, items, book) = shipped();
        let name = |id: ItemId| items.def(id).name.clone();
        let found = |category: Option<&str>, search: &str| {
            book.recipes.iter().filter(|r| matches(r, category, search, name)).map(|r| r.id.as_str()).collect::<Vec<_>>()
        };
        assert_eq!(found(None, "").len(), book.recipes.len());
        assert_eq!(found(Some("stations"), "kiln"), vec!["kiln"]);
        assert!(found(Some("tools"), "kiln").is_empty());
        let brick = found(Some("building"), "brick");
        assert!(brick.contains(&"brick_stairs") && !brick.contains(&"plank_stairs"), "{brick:?}");
        assert!(found(None, "fiber").contains(&"stone_axe"), "found by what it needs");
        assert_eq!(categories(book.recipes.iter()), vec!["tools", "building", "stations", "materials"]);
    }

    #[test]
    fn a_tools_details_give_its_damage_and_a_blocks_what_mines_it() {
        let (blocks, items, _) = shipped();
        let sword = stats(&items, &blocks, items.id("stone_longsword"));
        assert!(sword.iter().any(|l| l.starts_with("Damage: ") && l.contains(" to ")), "{sword:?}");
        let stairs = stats(&items, &blocks, items.id("brick_stairs"));
        assert!(stairs.contains(&"Needs a pickaxe to drop".to_string()), "{stairs:?}");
        assert!(stairs.iter().any(|l| l.contains("sideways")));
        let kiln = stats(&items, &blocks, items.id("kiln"));
        assert!(kiln.contains(&"Takes 2 x 2 blocks".to_string()), "{kiln:?}");
    }
}
