//! The **World** side of the dev shader editor (`shader_editor.rs`): time-of-day preview, the
//! sky at day, sunrise, sunset and night, how light behaves, colour grading, and what each
//! block gives off. The sliders are made from `look::KNOBS`.

use bevy::prelude::*;
use bevy::ui::RelativeCursorPosition;

use crate::blocks::{BlockId, BlockRegistry, Tables};
use crate::look::{knob, Kind, Tab, Value, KNOBS};
use crate::shader_editor::{dev_button, row, text, EditorButton, ShaderEditor, PANEL_WIDTH};
use crate::shaders::{self, ShaderSet};
use crate::sky::{DayNightClock, CYCLE_SECONDS, DAY_SECONDS};
use crate::ui_theme as theme;

const BAR_WIDTH: f32 = 170.0;

/// A page of the world side.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Look(Tab),
    /// What particular blocks give off and let through.
    Blocks,
}

impl Default for Page {
    fn default() -> Self {
        Page::Look(Tab::Day)
    }
}

/// A colour the three RGB bars can be working on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Colour {
    Knob(&'static str),
    Light,
    Through,
}

/// What a bar changes.
#[derive(Component, Clone, Copy, PartialEq, Debug)]
pub enum Bar {
    Time,
    Number(&'static str),
    Level,
    Channel(usize),
}

#[derive(Component)]
pub(crate) struct BarFill(Bar);
#[derive(Component)]
pub(crate) struct BarValue(Bar);
#[derive(Component)]
pub(crate) struct ColourSwatch(Colour);
#[derive(Component)]
pub(crate) struct ColourHex(Colour);
#[derive(Component)]
pub(crate) struct HelpText;

/// The colour knobs and number knobs of a page, in the table's order.
fn knobs_on(tab: Tab) -> impl Iterator<Item = &'static crate::look::Knob> {
    KNOBS.iter().filter(move |k| k.tab == tab)
}

/// The colour a page starts with selected.
pub(crate) fn first_colour(page: Page) -> Option<Colour> {
    match page {
        Page::Look(tab) => knobs_on(tab).find(|k| matches!(k.kind, Kind::Color { .. })).map(|k| Colour::Knob(k.key)),
        Page::Blocks => Some(Colour::Light),
    }
}

/// Everything needed to know a value: the packs with the draft over them, and the block the
/// Blocks page is on.
pub(crate) struct View<'a> {
    pub set: ShaderSet,
    pub registry: &'a BlockRegistry,
    pub block: &'a str,
    pub elapsed: f32,
    pub daylight: f32,
}

impl View<'_> {
    fn block_id(&self) -> Option<BlockId> {
        self.registry.by_name(self.block).ok()
    }

    /// A bar's value and its range.
    pub(crate) fn number(&self, bar: Bar) -> (f32, f32, f32) {
        match bar {
            Bar::Time => (self.elapsed, 0.0, CYCLE_SECONDS - 1.0),
            Bar::Number(key) => {
                let look = crate::look::WorldLook::new(&self.set.world);
                let Some(Kind::Number { min, max, .. }) = knob(key).map(|k| k.kind) else { return (0.0, 0.0, 1.0) };
                (look.number(key), min, max)
            }
            Bar::Level => {
                let own = self.block_id().map_or(0, |id| self.registry.def(id).light.level);
                (self.set.lights.get(self.block).and_then(|l| l.level).unwrap_or(own) as f32, 0.0, 16.0)
            }
            Bar::Channel(_) => (0.0, 0.0, 255.0),
        }
    }

    /// The colour in force, and whether a file or the draft is what says so.
    pub(crate) fn colour(&self, which: Colour) -> ([u8; 3], bool) {
        let parsed = |s: Option<&String>| s.and_then(|s| shaders::parse_color(s));
        match which {
            Colour::Knob(key) => {
                if let Some(Value::Color(c)) = self.set.world.get(key) {
                    if let Some(c) = shaders::parse_color(c) {
                        return (c, true);
                    }
                }
                let look = crate::look::WorldLook::new(&self.set.world);
                // A sunrise or sunset colour nobody set is whatever the sky is doing then.
                let own = look.color(key).unwrap_or_else(|| {
                    let sky = look.sky_at(self.elapsed, self.daylight, [1.0; 3]);
                    if key.ends_with(".sky") {
                        sky.zenith
                    } else if key.ends_with(".horizon") {
                        sky.horizon
                    } else {
                        [1.0; 3]
                    }
                });
                (own.map(|v| (v * 255.0).round() as u8), false)
            }
            Colour::Light => match parsed(self.set.lights.get(self.block).and_then(|l| l.color.as_ref())) {
                Some(c) => (c, true),
                None => (self.block_id().map_or([255; 3], |id| self.registry.def(id).light.color), false),
            },
            Colour::Through => match parsed(self.set.lights.get(self.block).and_then(|l| l.through.as_ref())) {
                Some(c) => (c, true),
                None => (self.block_id().map_or([255; 3], |id| self.registry.def(id).transmission.to_fixed()), false),
            },
        }
    }
}

/// Writes a colour into the draft.
pub(crate) fn set_colour(draft: &mut ShaderSet, block: &str, which: Colour, value: Option<[u8; 3]>) {
    let text = value.map(shaders::format_color);
    match which {
        Colour::Knob(key) => match text {
            Some(t) => {
                draft.world.insert(key.to_string(), Value::Color(t));
            }
            None => {
                draft.world.remove(key);
            }
        },
        Colour::Light => draft.edit_light(block, |l| l.color = text),
        Colour::Through => draft.edit_light(block, |l| l.through = text),
    }
}

/// Writes a bar's value (not the time of day, which is the world's clock) into the draft.
pub(crate) fn set_number(draft: &mut ShaderSet, block: &str, bar: Bar, value: f32) {
    match bar {
        Bar::Number(key) => {
            draft.world.insert(key.to_string(), Value::Number((value * 1000.0).round() / 1000.0));
        }
        Bar::Level => draft.edit_light(block, |l| l.level = Some(value.round() as u32)),
        Bar::Time | Bar::Channel(_) => {}
    }
}

/// "14:05" style, with dawn (the cycle's start) at 06:00.
pub(crate) fn clock_text(elapsed: f32) -> String {
    // Day is 06:00 to 18:00 and night 18:00 to 06:00, though night passes faster.
    let hours = if elapsed < DAY_SECONDS {
        6.0 + 12.0 * elapsed / DAY_SECONDS
    } else {
        18.0 + 12.0 * (elapsed - DAY_SECONDS) / (CYCLE_SECONDS - DAY_SECONDS)
    };
    let minutes = (hours * 60.0) as u32 % (24 * 60);
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

fn bar(r: &mut ChildSpawnerCommands, which: Bar, width: f32, color: Color) {
    r.spawn((
        Button,
        which,
        RelativeCursorPosition::default(),
        Node { width: Val::Px(width), height: Val::Px(14.0), ..default() },
        BackgroundColor(Color::srgb(0.18, 0.15, 0.12)),
    ))
    .with_children(|b| {
        b.spawn((BarFill(which), Node { width: Val::Percent(0.0), height: Val::Percent(100.0), ..default() }, BackgroundColor(color)));
    });
    text(r, "", 12.0, theme::TEXT, BarValue(which));
}

fn name(r: &mut ChildSpawnerCommands, label: &str) {
    text(r, label, 12.0, theme::TEXT, Node { width: Val::Px(118.0), ..default() });
}

fn colour_row(p: &mut ChildSpawnerCommands, label: &str, which: Colour, picked: Option<Colour>) {
    p.spawn(row()).with_children(|r| {
        name(r, label);
        dev_button(r, EditorButton::Pick(which), if picked == Some(which) { "editing" } else { "edit" }, 64.0, picked == Some(which));
        r.spawn((ColourSwatch(which), Node { width: Val::Px(40.0), height: Val::Px(20.0), ..default() }, BackgroundColor(Color::WHITE)));
        text(r, "", 12.0, theme::TEXT_DIM, ColourHex(which));
    });
}

/// The World side of the panel, under the Block/World switch.
pub(crate) fn build(p: &mut ChildSpawnerCommands, editor: &ShaderEditor, registry: &BlockRegistry, tables: &Tables) {
    p.spawn(row()).with_children(|r| {
        for (label, when) in [("Sunrise", Tab::Sunrise), ("Noon", Tab::Day), ("Sunset", Tab::Sunset), ("Night", Tab::Night)] {
            dev_button(r, EditorButton::Jump(when), label, 60.0, false);
        }
        dev_button(r, EditorButton::Freeze, if editor.freeze { "Time stopped" } else { "Stop time" }, 90.0, editor.freeze);
    });
    p.spawn(row()).with_children(|r| {
        name(r, "Time of day");
        bar(r, Bar::Time, BAR_WIDTH, Color::srgb(0.85, 0.8, 0.65));
    });
    p.spawn(row()).with_children(|r| {
        for tab in Tab::ALL {
            dev_button(r, EditorButton::Page(Page::Look(tab)), tab.name(), 48.0, editor.page == Page::Look(tab));
        }
        dev_button(r, EditorButton::Page(Page::Blocks), "Block light", 90.0, editor.page == Page::Blocks);
    });
    match editor.page {
        Page::Look(tab) => {
            for k in knobs_on(tab) {
                match k.kind {
                    Kind::Color { .. } => colour_row(p, k.name, Colour::Knob(k.key), editor.picked),
                    Kind::Number { .. } => {
                        p.spawn(row()).with_children(|r| {
                            name(r, k.name);
                            bar(r, Bar::Number(k.key), BAR_WIDTH, Color::srgb(0.85, 0.66, 0.3));
                        });
                    }
                }
            }
        }
        Page::Blocks => {
            p.spawn(row()).with_children(|r| {
                dev_button(r, EditorButton::PreviousBlock, "<", 34.0, false);
                text(r, &editor.light_block, 14.0, theme::TEXT, Node { width: Val::Px(PANEL_WIDTH - 130.0), ..default() });
                dev_button(r, EditorButton::NextBlock, ">", 34.0, false);
            });
            p.spawn(row()).with_children(|r| {
                name(r, "Light level");
                bar(r, Bar::Level, BAR_WIDTH, Color::srgb(0.95, 0.85, 0.4));
            });
            colour_row(p, "Light colour", Colour::Light, editor.picked);
            let opaque = registry.by_name(&editor.light_block).is_ok_and(|id| tables.opaque[id as usize]);
            if opaque {
                text(p, "This block is solid, so no light passes through it.", 11.0, theme::TEXT_DIM, ());
            } else {
                colour_row(p, "Lets through", Colour::Through, editor.picked);
            }
            text(p, "Block light changes show when you let go of the mouse.", 11.0, theme::TEXT_DIM, ());
        }
    }
    if editor.picked.is_some() {
        for (i, (label, color)) in [("Red", Color::srgb(0.8, 0.25, 0.2)), ("Green", Color::srgb(0.3, 0.7, 0.25)), ("Blue", Color::srgb(0.25, 0.45, 0.85))]
            .into_iter()
            .enumerate()
        {
            p.spawn(row()).with_children(|r| {
                name(r, label);
                bar(r, Bar::Channel(i), BAR_WIDTH, color);
            });
        }
    }
    text(p, "", 12.0, theme::TEXT, (HelpText, Node { max_width: Val::Px(PANEL_WIDTH - 24.0), min_height: Val::Px(30.0), ..default() }));
}

/// The help line: the last thing touched, else what the page is for.
pub(crate) fn help(editor: &ShaderEditor) -> &'static str {
    if let Some(k) = editor.touched.and_then(knob) {
        return k.help;
    }
    match editor.page {
        Page::Look(Tab::Day) => "How midday looks. Press Noon to see it.",
        Page::Look(Tab::Sunrise) => "Colours that take over as the sun comes up. Unchanged until you set them.",
        Page::Look(Tab::Sunset) => "Colours that take over as the sun goes down. Unchanged until you set them.",
        Page::Look(Tab::Night) => "How the night looks.",
        Page::Look(Tab::Light) => "How light behaves. Stand in a cave or at night by a torch to see it.",
        Page::Look(Tab::Color) => "A grade over the whole world and sky.",
        Page::Look(Tab::View) => "Haze and water.",
        Page::Blocks => "Make any block glow, or change how much light gets through it.",
    }
}

#[allow(clippy::type_complexity)]
pub(crate) fn sync(
    view: &View,
    editor: &ShaderEditor,
    clock: Option<&DayNightClock>,
    fills: &mut Query<(&BarFill, &mut Node)>,
    texts: &mut Query<(&mut Text, Option<&BarValue>, Option<&ColourHex>, Has<HelpText>)>,
    swatches: &mut Query<(&ColourSwatch, &mut BackgroundColor)>,
) {
    let picked = editor.picked.map(|c| view.colour(c).0);
    let value_of = |bar: Bar| match bar {
        Bar::Channel(i) => (picked.map_or(0.0, |c| c[i] as f32), 0.0, 255.0),
        other => view.number(other),
    };
    for (fill, mut node) in fills {
        let (v, min, max) = value_of(fill.0);
        let width = Val::Percent(((v - min) / (max - min)).clamp(0.0, 1.0) * 100.0);
        if node.width != width {
            node.width = width;
        }
    }
    for (swatch, mut background) in swatches {
        let [r, g, b] = view.colour(swatch.0).0;
        background.set_if_neq(BackgroundColor(Color::srgb_u8(r, g, b)));
    }
    for (mut shown, value, hex, is_help) in texts {
        let new = if let Some(&BarValue(bar)) = value {
            let (v, _, _) = value_of(bar);
            match bar {
                Bar::Time => clock_text(clock.map_or(view.elapsed, |c| c.elapsed)),
                Bar::Level | Bar::Channel(_) => format!("{v:.0}"),
                Bar::Number("light.range") => format!("{v:.0}"),
                Bar::Number(_) => format!("{v:.2}"),
            }
        } else if let Some(&ColourHex(which)) = hex {
            let (c, set) = view.colour(which);
            format!("{}{}", shaders::format_color(c), if set { "" } else { " (game's own)" })
        } else if is_help {
            help(editor).to_string()
        } else {
            continue;
        };
        if shown.0 != new {
            shown.0 = new;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view<'a>(registry: &'a BlockRegistry, block: &'a str, set: ShaderSet) -> View<'a> {
        View { set, registry, block, elapsed: DAY_SECONDS, daylight: 0.0 }
    }

    #[test]
    fn unset_values_show_the_games_own_and_set_ones_show_what_was_set() {
        let registry = BlockRegistry::with_defaults();
        let torch = registry.def(registry.id("torch")).light;
        let mut draft = ShaderSet::default();
        let v = view(&registry, "torch", draft.clone());
        assert_eq!(v.number(Bar::Level).0, torch.level as f32);
        assert_eq!(v.colour(Colour::Light), (torch.color, false));
        set_number(&mut draft, "torch", Bar::Level, 3.4);
        set_colour(&mut draft, "torch", Colour::Light, Some([1, 2, 3]));
        set_number(&mut draft, "torch", Bar::Number("night.stars"), 0.5);
        let v = view(&registry, "torch", draft.clone());
        assert_eq!((v.number(Bar::Level).0, v.number(Bar::Number("night.stars")).0), (3.0, 0.5));
        assert_eq!(v.colour(Colour::Light), ([1, 2, 3], true));
        set_colour(&mut draft, "torch", Colour::Light, None);
        assert_eq!(draft.lights["torch"].color, None);
    }

    #[test]
    fn the_clock_reads_like_a_clock() {
        assert_eq!(clock_text(0.0), "06:00");
        assert_eq!(clock_text(DAY_SECONDS * 0.5), "12:00");
        assert_eq!(clock_text(DAY_SECONDS), "18:00");
        assert_eq!(clock_text(DAY_SECONDS + (CYCLE_SECONDS - DAY_SECONDS) * 0.5), "00:00");
    }
}
