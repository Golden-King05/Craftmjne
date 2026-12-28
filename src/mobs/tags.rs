//! **Mob state tags**: the values on one living mob that change while the game runs, the mob
//! counterpart of a block's state tags (`states.rs`). Its definition tags are the keys of its
//! `mobs/*.json` file (`tags::MOB_TAGS`).
//!
//! [`MOB_STATE_TAGS`] is the one list. Each tag that differs from a fresh mob of its kind is
//! saved with the world by name, `/mobtag` reads and sets them, and a mob file may give its
//! kind different starting values with `"state"`.

use std::collections::BTreeMap;

use super::def::MobDef;
use super::Mob;

pub struct MobStateTag {
    pub name: &'static str,
    pub description: &'static str,
    /// Its values, for help text.
    pub values: &'static str,
    pub get: fn(&Mob) -> String,
    /// `false` if the value isn't one.
    pub set: fn(&mut Mob, &MobDef, &str) -> bool,
}

fn yes_no(value: &str) -> Option<bool> {
    match value {
        "yes" | "on" | "true" => Some(true),
        "no" | "off" | "false" => Some(false),
        _ => None,
    }
}

fn number(value: &str) -> Option<f32> {
    value.parse::<f32>().ok().filter(|v| v.is_finite() && *v >= 0.0)
}

fn word(on: bool) -> String {
    if on { "yes" } else { "no" }.to_string()
}

pub const MOB_STATE_TAGS: &[MobStateTag] = &[
    MobStateTag {
        name: "health",
        description: "Damage it can still take.",
        values: "a number",
        get: |mob| format!("{}", (mob.health * 10.0).round() / 10.0),
        set: |mob, def, v| number(v).filter(|&v| v > 0.0).map(|v| mob.health = v.min(def.health)).is_some(),
    },
    MobStateTag {
        name: "anger",
        description: "Seconds it stays angry at the player.",
        values: "seconds",
        get: |mob| format!("{}", mob.brain.anger().ceil()),
        set: |mob, _, v| number(v).map(|v| mob.brain.set_anger(v)).is_some(),
    },
    MobStateTag {
        name: "persistent",
        description: "Never removed for being far away.",
        values: "yes | no",
        get: |mob| word(mob.persistent),
        set: |mob, _, v| yes_no(v).map(|v| mob.persistent = v).is_some(),
    },
    MobStateTag {
        name: "ai",
        description: "Whether it thinks and acts for itself.",
        values: "yes | no",
        get: |mob| word(mob.ai),
        set: |mob, _, v| yes_no(v).map(|v| mob.ai = v).is_some(),
    },
];

pub fn state_tag(name: &str) -> Option<&'static MobStateTag> {
    MOB_STATE_TAGS.iter().find(|t| t.name == name)
}

/// Why `def`'s `"state"` makes no sense, if it doesn't.
pub fn check(def: &MobDef) -> Option<String> {
    let mut probe = Mob::new(0, def, bevy::math::Vec3::ZERO, 0.0, 0);
    def.state.iter().find_map(|(name, value)| match state_tag(name) {
        None => Some(format!("unknown state tag {name:?}")),
        Some(tag) if !(tag.set)(&mut probe, def, value) => Some(format!("state tag {name:?} can't be {value:?} (it takes {})", tag.values)),
        Some(_) => None,
    })
}

/// Sets each tag in `values`, skipping ones that don't exist or don't fit.
pub fn apply(mob: &mut Mob, def: &MobDef, values: &BTreeMap<String, String>) {
    for (name, value) in values {
        if let Some(tag) = state_tag(name) {
            (tag.set)(mob, def, value);
        }
    }
}

/// The tags that differ from a fresh mob of this kind: what a save keeps.
pub fn differences(mob: &Mob, def: &MobDef) -> BTreeMap<String, String> {
    let mut fresh = Mob::new(mob.kind, def, mob.body.pos, 0.0, 0);
    apply(&mut fresh, def, &def.state);
    MOB_STATE_TAGS
        .iter()
        .filter_map(|tag| {
            let value = (tag.get)(mob);
            (value != (tag.get)(&fresh)).then(|| (tag.name.to_string(), value))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mobs::def::MobRegistry;
    use bevy::math::Vec3;

    #[test]
    fn only_what_changed_is_kept_and_it_comes_back() {
        let reg = MobRegistry::with_defaults();
        let def = &reg.defs[reg.by_name("mossback").unwrap()];
        let mut mob = Mob::new(0, def, Vec3::ZERO, 0.0, 0);
        assert!(differences(&mob, def).is_empty());
        assert!((state_tag("health").unwrap().set)(&mut mob, def, "3"));
        assert!((state_tag("persistent").unwrap().set)(&mut mob, def, "yes"));
        assert!((state_tag("anger").unwrap().set)(&mut mob, def, "9"));
        let kept = differences(&mob, def);
        let mut back = Mob::new(0, def, Vec3::ZERO, 0.0, 0);
        apply(&mut back, def, &kept);
        assert_eq!((back.health, back.persistent, back.brain.angry()), (3.0, true, true));
        assert!(!(state_tag("health").unwrap().set)(&mut mob, def, "-1"));
        assert!(!(state_tag("ai").unwrap().set)(&mut mob, def, "perhaps"));
    }

    #[test]
    fn a_kind_may_start_with_its_own_values_and_a_wrong_one_is_refused() {
        let reg = MobRegistry::with_defaults();
        let mut def = reg.defs[0].clone();
        def.state.insert("persistent".into(), "yes".into());
        assert_eq!(check(&def), None);
        def.state.insert("wings".into(), "2".into());
        assert!(check(&def).unwrap().contains("wings"));
    }
}
