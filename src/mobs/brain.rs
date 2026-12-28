//! What a mob decides to do. Pure: it is told what the mob can see and answers with where
//! to go, what to look at and whether to strike. Getting there is `mod.rs`'s job.

use bevy::prelude::*;

use super::def::{Behavior, MobDef, Movement};

/// The player, as far as one mob knows.
#[derive(Clone, Copy, Debug)]
pub struct Seen {
    /// Their feet.
    pub pos: Vec3,
    pub distance: f32,
    /// Nothing solid (or a seed cloud) is in the way.
    pub visible: bool,
    /// Can be hurt: alive and not in Creative.
    pub vulnerable: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Mood {
    #[default]
    Idle,
    Wander,
    Graze,
    Chase,
    Flee,
    Watch,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Brain {
    pub mood: Mood,
    /// Seconds left of the current stroll or meal.
    timer: f32,
    goal: Option<Vec3>,
    /// Seconds it stays frightened, and of what.
    scared: f32,
    threat: Vec3,
    /// Seconds it stays angry.
    provoked: f32,
    /// Where it last saw its prey, and for how much longer it cares.
    quarry: Option<Vec3>,
    memory: f32,
    cooldown: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Intent {
    /// Where its feet should get to.
    pub goal: Option<Vec3>,
    pub run: bool,
    pub look: Option<Vec3>,
    pub graze: bool,
    /// Strike the player now.
    pub attack: bool,
}

const SCARED_SECONDS: f32 = 5.0;
const PROVOKED_SECONDS: f32 = 15.0;
const MEMORY_SECONDS: f32 = 6.0;
/// How far ahead a fleeing mob aims.
const FLEE_REACH: f32 = 9.0;
/// Chances per second of starting a stroll or a meal.
const WANDER_RATE: f32 = 0.3;
const GRAZE_RATE: f32 = 0.12;
const WANDER_RANGE: f32 = 9.0;
const WATCH_RANGE: f32 = 8.0;

fn flat(a: Vec3, b: Vec3) -> f32 {
    Vec2::new(a.x - b.x, a.z - b.z).length()
}

impl Brain {
    /// Something at `from` hurt it.
    pub fn hurt(&mut self, from: Vec3) {
        self.scared = SCARED_SECONDS;
        self.provoked = PROVOKED_SECONDS;
        self.threat = from;
        self.goal = None;
        // A fighter knows which way the blow came from, seen or not.
        self.quarry = Some(from);
        self.memory = MEMORY_SECONDS;
    }

    pub fn anger(&self) -> f32 {
        self.provoked.max(0.0)
    }

    pub fn set_anger(&mut self, seconds: f32) {
        self.provoked = seconds;
    }

    pub fn angry(&self) -> bool {
        self.provoked > 0.0
    }

    fn away(&mut self, pos: Vec3, from: Vec3, rng: &mut impl FnMut() -> f32) -> Vec3 {
        // Keep the line it picked until it gets there, so it doesn't jitter.
        if let Some(g) = self.goal.filter(|&g| flat(g, pos) > 1.0 && flat(g, from) > flat(pos, from)) {
            return g;
        }
        let dir = Vec2::new(pos.x - from.x, pos.z - from.z).normalize_or(Vec2::X);
        let swerve = Vec2::from_angle((rng() - 0.5) * 1.6).rotate(dir);
        let goal = pos + Vec3::new(swerve.x, 0.0, swerve.y) * FLEE_REACH;
        self.goal = Some(goal);
        goal
    }

    /// `dt` seconds have passed; what now?
    pub fn think(&mut self, def: &MobDef, pos: Vec3, player: Option<Seen>, dt: f32, rng: &mut impl FnMut() -> f32) -> Intent {
        self.timer -= dt;
        self.scared -= dt;
        self.provoked -= dt;
        self.memory -= dt;
        self.cooldown -= dt;

        for &behavior in &def.behaviors {
            match behavior {
                Behavior::FleeWhenHurt if self.scared > 0.0 => {
                    let from = player.map_or(self.threat, |p| p.pos);
                    self.mood = Mood::Flee;
                    return Intent { goal: Some(self.away(pos, from, rng)), run: true, ..default() };
                }
                Behavior::Hunt | Behavior::Retaliate => {
                    if behavior == Behavior::Retaliate && self.provoked <= 0.0 {
                        continue;
                    }
                    let Some(p) = player.filter(|p| p.vulnerable) else {
                        self.memory = 0.0;
                        continue;
                    };
                    // Once angry it can tell where its attacker is from further off.
                    let sight = if self.provoked > 0.0 { def.sight * 1.5 } else { def.sight };
                    if p.visible && p.distance <= sight {
                        self.quarry = Some(p.pos);
                        self.memory = MEMORY_SECONDS;
                    }
                    let Some(quarry) = self.quarry.filter(|_| self.memory > 0.0) else { continue };
                    self.mood = Mood::Chase;
                    let reach = def.attack.map_or(0.0, |a| a.reach);
                    let close = p.visible && p.distance <= reach;
                    let attack = close && self.cooldown <= 0.0;
                    if attack {
                        self.cooldown = def.attack.map_or(1.0, |a| a.cooldown);
                    }
                    if flat(quarry, pos) < 0.5 && !p.visible {
                        self.memory = 0.0;
                    }
                    // It stops short of standing inside its prey.
                    let goal = (!close).then_some(quarry);
                    return Intent { goal, run: true, look: Some(quarry + Vec3::Y * 1.5), attack, ..default() };
                }
                Behavior::AvoidPlayer => {
                    let near = player.filter(|p| p.visible && p.distance < def.sight * 0.5);
                    if let Some(p) = near {
                        self.mood = Mood::Flee;
                        return Intent { goal: Some(self.away(pos, p.pos, rng)), run: true, ..default() };
                    }
                }
                Behavior::Graze => {
                    if self.mood == Mood::Graze && self.timer > 0.0 {
                        return Intent { graze: true, ..default() };
                    }
                    if self.mood != Mood::Wander && rng() < GRAZE_RATE * dt {
                        self.mood = Mood::Graze;
                        self.timer = 3.0 + rng() * 4.0;
                        return Intent { graze: true, ..default() };
                    }
                }
                Behavior::Wander => {
                    if self.mood == Mood::Wander && self.timer > 0.0 {
                        if let Some(goal) = self.goal.filter(|&g| flat(g, pos) > 0.6) {
                            return Intent { goal: Some(goal), ..default() };
                        }
                        self.mood = Mood::Idle;
                        self.goal = None;
                    }
                    if rng() < WANDER_RATE * dt {
                        let turn = rng() * std::f32::consts::TAU;
                        let far = 2.0 + rng() * (WANDER_RANGE - 2.0);
                        // Flyers drift up and down as well as about.
                        let rise = if def.movement == Movement::Fly { (rng() - 0.5) * 4.0 } else { 0.0 };
                        let goal = pos + Vec3::new(turn.cos() * far, rise, turn.sin() * far);
                        self.goal = Some(goal);
                        self.mood = Mood::Wander;
                        self.timer = 10.0;
                        return Intent { goal: Some(goal), ..default() };
                    }
                }
                Behavior::WatchPlayer => {
                    if let Some(p) = player.filter(|p| p.visible && p.distance < WATCH_RANGE) {
                        self.mood = Mood::Watch;
                        return Intent { look: Some(p.pos + Vec3::Y * 1.5), ..default() };
                    }
                }
                Behavior::FleeWhenHurt => {}
            }
        }
        self.mood = Mood::Idle;
        Intent::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mobs::def::MobRegistry;

    fn def(behaviors: &[Behavior]) -> MobDef {
        let reg = MobRegistry::with_defaults();
        let mut def = reg.defs[0].clone();
        def.behaviors = behaviors.to_vec();
        def.sight = 16.0;
        def.attack = Some(crate::mobs::def::Attack { damage: 2.0, reach: 1.5, cooldown: 1.0, knockback: 5.0 });
        def
    }

    fn player(x: f32, visible: bool) -> Option<Seen> {
        Some(Seen { pos: Vec3::new(x, 0.0, 0.0), distance: x.abs(), visible, vulnerable: true })
    }

    #[test]
    fn a_hunter_chases_what_it_sees_and_strikes_in_reach_on_a_cooldown() {
        let def = def(&[Behavior::Hunt, Behavior::Wander]);
        let mut brain = Brain::default();
        let mut never = || 100.0;
        assert_eq!(brain.think(&def, Vec3::ZERO, player(30.0, true), 0.1, &mut never), Intent::default(), "too far");
        assert_eq!(brain.think(&def, Vec3::ZERO, player(6.0, false), 0.1, &mut never), Intent::default(), "behind a wall");
        let chase = brain.think(&def, Vec3::ZERO, player(6.0, true), 0.1, &mut never);
        assert!(chase.run && !chase.attack && chase.goal == Some(Vec3::new(6.0, 0.0, 0.0)));
        // Out of sight it still goes to where they were, for a while.
        assert!(brain.think(&def, Vec3::ZERO, player(9.0, false), 1.0, &mut never).goal.is_some());
        assert!(brain.think(&def, Vec3::ZERO, player(9.0, false), 9.0, &mut never).goal.is_none(), "gave up");
        let strike = brain.think(&def, Vec3::ZERO, player(1.0, true), 0.1, &mut never);
        assert!(strike.attack && strike.goal.is_none());
        assert!(!brain.think(&def, Vec3::ZERO, player(1.0, true), 0.5, &mut never).attack, "cooling down");
        assert!(brain.think(&def, Vec3::ZERO, player(1.0, true), 0.6, &mut never).attack);
    }

    #[test]
    fn creative_players_are_not_hunted() {
        let def = def(&[Behavior::Hunt]);
        let mut seen = player(3.0, true);
        seen.as_mut().unwrap().vulnerable = false;
        assert_eq!(Brain::default().think(&def, Vec3::ZERO, seen, 0.1, &mut || 100.0), Intent::default());
    }

    #[test]
    fn a_peaceful_one_flees_or_fights_only_after_being_hurt() {
        let timid = def(&[Behavior::FleeWhenHurt, Behavior::WatchPlayer]);
        let fierce = def(&[Behavior::Retaliate]);
        let (mut a, mut b) = (Brain::default(), Brain::default());
        let mut half = || 0.5;
        assert!(a.think(&timid, Vec3::ZERO, player(3.0, true), 0.1, &mut half).goal.is_none(), "just watching");
        assert!(b.think(&fierce, Vec3::ZERO, player(3.0, true), 0.1, &mut half).goal.is_none());
        a.hurt(Vec3::new(3.0, 0.0, 0.0));
        b.hurt(Vec3::new(3.0, 0.0, 0.0));
        let flee = a.think(&timid, Vec3::ZERO, player(3.0, true), 0.1, &mut half);
        assert!(flee.run && flee.goal.unwrap().x < -5.0, "away: {flee:?}");
        assert!(b.think(&fierce, Vec3::ZERO, player(3.0, true), 0.1, &mut half).goal.unwrap().x > 0.0);
        assert!(a.think(&timid, Vec3::ZERO, player(3.0, true), 10.0, &mut half).goal.is_none(), "calms down");
    }

    #[test]
    fn strolls_and_meals_last_and_end() {
        let def = def(&[Behavior::Graze, Behavior::Wander]);
        let mut brain = Brain::default();
        let graze = brain.think(&def, Vec3::ZERO, None, 1.0, &mut || 0.0);
        assert!(graze.graze);
        assert!(brain.think(&def, Vec3::ZERO, None, 1.0, &mut || 100.0).graze, "still eating");
        assert!(!brain.think(&def, Vec3::ZERO, None, 20.0, &mut || 100.0).graze, "done");
        let mut rolls = [100.0, 0.0, 0.0, 0.5].into_iter();
        let go = brain.think(&def, Vec3::ZERO, None, 0.1, &mut || rolls.next().unwrap_or(100.0));
        let goal = go.goal.expect("a stroll");
        assert_eq!(brain.think(&def, Vec3::ZERO, None, 0.1, &mut || 100.0).goal, Some(goal));
        assert_eq!(brain.think(&def, goal, None, 0.1, &mut || 100.0).goal, None, "arrived");
    }
}
