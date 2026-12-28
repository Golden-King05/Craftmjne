//! Local world-save storage: one folder per world under the OS's per-user
//! app-data directory (`%LOCALAPPDATA%\Craftmjne` on Windows), so saves are
//! naturally scoped to the OS user account, matching how most desktop games
//! do it. Every installed game version shares this one directory - the
//! launcher deliberately does not give each instance its own worlds - which
//! is what [`SAVE_FORMAT`] and [`SaveStore::open_world`] exist to make safe.
//!
//! Layout: `<app_data_dir>/saves/<slug>/{meta.json, data.json}`
//!   - `meta.json` — name, seed, game mode, timestamps. Cheap to read for
//!     the world list.
//!   - `data.json` — player position + block edits. Only touched when a
//!     world is actually entered or left (autosave included).
//!
//! Block edits are stored by block *name* rather than numeric id, so saves
//! stay valid even if a mod changes block registration order.
//!
//! All operations hang off [`SaveStore`], which just wraps a root directory —
//! production code uses `SaveStore::default()` (the real per-user app data
//! dir); tests construct one pointed at a throwaway temp directory, so the
//! logic here is fully testable without touching a real user profile.

use bevy::prelude::Resource;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// The save format this build reads and writes.
///
/// Bump this whenever a change to [`WorldData`] or [`WorldMeta`] can't be
/// expressed as a plain `#[serde(default)]` - i.e. whenever loading an older
/// world needs actual work rather than just a missing field defaulting - and
/// add the matching step to [`migrate`].
///
/// This exists because worlds are **shared by every installed version** (the
/// launcher deliberately does not give each instance its own saves), so both
/// directions are reachable in normal use: opening an old world in a new
/// build, and opening a new world in an old one. The first is a migration;
/// the second has to be refused, because "load it anyway" means writing it
/// back out in the older format and quietly discarding whatever the newer
/// build had stored.
pub const SAVE_FORMAT: u32 = 16;

/// How a world's stored format relates to what this build can handle.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SaveCompatibility {
    /// Written by this exact format - load it as-is.
    Current,
    /// Older; [`migrate`] brings it forward on load.
    Upgradable { from: u32 },
    /// Written by a newer build than this one. Opening it would lose data.
    TooNew { written_by: u32 },
}

pub fn compatibility(format: u32) -> SaveCompatibility {
    match format.cmp(&SAVE_FORMAT) {
        std::cmp::Ordering::Equal => SaveCompatibility::Current,
        std::cmp::Ordering::Less => SaveCompatibility::Upgradable { from: format },
        std::cmp::Ordering::Greater => SaveCompatibility::TooNew { written_by: format },
    }
}

/// Why a world couldn't be opened.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OpenError {
    /// No such world, or its `meta.json` is unreadable.
    Missing,
    /// Saved by a newer build - see [`SaveCompatibility::TooNew`].
    TooNew { written_by: u32 },
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OpenError::Missing => write!(f, "world not found"),
            OpenError::TooNew { written_by } => write!(
                f,
                "saved by a newer version of Craftmjne (save format {written_by}, \
                 this build reads {SAVE_FORMAT}) - update to open it"
            ),
        }
    }
}

/// Brings a world's data forward one format at a time, from `from` to
/// [`SAVE_FORMAT`].
///
/// There are no data-shape migrations yet, and that's not an oversight:
/// every field added to [`WorldData`] so far is `#[serde(default)]`, so a
/// format-0 file already deserializes correctly and the 0 -> 1 step is
/// purely the stamp recording that a versioned build has adopted it. The
/// mechanism is here now so the *first* change that can't be a serde default
/// has an obvious place to go, rather than being bolted on in a hurry at the
/// point where getting it wrong costs somebody their world.
fn migrate(data: &mut WorldData, from: u32) {
    for step in from..SAVE_FORMAT {
        // Add an arm per `SAVE_FORMAT` bump: `n => { ...rewrite n -> n+1... }`.
        // Step 0 -> 1 has none, for the reason in the doc comment above.
        // Step 1 -> 2 (inventory, health and dropped items) has none either:
        // all three are serde defaults (an empty inventory, full health, no
        // items). The bump exists for the *other* direction - a format-1
        // build opening a format-2 world would load it and then save it
        // back without the player's inventory, so it has to refuse.
        // Step 2 -> 3 (plain items like sticks, the item on the cursor, and
        // discovered recipes) is the same: defaults only, bumped because a
        // format-2 build doesn't know plain items and would empty those slots.
        // Step 4 -> 5 (a tool's quality on its stack) is defaults only too:
        // a format-4 build would read a saved tool back as quality 0 and
        // write that over the real value.
        // Step 11 -> 12 (the great-rivers layout, `great_rivers`) needs no rewrite: an old
        // world is classic. Bumped because a format-11 build would generate a great world's
        // new chunks on the classic layout and drop the flag from its meta.
        // Step 10 -> 11 (a world's saved load order, `load_order`) needs no rewrite: an old world
        // is automatic. Bumped because a format-10 build would write the meta back without it.
        // Step 9 -> 10 (a world's own resource packs, `world_packs`) needs no rewrite: an old
        // world has none. Bumped because a format-9 build would load the world and write its
        // meta back without the list.
        // Step 8 -> 9 (shelved items and, with them, saves that keep entries for
        // mods that are off) needs no rewrite: a format-8 world has none. Bumped
        // because a format-8 build would load a world with shelved entries and write
        // it back without them, which is exactly the data loss the shelf prevents.
        // Step 7 -> 8 (extended block states) needs no rewrite: an old edit
        // has no `ext`. Bumped because a format-7 build would load a world
        // whose blocks carry extended states and write it back without them.
        // Step 6 -> 7 (an edit saves the cell's whole state word, not just its
        // axis) needs no rewrite: an old edit has no `state` and is read from
        // its `axis`. Bumped because a format-6 build would read only the axis
        // and write that back, dropping every other state.
        // Step 5 -> 6 (entities such as the training dummy) is defaults only
        // too: a format-5 build would load the world without them and save
        // it back, deleting every one.
        // Step 3 -> 4 (waterlogged blocks, saved by the name of their
        // `pebble@water` variant) is defaults only too: a format-3 build
        // doesn't know those names and would read them as missing blocks.
        #[allow(clippy::match_single_binding, clippy::single_match)]
        match step {
            _ => {}
        }
    }
    let _ = data;
}

pub fn app_data_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            return PathBuf::from(local).join("Craftmjne");
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join("Library/Application Support/Craftmjne");
        }
    }
    // Linux (and fallback for any other target): XDG data dir.
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
        return PathBuf::from(xdg).join("craftmjne");
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home).join(".local/share/craftmjne");
    }
    PathBuf::from(".craftmjne")
}

fn now_unix() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Chosen when a world is created and fixed for its lifetime. For now the
/// only behavioural difference is flying (see `player.rs`); more will hang
/// off this as the framework grows (block breaking speed, hunger, etc).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Resource, Default)]
pub enum GameMode {
    #[default]
    Survival,
    Creative,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct WorldMeta {
    pub name: String,
    pub seed: u32,
    /// Which [`SAVE_FORMAT`] this world was last written with. `#[serde
    /// (default)]` makes a world saved before formats were tracked read as
    /// `0`, which is exactly right - that *is* the format it was written in.
    #[serde(default)]
    pub format: u32,
    /// `#[serde(default)]` so worlds saved before game modes existed still
    /// load - they come back as `Survival`, the more restrictive default.
    #[serde(default)]
    pub mode: GameMode,
    /// Set permanently the first time any chat command is used in this
    /// world (see `commands.rs`) and never cleared again - mirrors
    /// Minecraft's own "cheats" world flag, which exists so a save that's
    /// had commands run in it can be disqualified from future achievements.
    /// Not surfaced anywhere in the UI on purpose.
    #[serde(default)]
    pub cheats: bool,
    /// The mods this world uses: for `Instance` storage, the ids to run from the
    /// game's `mods/` folder; for `World` storage, what was copied in when it
    /// was created (the world's own folder is what actually decides).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mods: Vec<String>,
    /// Where this world's mods live. See [`ModStorage`].
    #[serde(default)]
    pub mod_storage: ModStorage,
    /// A *branch*: use the mods of this other world (its slug) instead of
    /// keeping any copies of its own. Only a `World`-storage world can be
    /// branched from, and a branch can't itself be branched from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch_of: Option<String>,
    /// The namespace each of this world's mods runs under, by folder name - what
    /// the conflict manager decided (`mods::assign_namespaces`). Remembered so a
    /// name saved as `x_1:granite` is still `x_1:granite` next time, whatever has
    /// been added or removed since.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub mod_ids: std::collections::BTreeMap<String, String>,
    /// The resource packs turned on for just this world (folder names, top of the list first).
    /// They stack above the player's global packs (`packs::PackSelection`), in this world only.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub world_packs: Vec<String>,
    /// The world's load order for mods and resource packs, lowest first, as `load_order::Entry`
    /// keys. `None` is automatic (the game works it out, global packs on top).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub load_order: Option<Vec<String>>,
    /// The great-rivers layout: continents tens of kilometres across with
    /// great rivers. New worlds have it; older ones keep the land they had.
    #[serde(default)]
    pub great_rivers: bool,
    pub created_at: u64,
    pub last_played_at: u64,
}

/// Where a world's mods live (`WorldMeta::mod_storage`, and the default for
/// new worlds in the game's settings).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum ModStorage {
    /// The world names the mods it uses and runs the copies installed in the
    /// game's `mods/` folder. One copy on disk however many worlds use it, but
    /// removing a mod from that folder breaks every world that needs it.
    #[default]
    Instance,
    /// The mods are copied into the world's own `mods/` folder when it's
    /// created, and the world runs those. Independent of the game's folder
    /// (so a mod can be added to just this world), at the cost of one copy per
    /// world - unless the world is a *branch* of another (`branch_of`).
    World,
}

#[derive(Serialize, Deserialize, Clone, Copy, Default)]
pub struct PlayerSave {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub fly: bool,
    /// Hit points (`health::MAX_HEALTH` is full). Defaults to full for a
    /// save from before health existed.
    #[serde(default = "full_health")]
    pub health: f32,
    /// Seconds of breath left underwater (`health::MAX_AIR` is full).
    #[serde(default = "full_air")]
    pub air: f32,
}

fn full_health() -> f32 {
    crate::health::MAX_HEALTH
}

fn full_air() -> f32 {
    crate::health::MAX_AIR
}

/// One inventory slot, by item *id string* (a block's item has the block's
/// id, so saves from before plain items existed read the same). Empty
/// slots are `None` in the lists that hold these, so a slot keeps its place.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct SlotSave {
    pub block: String,
    pub count: u32,
    /// A tool's quality percent (`tools.rs`); absent (0) for everything
    /// else and for saves from before tools had one.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub quality: u8,
}

fn is_zero(n: &u8) -> bool {
    *n == 0
}

#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
pub struct InventorySave {
    pub hotbar: Vec<Option<SlotSave>>,
    pub storage: Vec<Option<SlotSave>>,
    pub selected: usize,
    /// The stack picked up on the cursor with the inventory screen open.
    #[serde(default)]
    pub held: Option<SlotSave>,
    /// What's in the offhand.
    #[serde(default)]
    pub offhand: Option<SlotSave>,
}

/// A block part way through drying or firing (`curing.rs`).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub struct CureSave {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    /// One count for each place in the cell.
    #[serde(default)]
    pub places: [f32; 4],
}

/// An item lying in the world (`items::DroppedItem`).
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct DroppedItemSave {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub block: String,
    pub count: u32,
    /// A tool's quality percent, as in [`SlotSave`].
    #[serde(default, skip_serializing_if = "is_zero")]
    pub quality: u8,
    /// Seconds it had already lain there, so reloading doesn't reset its
    /// despawn timer.
    pub age: f32,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct BlockEdit {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub block: String,
    /// The placed orientation (`blocks::AXIS_X/Y/Z`) for a rotating block;
    /// meaningless (and ignored) for anything else, so an old save missing
    /// this field entirely just defaults to `0` with no ill effect.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub axis: u8,
    /// The cell's whole state word (`states.rs`): axis, a mod block's own
    /// states, and so on. Absent in a world saved before format 7, which only
    /// knew `axis`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<u16>,
    /// The cell's extended state bytes (`BlockDef::state_storage: extended`),
    /// for the blocks that use them. Absent for everything else, and for any
    /// world saved before format 8.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ext: Option<Vec<u8>>,
}

/// One fluid cell's exact state, saved so a reload restores water (and any
/// other fluid) exactly as it was left - not just the source a player
/// placed, but every cell it spread into - with zero re-simulation. Unlike
/// `BlockEdit` (a sparse diff of cells a player touched), this is closer to
/// a full snapshot of a chunk's fluid footprint - see `world.rs`'s
/// `write_save` for why a fluid can't use the same sparse-diff approach a
/// solid block edit can (every fluid cell matters, not just ones that
/// differ from what terrain generation would have produced).
#[derive(Serialize, Deserialize, Clone)]
pub struct FluidCell {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub block: String,
    pub level: u8,
}

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct WorldData {
    /// Drying and firing in progress.
    #[serde(default)]
    pub curing: Vec<CureSave>,
    pub player: Option<PlayerSave>,
    pub edits: Vec<BlockEdit>,
    #[serde(default)]
    pub fluids: Vec<FluidCell>,
    /// Seconds into the day/night cycle (`sky::DayNightClock::elapsed`) -
    /// `#[serde(default)]` so a save from before the day/night cycle
    /// existed just resumes at dawn (`0.0`) instead of failing to load.
    #[serde(default)]
    pub time_of_day: f32,
    /// How many full day/night cycles have elapsed (`sky::DayNightClock
    /// ::day_count`), which the moon phase derives from - `#[serde(default)]`
    /// for the same reason as `time_of_day`, resuming at a new moon.
    #[serde(default)]
    pub day_count: u32,
    /// The hotbar and storage. `None` for a world saved before inventories
    /// were - it loads empty, which is what it was.
    #[serde(default)]
    pub inventory: Option<InventorySave>,
    #[serde(default)]
    pub items: Vec<DroppedItemSave>,
    /// Every item the player has held, by id - which recipes they've
    /// discovered (`crafting::KnownItems`).
    #[serde(default)]
    pub known_items: Vec<String>,
    /// Entities standing in the world (`entities::WorldEntity`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub entities: Vec<EntitySave>,
    /// Living mobs (`mobs/`), so animals are still there next time.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mobs: Vec<MobSave>,
    /// Inventory stacks of items the game couldn't read when this was saved (a
    /// mod that was off), kept so they're not lost. See `shelf.rs`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shelved_items: Vec<SlotSave>,
}

/// A mob in the world, by its kind's id.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct MobSave {
    pub kind: String,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub yaw: f32,
    /// State tags that differ from a fresh one of its kind (`mobs/tags.rs`).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub state: std::collections::BTreeMap<String, String>,
}

/// An entity in the world, by its definition's id (so a save survives the
/// entity list changing order).
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct EntitySave {
    pub kind: String,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub yaw: f32,
}

#[derive(Serialize, Deserialize, Clone, Copy)]
pub struct GraphicsSettings {
    pub render_distance: i32,
    /// How far the simplified far terrain reaches, in chunks (`far.rs`); 0 is off.
    #[serde(default = "default_far")]
    pub far_distance: i32,
    /// Where newly created worlds keep their mods (`ModStorage`). Missing in an
    /// older settings file, which reads as `Instance`.
    #[serde(default)]
    pub mod_storage: ModStorage,
}

fn default_far() -> i32 {
    crate::far::DEFAULT_CHUNKS
}

impl Default for GraphicsSettings {
    fn default() -> Self {
        Self { render_distance: 8, far_distance: default_far(), mod_storage: ModStorage::Instance }
    }
}

/// Keeps directory names filesystem-safe and stable; the human-readable
/// name (with any characters the player typed) is preserved as-is in
/// `meta.json` — only the on-disk folder name is sanitized.
fn slugify(name: &str) -> String {
    let collapsed = name
        .trim()
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' || c == ' ' { c } else { '_' })
        .collect::<String>();
    let mut slug = collapsed.split_whitespace().collect::<Vec<_>>().join("_");
    slug.truncate(48);
    if slug.is_empty() {
        slug = "world".to_string();
    }
    slug
}

/// An instance id as a folder name: anything but letters, digits, `-` and `_`
/// becomes `_`, and nothing is empty. The id arrives on the command line, so a
/// `..` or a path separator must not reach the file system. Identical to the
/// launcher's `paths::instance_folder_name`.
pub fn instance_folder_name(id: &str) -> String {
    let cleaned: String = id.chars().take(64).map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    if cleaned.is_empty() { "_".to_string() } else { cleaned }
}

/// The player's autosave settings. An autosave is a crash-recovery snapshot written in the
/// background every `minutes`; it never replaces the real save and is deleted when one lands.
#[derive(bevy::prelude::Resource, Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct AutosaveOptions {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_minutes")]
    pub minutes: u32,
}

fn default_true() -> bool {
    true
}

fn default_minutes() -> u32 {
    AutosaveOptions::DEFAULT_MINUTES
}

impl Default for AutosaveOptions {
    fn default() -> Self {
        Self { enabled: true, minutes: Self::DEFAULT_MINUTES }
    }
}

impl AutosaveOptions {
    pub const DEFAULT_MINUTES: u32 = 5;
    pub const MIN_MINUTES: u32 = 1;
    pub const MAX_MINUTES: u32 = 60;

    /// Seconds between autosaves, with a hand-edited file's value kept in range.
    pub fn interval_secs(&self) -> f32 {
        (self.minutes.clamp(Self::MIN_MINUTES, Self::MAX_MINUTES) * 60) as f32
    }

    /// Changes the interval by `delta` minutes, staying within the allowed range.
    pub fn nudge_minutes(&mut self, delta: i32) {
        self.minutes = (self.minutes as i32 + delta).clamp(Self::MIN_MINUTES as i32, Self::MAX_MINUTES as i32) as u32;
    }
}


/// Injected as a `Resource` (real per-user dir in production, a throwaway
/// temp dir in tests and smoke mode) so nothing in the engine hardcodes
/// where saves live — see `main.rs` and `tests/headless.rs`.
#[derive(Resource, Clone)]
pub struct SaveStore {
    root: PathBuf,
    /// Which launcher instance started this game (`--instance <id>`), if any.
    /// Things that belong to one instance rather than to the whole install - the
    /// player's controls - are kept under it; see [`SaveStore::keybinds_path`].
    instance: Option<String>,
}

impl Default for SaveStore {
    fn default() -> Self {
        Self { root: app_data_dir(), instance: None }
    }
}

impl SaveStore {
    pub fn at(root: PathBuf) -> Self {
        Self { root, instance: None }
    }

    /// The same store, acting for a launcher instance. An empty id means "no instance".
    pub fn with_instance(mut self, id: Option<String>) -> Self {
        self.instance = id.filter(|i| !i.trim().is_empty());
        self
    }

    pub fn instance(&self) -> Option<&str> {
        self.instance.as_deref()
    }

    fn saves_dir(&self) -> PathBuf {
        self.root.join("saves")
    }

    fn settings_path(&self) -> PathBuf {
        self.root.join("settings.json")
    }

    /// Where world `slug` keeps everything.
    pub fn world_dir(&self, slug: &str) -> PathBuf {
        self.saves_dir().join(slug)
    }

    /// The `mods/` folder inside world `slug` (`World` storage keeps its mods here).
    pub fn world_mods_dir(&self, slug: &str) -> PathBuf {
        self.world_dir(slug).join("mods")
    }

    fn meta_path(&self, slug: &str) -> PathBuf {
        self.saves_dir().join(slug).join("meta.json")
    }

    fn data_path(&self, slug: &str) -> PathBuf {
        self.saves_dir().join(slug).join("data.json")
    }

    /// Where `slug`'s chunk snapshots live (see `snapshot.rs`) - one file
    /// per chunk the world has ever generated.
    pub fn chunks_dir(&self, slug: &str) -> PathBuf {
        self.saves_dir().join(slug).join("chunks")
    }

    /// Whether `slug` has ever been saved to before - i.e. whether the next
    /// [`Self::load_data`] would be resuming real progress or handing back
    /// a fresh [`WorldData::default`]. `world.rs`'s `enter_world` uses this
    /// to tell "a world that's never been played" apart from "an old save
    /// missing a field `#[serde(default)]` fills in" - both currently reach
    /// `load_data`'s fallback the same way, but only the first should get a
    /// brand-new-world starting time (`sky::NEW_WORLD_START_TIME`) instead
    /// of whatever an existing (if incomplete) save actually says.
    pub fn world_data_exists(&self, slug: &str) -> bool {
        self.data_path(slug).is_file()
    }

    fn unique_slug(&self, base: &str) -> String {
        let dir = self.saves_dir();
        if !dir.join(base).exists() {
            return base.to_string();
        }
        let mut n = 2;
        loop {
            let candidate = format!("{base}_{n}");
            if !dir.join(&candidate).exists() {
                return candidate;
            }
            n += 1;
        }
    }

    pub fn list_worlds(&self) -> Vec<(String, WorldMeta)> {
        let mut out = Vec::new();
        let Ok(entries) = fs::read_dir(self.saves_dir()) else { return out };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let Some(slug) = path.file_name().and_then(|n| n.to_str()) else { continue };
            if let Ok(meta) = self.load_meta(slug) {
                out.push((slug.to_string(), meta));
            }
        }
        out.sort_by(|a, b| b.1.last_played_at.cmp(&a.1.last_played_at));
        out
    }

    pub fn create_world(&self, name: &str, seed: u32, mode: GameMode) -> io::Result<(String, WorldMeta)> {
        let slug = self.unique_slug(&slugify(name));
        fs::create_dir_all(self.saves_dir().join(&slug))?;
        let now = now_unix();
        let meta = WorldMeta {
            name: if name.trim().is_empty() { "New World".to_string() } else { name.trim().to_string() },
            seed,
            format: SAVE_FORMAT,
            mode,
            cheats: false,
            mods: Vec::new(),
            mod_storage: ModStorage::default(),
            branch_of: None,
            mod_ids: Default::default(),
            world_packs: Vec::new(),
            load_order: None,
            great_rivers: false,
            created_at: now,
            last_played_at: now,
        };
        self.save_meta(&slug, &meta)?;
        Ok((slug, meta))
    }

    pub fn load_meta(&self, slug: &str) -> io::Result<WorldMeta> {
        let text = fs::read_to_string(self.meta_path(slug))?;
        serde_json::from_str(&text).map_err(io::Error::other)
    }

    pub fn save_meta(&self, slug: &str, meta: &WorldMeta) -> io::Result<()> {
        fs::create_dir_all(self.saves_dir().join(slug))?;
        fs::write(self.meta_path(slug), serde_json::to_string_pretty(meta).map_err(io::Error::other)?)
    }

    /// Opens a world for play: refuses one saved by a newer build, migrates
    /// an older one forward, stamps it as belonging to this format, and
    /// marks it as just played.
    ///
    /// This is the *only* supported way to enter a world, so the
    /// too-new check can't be forgotten at a second call site. Migration is
    /// written back immediately rather than waiting for the next autosave -
    /// otherwise a world could be played for an hour, crash, and still be
    /// sitting there claiming to be the old format.
    pub fn open_world(&self, slug: &str) -> Result<WorldMeta, OpenError> {
        let mut meta = self.load_meta(slug).map_err(|_| OpenError::Missing)?;
        // A crash leaves a newer snapshot behind; fold it in before anything reads the save.
        self.recover_autosave(slug);
        match compatibility(meta.format) {
            SaveCompatibility::TooNew { written_by } => {
                return Err(OpenError::TooNew { written_by })
            }
            SaveCompatibility::Upgradable { from } => {
                let mut data = self.load_data(slug);
                migrate(&mut data, from);
                let _ = self.save_data(slug, &data);
                meta.format = SAVE_FORMAT;
            }
            SaveCompatibility::Current => {}
        }
        meta.last_played_at = now_unix();
        let _ = self.save_meta(slug, &meta);
        Ok(meta)
    }

    pub fn touch_last_played(&self, slug: &str) {
        if let Ok(mut meta) = self.load_meta(slug) {
            meta.last_played_at = now_unix();
            let _ = self.save_meta(slug, &meta);
        }
    }

    pub fn load_data(&self, slug: &str) -> WorldData {
        fs::read_to_string(self.data_path(slug))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    /// Written to a temporary file and renamed into place, so a save cut
    /// off part-way (a crash, or the game closing mid-autosave, which runs
    /// on a background thread) leaves the previous save intact rather than
    /// a truncated one.
    pub fn save_data(&self, slug: &str, data: &WorldData) -> io::Result<()> {
        fs::create_dir_all(self.saves_dir().join(slug))?;
        let path = self.data_path(slug);
        let temp = path.with_extension("json.tmp");
        fs::write(&temp, serde_json::to_string(data).map_err(io::Error::other)?)?;
        fs::rename(&temp, &path)
    }

    /// Where a world's crash-recovery snapshot lives, beside its `data.json`.
    pub fn autosave_path(&self, slug: &str) -> PathBuf {
        self.data_path(slug).with_file_name("autosave.json")
    }

    /// Writes the recovery snapshot (temp file + rename, so a crash mid-write leaves the
    /// previous snapshot or none, never half of one).
    pub fn save_autosave(&self, slug: &str, data: &WorldData) -> io::Result<()> {
        fs::create_dir_all(self.saves_dir().join(slug))?;
        let path = self.autosave_path(slug);
        let temp = path.with_extension("json.tmp");
        fs::write(&temp, serde_json::to_string(data).map_err(io::Error::other)?)?;
        fs::rename(&temp, &path)
    }

    /// Removes the recovery snapshot, if any. Called once a normal save has landed: that save is
    /// newer than the snapshot, so the snapshot has nothing left to offer.
    pub fn delete_autosave(&self, slug: &str) {
        let _ = fs::remove_file(self.autosave_path(slug));
    }

    /// Whether a recovery snapshot exists that was written *after* the world's last real save -
    /// which only happens when the game ended without saving (a crash or a killed process).
    pub fn autosave_is_newer(&self, slug: &str) -> bool {
        let modified = |p: PathBuf| fs::metadata(p).and_then(|m| m.modified()).ok();
        match (modified(self.autosave_path(slug)), modified(self.data_path(slug))) {
            (Some(auto), Some(real)) => auto > real,
            (Some(_), None) => true,
            _ => false,
        }
    }

    /// Picks up after a crash: if a newer snapshot exists and reads, it becomes the world's real
    /// save and the snapshot is removed. A stale or unreadable snapshot is just deleted. Returns
    /// whether anything was recovered. Safe to call on every open - it does nothing when there is
    /// no snapshot.
    pub fn recover_autosave(&self, slug: &str) -> bool {
        if !self.autosave_path(slug).is_file() {
            return false;
        }
        if !self.autosave_is_newer(slug) {
            self.delete_autosave(slug);
            return false;
        }
        let parsed: Option<WorldData> = fs::read_to_string(self.autosave_path(slug)).ok().and_then(|t| serde_json::from_str(&t).ok());
        let Some(data) = parsed else {
            self.delete_autosave(slug);
            return false;
        };
        if self.save_data(slug, &data).is_err() {
            return false;
        }
        self.delete_autosave(slug);
        true
    }

    pub fn language_path(&self) -> PathBuf {
        self.keybinds_path().with_file_name("language.json")
    }

    /// The chosen language code, per launcher instance. Missing or unreadable reads as English.
    pub fn load_language(&self) -> String {
        #[derive(Deserialize)]
        struct Saved {
            code: String,
        }
        fs::read_to_string(self.language_path()).ok().and_then(|t| serde_json::from_str::<Saved>(&t).ok()).map(|s| s.code).unwrap_or_else(|| "en".into())
    }

    pub fn save_language(&self, code: &str) -> io::Result<()> {
        let path = self.language_path();
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let temp = path.with_extension("json.tmp");
        fs::write(&temp, serde_json::json!({ "code": code }).to_string())?;
        fs::rename(&temp, path)
    }

    pub fn saving_options_path(&self) -> PathBuf {
        self.keybinds_path().with_file_name("saving.json")
    }

    /// Autosave settings, per launcher instance. Missing or unreadable reads as the defaults.
    pub fn load_autosave_options(&self) -> AutosaveOptions {
        fs::read_to_string(self.saving_options_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn save_autosave_options(&self, options: &AutosaveOptions) -> io::Result<()> {
        let path = self.saving_options_path();
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let temp = path.with_extension("json.tmp");
        fs::write(&temp, serde_json::to_string_pretty(options).map_err(io::Error::other)?)?;
        fs::rename(&temp, path)
    }

    /// Where this player's controls are saved. Started by the launcher, that is
    /// `instances/<id>/keybinds.json` - the id (not the instance's name or game
    /// version, which change) is what makes controls follow an instance through a
    /// rename or an update to a newer build, and keeps two instances' controls
    /// apart. Started on its own there is no instance, so it is `keybinds.json` in
    /// the app-data folder. The launcher computes the same folder
    /// (`Paths::instance_dir`) so it can show and delete it.
    pub fn keybinds_path(&self) -> PathBuf {
        match &self.instance {
            Some(id) => self.root.join("instances").join(instance_folder_name(id)).join("keybinds.json"),
            None => self.root.join("keybinds.json"),
        }
    }

    /// The controls the player changed, as `action id -> chord text` (see
    /// `keybinds::Bindings::overrides`). Missing or unreadable reads as "no changes".
    /// Where this player's control options (flight mode...) are saved - beside the
    /// keybinds, so they belong to the same launcher instance.
    pub fn controls_path(&self) -> PathBuf {
        self.keybinds_path().with_file_name("controls.json")
    }

    /// Missing, unreadable or unrecognised reads as the defaults.
    pub fn load_control_options(&self) -> crate::keybinds::ControlOptions {
        fs::read_to_string(self.controls_path())
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save_control_options(&self, options: &crate::keybinds::ControlOptions) -> io::Result<()> {
        let path = self.controls_path();
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let temp = path.with_extension("json.tmp");
        fs::write(&temp, serde_json::to_string_pretty(options).map_err(io::Error::other)?)?;
        fs::rename(&temp, path)
    }

    pub fn sound_options_path(&self) -> PathBuf {
        self.keybinds_path().with_file_name("sound.json")
    }

    /// Volume sliders, per launcher instance. Missing or unreadable reads as full volume.
    pub fn load_sound_options(&self) -> crate::sound::SoundOptions {
        fs::read_to_string(self.sound_options_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn save_sound_options(&self, options: &crate::sound::SoundOptions) -> io::Result<()> {
        let path = self.sound_options_path();
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let temp = path.with_extension("json.tmp");
        fs::write(&temp, serde_json::to_string_pretty(options).map_err(io::Error::other)?)?;
        fs::rename(&temp, path)
    }

    pub fn pack_selection_path(&self) -> PathBuf {
        self.keybinds_path().with_file_name("resourcepacks.json")
    }

    /// Which resource packs are on, per launcher instance. Missing or unreadable: none.
    pub fn load_pack_selection(&self) -> crate::packs::PackSelection {
        fs::read_to_string(self.pack_selection_path())
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save_pack_selection(&self, selection: &crate::packs::PackSelection) -> io::Result<()> {
        let path = self.pack_selection_path();
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let temp = path.with_extension("json.tmp");
        fs::write(&temp, serde_json::to_string_pretty(selection).map_err(io::Error::other)?)?;
        fs::rename(&temp, path)
    }

    pub fn load_keybinds(&self) -> std::collections::BTreeMap<String, String> {
        fs::read_to_string(self.keybinds_path())
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save_keybinds(&self, changes: &std::collections::BTreeMap<String, String>) -> io::Result<()> {
        let path = self.keybinds_path();
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let temp = path.with_extension("json.tmp");
        fs::write(&temp, serde_json::to_string_pretty(changes).map_err(io::Error::other)?)?;
        fs::rename(&temp, path)
    }

    pub fn load_graphics_settings(&self) -> GraphicsSettings {
        fs::read_to_string(self.settings_path())
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save_graphics_settings(&self, settings: &GraphicsSettings) -> io::Result<()> {
        fs::create_dir_all(&self.root)?;
        fs::write(
            self.settings_path(),
            serde_json::to_string_pretty(settings).map_err(io::Error::other)?,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    /// A `SaveStore` rooted at a fresh temp directory, cleaned up on drop.
    struct TempStore {
        store: SaveStore,
        root: PathBuf,
    }
    impl std::ops::Deref for TempStore {
        type Target = SaveStore;
        fn deref(&self) -> &SaveStore {
            &self.store
        }
    }
    impl Drop for TempStore {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }
    fn temp_store() -> TempStore {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!("craftmjne-test-{}-{n}", std::process::id()));
        TempStore { store: SaveStore::at(root.clone()), root }
    }

    #[test]
    fn create_list_and_load_round_trip() {
        let store = temp_store();
        let (slug, meta) = store.create_world("My World", 42, GameMode::Survival).unwrap();
        assert_eq!(meta.name, "My World");
        assert_eq!(meta.seed, 42);
        assert_eq!(meta.mode, GameMode::Survival);

        let listed = store.list_worlds();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].0, slug);
        assert_eq!(listed[0].1.name, "My World");

        let reloaded = store.load_meta(&slug).unwrap();
        assert_eq!(reloaded.seed, 42);
    }

    #[test]
    fn duplicate_names_get_distinct_slugs() {
        let store = temp_store();
        let (slug_a, _) = store.create_world("Home", 1, GameMode::Survival).unwrap();
        let (slug_b, _) = store.create_world("Home", 2, GameMode::Survival).unwrap();
        assert_ne!(slug_a, slug_b);
        assert_eq!(store.list_worlds().len(), 2);
    }

    #[test]
    fn unsafe_characters_are_sanitized_out_of_the_slug() {
        let store = temp_store();
        let (slug, _) = store.create_world("../../etc/passwd", 1, GameMode::Survival).unwrap();
        assert!(!slug.contains('/'));
        assert!(!slug.contains(".."));
    }

    #[test]
    fn a_new_world_is_stamped_with_the_current_save_format() {
        let store = temp_store();
        let (slug, meta) = store.create_world("Fresh", 1, GameMode::Survival).unwrap();
        assert_eq!(meta.format, SAVE_FORMAT);
        assert_eq!(store.load_meta(&slug).unwrap().format, SAVE_FORMAT);
    }

    #[test]
    fn compatibility_sorts_older_current_and_newer_formats() {
        assert_eq!(compatibility(SAVE_FORMAT), SaveCompatibility::Current);
        assert_eq!(compatibility(0), SaveCompatibility::Upgradable { from: 0 });
        assert_eq!(
            compatibility(SAVE_FORMAT + 5),
            SaveCompatibility::TooNew { written_by: SAVE_FORMAT + 5 }
        );
    }

    #[test]
    fn a_world_from_before_formats_existed_is_migrated_and_stamped_on_open() {
        let store = temp_store();
        let (slug, _) = store.create_world("Legacy", 7, GameMode::Creative).unwrap();
        // Rewrite meta.json without a `format` field at all, exactly as a
        // build from before save versioning would have left it.
        let legacy = r#"{"name":"Legacy","seed":7,"mode":"Creative","created_at":1,"last_played_at":1}"#;
        fs::write(store.meta_path(&slug), legacy).unwrap();
        assert_eq!(store.load_meta(&slug).unwrap().format, 0);

        let meta = store.open_world(&slug).expect("an older world must open");

        assert_eq!(meta.format, SAVE_FORMAT, "opening must migrate it forward");
        assert_eq!(meta.seed, 7, "migration must not disturb the world's own data");
        assert_eq!(meta.mode, GameMode::Creative);
        assert_eq!(
            store.load_meta(&slug).unwrap().format,
            SAVE_FORMAT,
            "the migration must be written to disk immediately, not left for the next autosave"
        );
    }

    #[test]
    fn opening_a_world_saved_by_a_newer_build_is_refused_and_changes_nothing() {
        let store = temp_store();
        let (slug, mut meta) = store.create_world("From The Future", 3, GameMode::Survival).unwrap();
        meta.format = SAVE_FORMAT + 1;
        store.save_meta(&slug, &meta).unwrap();
        let before = fs::read_to_string(store.meta_path(&slug)).unwrap();

        let err = store.open_world(&slug).expect_err("a newer world must not open");
        assert_eq!(err, OpenError::TooNew { written_by: SAVE_FORMAT + 1 });
        assert!(err.to_string().contains("newer version"), "{err}");

        assert_eq!(
            fs::read_to_string(store.meta_path(&slug)).unwrap(),
            before,
            "a refused open must not rewrite (and so downgrade) the world"
        );
    }

    #[test]
    fn opening_a_missing_world_reports_it_rather_than_panicking() {
        let store = temp_store();
        assert_eq!(store.open_world("no-such-world"), Err(OpenError::Missing));
    }

    #[test]
    fn opening_a_world_marks_it_as_just_played() {
        let store = temp_store();
        let (slug, _) = store.create_world("Recent", 1, GameMode::Survival).unwrap();
        let mut meta = store.load_meta(&slug).unwrap();
        meta.last_played_at = 0;
        store.save_meta(&slug, &meta).unwrap();

        store.open_world(&slug).unwrap();

        assert!(store.load_meta(&slug).unwrap().last_played_at > 0);
    }

    #[test]
    fn a_migrated_world_stays_migrated_across_a_second_open() {
        // The shape of save bug this project keeps hitting only shows up on
        // the *second* cycle (see CLAUDE.md), so check the stamp survives
        // one, not just that it gets written once.
        let store = temp_store();
        let (slug, _) = store.create_world("Twice", 1, GameMode::Survival).unwrap();
        let mut meta = store.load_meta(&slug).unwrap();
        meta.format = 0;
        store.save_meta(&slug, &meta).unwrap();

        store.open_world(&slug).unwrap();
        let reopened = store.open_world(&slug).unwrap();

        assert_eq!(reopened.format, SAVE_FORMAT);
        assert_eq!(compatibility(reopened.format), SaveCompatibility::Current);
    }

    #[test]
    fn blank_name_falls_back_to_a_default() {
        let store = temp_store();
        let (_, meta) = store.create_world("   ", 1, GameMode::Survival).unwrap();
        assert_eq!(meta.name, "New World");
    }

    #[test]
    fn world_data_round_trips_player_and_edits() {
        let store = temp_store();
        let (slug, _) = store.create_world("Edits", 7, GameMode::Survival).unwrap();

        assert!(store.load_data(&slug).player.is_none()); // fresh world: no save yet

        let inventory = InventorySave { offhand: None,
            hotbar: vec![Some(SlotSave { block: "dirt".into(), count: 7, quality: 0 }), None],
            storage: vec![None, Some(SlotSave { block: "log".into(), count: 2, quality: 0 })],
            selected: 1,
            held: Some(SlotSave { block: "stick".into(), count: 3, quality: 0 }),
        };
        let item = DroppedItemSave { x: 1.5, y: 9.0, z: -2.0, block: "cobblestone".into(), count: 3, quality: 0, age: 12.0 };
        let data = WorldData {
            mobs: Vec::new(),
            curing: Vec::new(),
            player: Some(PlayerSave {
                x: 1.0,
                y: 2.0,
                z: 3.0,
                yaw: 0.5,
                pitch: -0.2,
                fly: true,
                health: 13.0,
                air: 4.5,
            }),
            edits: vec![BlockEdit { x: 1, y: 2, z: 3, block: "stone".into(), axis: 0, state: None, ext: None }],
            fluids: vec![FluidCell { x: 4, y: 5, z: 6, block: "water".into(), level: 2 }],
            time_of_day: 456.0,
            day_count: 12,
            inventory: Some(inventory.clone()),
            items: vec![item.clone()],
            known_items: vec!["log".into(), "twig".into()],
            entities: vec![EntitySave { kind: "training_dummy".into(), x: 1.5, y: 2.0, z: 3.5, yaw: 0.25 }],
            shelved_items: Vec::new(),
        };
        store.save_data(&slug, &data).unwrap();

        let loaded = store.load_data(&slug);
        assert_eq!(loaded.player.unwrap().x, 1.0);
        assert_eq!(loaded.edits.len(), 1);
        assert_eq!(loaded.edits[0].block, "stone");
        assert_eq!(loaded.fluids.len(), 1);
        assert_eq!(loaded.fluids[0].level, 2);
        assert_eq!(loaded.time_of_day, 456.0);
        assert_eq!(loaded.day_count, 12);
        let player = loaded.player.unwrap();
        assert_eq!((player.health, player.air), (13.0, 4.5));
        assert_eq!(loaded.inventory, Some(inventory));
        assert_eq!(loaded.items, vec![item]);
        assert_eq!(loaded.known_items, vec!["log".to_string(), "twig".to_string()]);
        assert_eq!(loaded.entities, data.entities);
    }

    #[test]
    fn a_save_from_before_survival_loads_with_full_health_and_nothing_carried() {
        let store = temp_store();
        let (slug, _) = store.create_world("Old Player", 1, GameMode::Survival).unwrap();
        fs::write(
            store.data_path(&slug),
            r#"{"player":{"x":1,"y":2,"z":3,"yaw":0,"pitch":0,"fly":false},"edits":[]}"#,
        )
        .unwrap();
        let data = store.load_data(&slug);
        let player = data.player.expect("player still loads");
        assert_eq!(player.health, crate::health::MAX_HEALTH);
        assert_eq!(player.air, crate::health::MAX_AIR);
        assert!(data.inventory.is_none());
        assert!(data.items.is_empty());
    }

    #[test]
    fn missing_fluids_field_in_old_saves_loads_as_empty() {
        let store = temp_store();
        let (slug, _) = store.create_world("Old Water", 1, GameMode::Survival).unwrap();
        // Simulate a data.json written before `fluids` existed.
        fs::write(
            store.data_path(&slug),
            r#"{"player":null,"edits":[{"x":1,"y":2,"z":3,"block":"stone"}]}"#,
        )
        .unwrap();
        let data = store.load_data(&slug);
        assert_eq!(data.edits.len(), 1);
        assert!(data.fluids.is_empty());
    }

    #[test]
    fn missing_time_of_day_field_in_old_saves_defaults_to_dawn() {
        let store = temp_store();
        let (slug, _) = store.create_world("Old World", 1, GameMode::Survival).unwrap();
        // Simulate a data.json written before the day/night cycle existed.
        fs::write(
            store.data_path(&slug),
            r#"{"player":null,"edits":[],"fluids":[]}"#,
        )
        .unwrap();
        let data = store.load_data(&slug);
        assert_eq!(data.time_of_day, 0.0);
        assert_eq!(data.day_count, 0);
    }

    #[test]
    fn touch_last_played_bumps_the_timestamp_forward() {
        let store = temp_store();
        let (slug, meta) = store.create_world("Timestamps", 1, GameMode::Survival).unwrap();
        let mut earlier = meta.clone();
        earlier.last_played_at = 0;
        store.save_meta(&slug, &earlier).unwrap();

        store.touch_last_played(&slug);
        assert!(store.load_meta(&slug).unwrap().last_played_at > 0);
    }

    #[test]
    fn graphics_settings_round_trip_and_default_when_missing() {
        let store = temp_store();
        assert_eq!(store.load_graphics_settings().render_distance, 8);
        store.save_graphics_settings(&GraphicsSettings { render_distance: 12, far_distance: 64, mod_storage: ModStorage::World }).unwrap();
        assert_eq!(store.load_graphics_settings().render_distance, 12);
    }

    #[test]
    fn creative_mode_round_trips() {
        let store = temp_store();
        let (slug, meta) = store.create_world("Creative", 1, GameMode::Creative).unwrap();
        assert_eq!(meta.mode, GameMode::Creative);
        let reloaded = store.load_meta(&slug).unwrap();
        assert_eq!(reloaded.mode, GameMode::Creative);
    }

    #[test]
    fn missing_mode_field_in_old_saves_defaults_to_survival() {
        let store = temp_store();
        let (slug, _) = store.create_world("Old", 1, GameMode::Creative).unwrap();
        // Simulate a meta.json written before `mode` existed.
        fs::write(
            store.meta_path(&slug),
            r#"{"name":"Old","seed":1,"created_at":0,"last_played_at":0}"#,
        )
        .unwrap();
        let meta = store.load_meta(&slug).unwrap();
        assert_eq!(meta.mode, GameMode::Survival);
        assert!(!meta.cheats); // missing `cheats` also defaults sanely
    }

    #[test]
    fn new_worlds_start_without_cheats() {
        let store = temp_store();
        let (_, meta) = store.create_world("Fresh", 1, GameMode::Survival).unwrap();
        assert!(!meta.cheats);
    }

    #[test]
    fn cheats_flag_round_trips_once_set() {
        let store = temp_store();
        let (slug, mut meta) = store.create_world("Cheated", 1, GameMode::Survival).unwrap();
        meta.cheats = true;
        store.save_meta(&slug, &meta).unwrap();
        assert!(store.load_meta(&slug).unwrap().cheats);
    }

    #[test]
    fn controls_are_kept_per_instance_and_survive_a_version_change() {
        let root = std::env::temp_dir().join(format!("craftmjne-instkeys-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let mut jump = std::collections::BTreeMap::new();
        jump.insert("jump".to_string(), "Ctrl+J".to_string());
        let mut chat = std::collections::BTreeMap::new();
        chat.insert("chat".to_string(), "none".to_string());

        // Two instances, plus a game started on its own.
        let a = SaveStore::at(root.clone()).with_instance(Some("iaaa".into()));
        let b = SaveStore::at(root.clone()).with_instance(Some("ibbb".into()));
        let alone = SaveStore::at(root.clone());
        a.save_keybinds(&jump).unwrap();
        b.save_keybinds(&chat).unwrap();
        assert_eq!(a.load_keybinds(), jump);
        assert_eq!(b.load_keybinds(), chat, "another instance has its own");
        assert!(alone.load_keybinds().is_empty(), "and a game run directly has neither");
        assert_eq!(a.keybinds_path(), root.join("instances").join("iaaa").join("keybinds.json"));
        assert_eq!(alone.keybinds_path(), root.join("keybinds.json"));

        // "Updating" is the launcher starting a newer build for the same instance:
        // a brand new store object (new process, new version) with the same id.
        let after_update = SaveStore::at(root.clone()).with_instance(Some("iaaa".into()));
        assert_eq!(after_update.load_keybinds(), jump, "same instance, same controls");

        // The control options (flight mode) travel with them.
        let double = crate::keybinds::ControlOptions { flight_mode: crate::keybinds::FlightMode::DoubleTapJump, ..Default::default() };
        a.save_control_options(&double).unwrap();
        assert_eq!(after_update.load_control_options(), double, "same instance keeps its flight mode through an update");
        assert_eq!(b.load_control_options(), Default::default(), "another instance has its own");
        assert_eq!(alone.load_control_options(), Default::default());
        assert_eq!(a.controls_path(), root.join("instances").join("iaaa").join("controls.json"));
        let _ = fs::remove_dir_all(&root);
    }

    /// A world's data with a recognisable marker (the saved day count).
    fn marked(day: u32) -> WorldData {
        WorldData { day_count: day, ..WorldData::default() }
    }

    /// Sets a file's modified time to `secs` seconds from the epoch, so tests don't depend on the clock.
    fn stamp(path: PathBuf, secs: u64) {
        let f = fs::OpenOptions::new().write(true).open(path).unwrap();
        f.set_modified(UNIX_EPOCH + std::time::Duration::from_secs(secs)).unwrap();
    }

    #[test]
    fn a_snapshot_newer_than_the_save_is_what_a_crash_recovers() {
        let store = temp_store();
        let (slug, _) = store.create_world("W", 1, GameMode::Survival).unwrap();
        store.save_data(&slug, &marked(1)).unwrap();
        store.save_autosave(&slug, &marked(2)).unwrap();
        stamp(store.data_path(&slug), 1000);
        stamp(store.autosave_path(&slug), 2000);
        assert!(store.autosave_is_newer(&slug));
        assert!(store.recover_autosave(&slug));
        assert_eq!(store.load_data(&slug).day_count, 2, "the snapshot became the save");
        assert!(!store.autosave_path(&slug).exists(), "and is gone once folded in");
        assert!(!store.recover_autosave(&slug), "nothing left to recover");
    }

    #[test]
    fn a_snapshot_older_than_the_save_is_ignored_and_cleaned_up() {
        let store = temp_store();
        let (slug, _) = store.create_world("W", 1, GameMode::Survival).unwrap();
        store.save_autosave(&slug, &marked(2)).unwrap();
        store.save_data(&slug, &marked(3)).unwrap();
        stamp(store.autosave_path(&slug), 1000);
        stamp(store.data_path(&slug), 2000);
        assert!(!store.autosave_is_newer(&slug));
        assert!(!store.recover_autosave(&slug));
        assert_eq!(store.load_data(&slug).day_count, 3, "the real save is untouched");
        assert!(!store.autosave_path(&slug).exists());
    }

    #[test]
    fn a_world_that_only_ever_autosaved_recovers_from_it() {
        let store = temp_store();
        let (slug, _) = store.create_world("W", 1, GameMode::Survival).unwrap();
        store.save_autosave(&slug, &marked(4)).unwrap();
        assert!(!store.world_data_exists(&slug));
        assert!(store.recover_autosave(&slug));
        assert_eq!(store.load_data(&slug).day_count, 4);
    }

    #[test]
    fn an_unreadable_snapshot_is_dropped_and_never_replaces_the_save() {
        let store = temp_store();
        let (slug, _) = store.create_world("W", 1, GameMode::Survival).unwrap();
        store.save_data(&slug, &marked(5)).unwrap();
        fs::write(store.autosave_path(&slug), "{ cut off mid-wri").unwrap();
        stamp(store.data_path(&slug), 1000);
        stamp(store.autosave_path(&slug), 2000);
        assert!(!store.recover_autosave(&slug));
        assert_eq!(store.load_data(&slug).day_count, 5);
        assert!(!store.autosave_path(&slug).exists());
    }

    #[test]
    fn opening_a_world_recovers_before_anything_reads_it() {
        let store = temp_store();
        let (slug, _) = store.create_world("W", 1, GameMode::Survival).unwrap();
        store.save_data(&slug, &marked(1)).unwrap();
        store.save_autosave(&slug, &marked(9)).unwrap();
        stamp(store.data_path(&slug), 1000);
        stamp(store.autosave_path(&slug), 2000);
        store.open_world(&slug).unwrap();
        assert_eq!(store.load_data(&slug).day_count, 9);
    }

    #[test]
    fn autosave_options_default_to_five_minutes_clamp_and_persist() {
        let store = temp_store();
        let d = store.load_autosave_options();
        assert!(d.enabled);
        assert_eq!(d.minutes, 5);
        assert_eq!(d.interval_secs(), 300.0);
        let mut o = AutosaveOptions { enabled: false, minutes: 15 };
        store.save_autosave_options(&o).unwrap();
        assert_eq!(store.load_autosave_options(), o);
        o.nudge_minutes(-100);
        assert_eq!(o.minutes, AutosaveOptions::MIN_MINUTES);
        o.nudge_minutes(1000);
        assert_eq!(o.minutes, AutosaveOptions::MAX_MINUTES);
        // A hand-edited zero or huge value still gives a sane interval; a partial file keeps the defaults.
        assert_eq!(AutosaveOptions { enabled: true, minutes: 0 }.interval_secs(), 60.0);
        assert_eq!(AutosaveOptions { enabled: true, minutes: 9999 }.interval_secs(), 3600.0);
        let partial: AutosaveOptions = serde_json::from_str(r#"{"enabled": false}"#).unwrap();
        assert_eq!(partial, AutosaveOptions { enabled: false, minutes: 5 });
    }

    #[test]
    fn a_hostile_instance_id_cannot_point_outside_the_instances_folder() {
        let root = std::path::PathBuf::from("/data");
        for bad in ["..", "../../etc", "a/b", "C:\\x"] {
            let path = SaveStore::at(root.clone()).with_instance(Some(bad.into())).keybinds_path();
            assert_eq!(path.parent().and_then(|p| p.parent()), Some(root.join("instances").as_path()), "{bad:?} -> {path:?}");
        }
        assert_eq!(SaveStore::at(root.clone()).with_instance(Some("  ".into())).instance(), None, "a blank id is no instance");
        assert_eq!(instance_folder_name("i1f-2_x"), "i1f-2_x");
    }
}
