//! What a kind of mob is, as written in `mobs/*.json` (the game's, then each mod's, merged by
//! id like blocks and items): its size and health, how it moves, what it does, what it drops,
//! where it spawns and what it looks like.

use bevy::prelude::*;
use serde::Deserialize;

use crate::blocks::DropEntry;
use crate::overlay::{overlay_by_id, KindDir};

/// How it gets about.
#[derive(Clone, Copy, Deserialize, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Movement {
    #[default]
    Walk,
    /// Only moves in hops.
    Hop,
    /// Ignores gravity.
    Fly,
}

/// One thing a mob may do. A mob's `behaviors` list is in order of importance: each moment it
/// does the first one that has a reason to.
#[derive(Clone, Copy, Deserialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Behavior {
    /// Runs from whatever just hurt it.
    FleeWhenHurt,
    /// Goes for the player once it has seen them.
    Hunt,
    /// Goes for the player only after the player has hurt it.
    Retaliate,
    /// Keeps away from a player who comes close.
    AvoidPlayer,
    /// Stops to feed, head down.
    Graze,
    /// Strolls somewhere nearby now and then.
    Wander,
    /// Turns its head to a player nearby.
    WatchPlayer,
}

#[derive(Clone, Copy, Deserialize, Debug, PartialEq)]
pub struct Attack {
    pub damage: f32,
    /// From the middle of its body to the middle of the player's.
    #[serde(default = "default_reach")]
    pub reach: f32,
    #[serde(default = "one")]
    pub cooldown: f32,
    /// Blocks a second it knocks the player back at.
    #[serde(default = "default_knockback")]
    pub knockback: f32,
}

#[derive(Clone, Copy, Deserialize, Debug, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    /// Animals: spawn by daylight or anywhere, and stay.
    Creature,
    /// Hunters: spawn in the dark and are removed when far away.
    Monster,
    /// Small life that's only there for the look of it.
    Ambient,
}

impl Category {
    /// How many of this category may be alive near the player at once.
    pub fn cap(self) -> usize {
        match self {
            Category::Creature => 14,
            Category::Monster => 10,
            Category::Ambient => 10,
        }
    }
}

#[derive(Clone, Copy, Deserialize, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    /// Under the open sky.
    #[default]
    Surface,
    /// Well below the ground's surface, in a cave.
    Underground,
    Any,
}

#[derive(Clone, Copy, Deserialize, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Time {
    #[default]
    Any,
    Day,
    Night,
}

#[derive(Clone, Deserialize, Debug, PartialEq)]
pub struct SpawnRule {
    pub category: Category,
    /// Biome names (`/locate biome` ones); empty means any.
    #[serde(default)]
    pub biomes: Vec<String>,
    #[serde(default)]
    pub place: Place,
    #[serde(default)]
    pub time: Time,
    /// Light levels (0 to 16) it spawns in.
    #[serde(default)]
    pub light_min: f32,
    #[serde(default = "full_light")]
    pub light_max: f32,
    /// How many appear together.
    #[serde(default = "one_group")]
    pub group: [u32; 2],
    /// How often, compared with other mobs.
    #[serde(default = "default_weight")]
    pub weight: u32,
}

/// How a box of the model moves.
#[derive(Clone, Copy, Deserialize, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Anim {
    #[default]
    None,
    /// Swings as it walks.
    Leg,
    /// Swings as it walks, opposite to `leg`.
    LegOther,
    /// Turns to look; dips while grazing.
    Head,
    Tail,
    /// Flaps.
    Wing,
    WingOther,
}

/// One box of a model, in sixteenths of a block, the mob facing -Z.
#[derive(Clone, Deserialize, Debug, PartialEq)]
pub struct Part {
    pub name: String,
    pub size: [f32; 3],
    /// The box's lowest corner, from the middle of the feet.
    pub at: [f32; 3],
    pub color: [u8; 3],
    #[serde(default)]
    pub anim: Anim,
    /// What it turns about; the middle of its top (or, for a head, its back) by default.
    pub pivot: Option<[f32; 3]>,
    /// Two eyes of this colour on its front face.
    pub eyes: Option<[u8; 3]>,
    /// Drawn at full brightness, lit or not (and its eyes always are).
    #[serde(default)]
    pub glow: bool,
    /// Parts it turns with (a head's ears): their name.
    pub with: Option<String>,
}

#[derive(Clone, Deserialize, Debug)]
pub struct MobDef {
    pub id: String,
    pub name: String,
    pub health: f32,
    /// Blocks a second, strolling.
    pub speed: f32,
    /// Blocks a second, chasing or fleeing; 1.6x `speed` if not given.
    #[serde(default)]
    pub run_speed: f32,
    pub width: f32,
    pub height: f32,
    #[serde(default)]
    pub movement: Movement,
    /// Blocks it can jump.
    #[serde(default = "default_jump")]
    pub jump: f32,
    #[serde(default)]
    pub swims: bool,
    /// Blocks it will drop off a ledge.
    #[serde(default = "default_drop")]
    pub max_drop: i32,
    /// How far it notices the player.
    #[serde(default = "default_sight")]
    pub sight: f32,
    pub behaviors: Vec<Behavior>,
    pub attack: Option<Attack>,
    /// State tags each one starts with (`mobs/tags.rs`).
    #[serde(default)]
    pub state: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub drops: Vec<DropEntry>,
    pub spawn: Option<SpawnRule>,
    pub model: Vec<Part>,
}

fn one() -> f32 {
    1.0
}
fn default_reach() -> f32 {
    1.4
}
fn default_knockback() -> f32 {
    6.0
}
fn full_light() -> f32 {
    16.0
}
fn one_group() -> [u32; 2] {
    [1, 1]
}
fn default_weight() -> u32 {
    10
}
fn default_jump() -> f32 {
    1.15
}
fn default_drop() -> i32 {
    3
}
fn default_sight() -> f32 {
    16.0
}

impl MobDef {
    /// The name to show: the active language's `mob.<id>`, or the English one from the file.
    pub fn display(&self) -> String {
        crate::lang::name_of("mob", &self.id, &self.name)
    }

    pub fn has(&self, behavior: Behavior) -> bool {
        self.behaviors.contains(&behavior)
    }

    pub fn category(&self) -> Category {
        self.spawn.as_ref().map_or(Category::Creature, |s| s.category)
    }

    /// Why this definition makes no sense, if it doesn't.
    fn problem(&self) -> Option<String> {
        let positive = |v: f32| v > 0.0 && v.is_finite();
        if ![self.health, self.speed, self.width, self.height, self.sight].into_iter().all(positive) {
            return Some("health, speed, width, height and sight must be positive".into());
        }
        if let Some(problem) = super::tags::check(self) {
            return Some(problem);
        }
        if self.width > 3.0 || self.height > 4.0 {
            return Some("a mob can be at most 3 wide and 4 tall".into());
        }
        if self.model.is_empty() || self.model.iter().any(|p| !p.size.iter().all(|&s| positive(s))) {
            return Some("the model needs at least one part, every one with a positive size".into());
        }
        if let Some(part) = self.model.iter().find(|p| p.with.as_ref().is_some_and(|w| !self.model.iter().any(|o| &o.name == w))) {
            return Some(format!("part {:?} moves with a part that isn't there", part.name));
        }
        if (self.has(Behavior::Hunt) || self.has(Behavior::Retaliate)) && self.attack.is_none() {
            return Some("a mob that hunts or retaliates needs an \"attack\"".into());
        }
        if let Some(rule) = &self.spawn {
            if let Some(b) = rule.biomes.iter().find(|b| crate::biome::Biome::parse(b).is_none()) {
                return Some(format!("unknown biome {b:?}"));
            }
            if rule.group[0] == 0 || rule.group[0] > rule.group[1] {
                return Some("group must be [at least 1, at least that]".into());
            }
        }
        None
    }
}

#[derive(Resource, Default, Clone)]
pub struct MobRegistry {
    pub defs: Vec<MobDef>,
}

impl MobRegistry {
    pub fn with_defaults() -> Self {
        Self::load_from_dirs(&[KindDir::core(crate::blocks::find_data_dir("mobs"))])
    }

    /// Loads and merges every `*.json` in `dirs`. Panics, naming the file, on a bad one -
    /// like blocks and items (mod content is loaded through `try_build_content`).
    pub fn load_from_dirs(dirs: &[KindDir]) -> Self {
        let defs = overlay_by_id(dirs, "mob definitions", Some(crate::tags::Scope::Mob), |kd, value| {
            for key in ["drops"] {
                if let Some(list) = value.get_mut(key).and_then(|v| v.as_array_mut()) {
                    for entry in list {
                        crate::overlay::rewrite_str(entry, "item", |s| kd.qualify_ref(s, |l| &l.things));
                    }
                }
            }
        })
        .into_iter()
        .map(|(path, value)| {
            let mut def: MobDef = serde_json::from_value(value).unwrap_or_else(|e| panic!("mob {path:?}: {e}"));
            if let Some(problem) = def.problem() {
                panic!("mob {path:?}: {problem}");
            }
            if def.run_speed <= 0.0 {
                def.run_speed = def.speed * 1.6;
            }
            def
        })
        .collect();
        Self { defs }
    }

    pub fn by_name(&self, id: &str) -> Option<usize> {
        let id = crate::overlay::normalize(id);
        self.defs.iter().position(|d| d.id == id)
    }

    pub fn ids(&self) -> Vec<String> {
        self.defs.iter().map(|d| d.id.clone()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overlay::Locals;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Arc;

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    #[test]
    fn a_mod_can_add_a_mob_and_change_one_of_the_games() {
        let dir = std::env::temp_dir().join(format!("craftmjne-mobs-{}-{}", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(dir.join("mobs")).unwrap();
        std::fs::write(dir.join("mobs/tough.json"), r#"{"id": "craftmjne:mossback", "health": 99}"#).unwrap();
        std::fs::write(
            dir.join("mobs/snail.json"),
            r#"{"id": "snail", "name": "Snail", "health": 2, "speed": 0.2, "width": 0.3, "height": 0.3,
                "behaviors": ["wander"], "model": [{"name": "shell", "size": [4, 4, 4], "at": [-2, 0, -2], "color": [90, 60, 40]}]}"#,
        )
        .unwrap();
        let mod_dir = KindDir { ns: "slow".into(), dir: dir.join("mobs"), locals: Arc::new(Locals::default()), extends: true };
        let reg = MobRegistry::load_from_dirs(&[KindDir::core(crate::blocks::find_data_dir("mobs")), mod_dir]);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(reg.defs[reg.by_name("mossback").unwrap()].health, 99.0);
        let snail = &reg.defs[reg.by_name("slow:snail").expect("namespaced")];
        assert!((snail.run_speed - 0.32).abs() < 1e-5, "runs a bit faster than it walks: {}", snail.run_speed);
    }
}
