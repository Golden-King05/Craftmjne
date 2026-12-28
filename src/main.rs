//! Craftmjne — a well-optimized, extensible voxel game framework on Bevy.
//!
//! Framework usage: everything is a Bevy plugin. Add your own plugins next to
//! the built-in ones; register blocks/painters from your plugin's `build()`
//! (see README "Extending the framework").
//!
//! CLI: `craftmjne [--seed N] [--render-distance N] [--instance ID] [--dev] [--version]`
//!
//! `craftmjne [--seed N] --map FILE [--map-size BLOCKS] [--map-at X,Z]
//! [--map-scale N] [--classic]` writes a top-down picture of that world to FILE and exits without opening the game
//! (`map.rs`).
//!
//! There is no update flag any more: versions are managed by the launcher
//! (`launcher/`), which installs each build into its own folder rather than
//! having the game rewrite itself.

// Without this a Windows release build pops a console window behind the
// game every single launch - nothing here writes enough to stdout/stderr in
// normal play to be worth that. Debug builds keep it, since that's where a
// panic message is worth seeing. Same fix, same reasoning, as the launcher's
// `launcher/src/main.rs`.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use bevy::prelude::*;

use craftmjne::blocks::BlockRegistry;
use craftmjne::config::WorldSettings;
use craftmjne::save::{GameMode, SaveStore};
use craftmjne::state::{ActiveWorld, AppState};
use craftmjne::terrain::TerrainGenerator;
use craftmjne::{block_models, chat, commands, damage, health, interact, entities, inventory, items, knap_ui, light, menu, particles, player, render, sky, states, ui, world};

struct Args {
    seed: u32,
    render_distance: Option<i32>, // CLI override; None means "use the saved graphics setting"
    /// Set by the launcher: which of its instances this is. Controls are saved per
    /// instance, so they follow it through a rename or a game update.
    instance: Option<String>,
    /// The launcher's "Dev mode": content-making tools (`shader_editor.rs`).
    dev: bool,
    /// Draw the world map to this file and exit, instead of playing.
    map: Option<std::path::PathBuf>,
    map_size: u32,
    map_at: (i32, i32),
    /// Blocks to a pixel.
    map_scale: u32,
    /// Draw the layout worlds had before great rivers.
    classic: bool,
}

fn parse_args() -> Args {
    let mut seed = WorldSettings::default().seed;
    let mut render_distance = None;
    let mut instance = None;
    let mut dev = false;
    let (mut map, mut map_size, mut map_at) = (None, 1024, (0, 0));
    let (mut map_scale, mut classic) = (1, false);
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--seed" | "-s" => {
                if let Some(v) = args.next().and_then(|v| v.parse().ok()) {
                    seed = v;
                }
            }
            "--render-distance" | "-r" => {
                if let Some(v) = args.next().and_then(|v| v.parse().ok()) {
                    render_distance = Some(v);
                }
            }
            "--instance" => instance = args.next(),
            "--dev" => dev = true,
            "--map" => map = args.next().map(std::path::PathBuf::from),
            "--map-size" => {
                if let Some(v) = args.next().and_then(|v| v.parse::<u32>().ok()) {
                    map_size = v.clamp(64, 8192);
                }
            }
            "--map-scale" => {
                if let Some(v) = args.next().and_then(|v| v.parse::<u32>().ok()) {
                    map_scale = v.clamp(1, 256);
                }
            }
            "--classic" => classic = true,
            "--map-at" => {
                let at = args.next().and_then(|v| {
                    let (x, z) = v.split_once(',')?;
                    Some((x.trim().parse().ok()?, z.trim().parse().ok()?))
                });
                map_at = at.unwrap_or(map_at);
            }
            "--version" | "-V" => {
                println!("craftmjne {}", env!("CARGO_PKG_VERSION"));
                std::process::exit(0);
            }
            other => eprintln!("unknown argument: {other}"),
        }
    }
    Args { seed, render_distance, instance, dev, map, map_size, map_at, map_scale, classic }
}

/// Reconnects stdout/stderr to whatever terminal launched this process, if
/// any. `windows_subsystem = "windows"` starts with no console at all, so
/// even `craftmjne --version` run from an open PowerShell would otherwise
/// print nothing; `AttachConsole` with the parent-process pseudo-handle
/// borrows that terminal's console when one exists, and fails harmlessly
/// (nothing to attach to) on a plain double-click. Same fix as the
/// launcher's `launcher/src/diagnostics.rs::attach_console`.
#[cfg(windows)]
fn attach_console() {
    use windows_sys::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
    // SAFETY: no arguments to get wrong; documented to fail cleanly when the
    // process has no parent console.
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

#[cfg(not(windows))]
fn attach_console() {}

/// `--map`: the process exit code.
fn write_map(file: &std::path::Path, args: &Args) -> i32 {
    let (seed, at, size, scale) = (args.seed, args.map_at, args.map_size, args.map_scale);
    let mut gen = TerrainGenerator::new(seed, &BlockRegistry::with_defaults());
    if !args.classic {
        gen = gen.with_great_rivers();
    }
    println!("drawing {size} x {size} pixels, {scale} blocks each, around {at:?} of seed {seed}...");
    let image = if scale == 1 { craftmjne::map::render(&gen, at, size) } else { craftmjne::map::render_far(&gen, at, size, scale) };
    match image.save(file) {
        Ok(()) => {
            println!("wrote {}", file.display());
            0
        }
        Err(e) => {
            eprintln!("couldn't write {}: {e}", file.display());
            1
        }
    }
}

fn main() {
    attach_console();
    let args = parse_args();
    if let Some(file) = &args.map {
        std::process::exit(write_map(file, &args));
    }
    let smoke = std::env::var_os("CRAFT_SMOKE").is_some();
    // UI preview mode: `CRAFT_SHOT=<screen> CRAFT_SHOT_OUT=<file.png> craftmjne` opens one
    // screen over a throwaway save folder, saves a screenshot and exits. See `ui_shot`.
    let shot = std::env::var("CRAFT_SHOT").ok();
    let smoke_like = smoke || shot.is_some();

    // CI / smoke mode: redirect saves to a throwaway directory so automated
    // runs never touch (or depend on) a real user profile.
    let store = if smoke_like {
        let dir = std::env::temp_dir().join(format!("craftmjne-smoke-{}", std::process::id()));
        SaveStore::at(dir)
    } else {
        SaveStore::default()
    }
    .with_instance(args.instance.clone());

    let graphics = store.load_graphics_settings();
    let settings = WorldSettings {
        seed: args.seed,
        render_distance: args.render_distance.unwrap_or(graphics.render_distance),
    };

    let mut app = App::new();
    app.insert_resource(craftmjne::shader_editor::DevMode(args.dev))
        .insert_resource(settings)
        .insert_resource(store)
        .add_plugins(
            // Bevy's default window handling is back: nothing needs to
            // intercept the close button any more, now that quitting no
            // longer has to give a staged self-update a chance to apply.
            DefaultPlugins.set(WindowPlugin {
                primary_window: Some(Window {
                    title: "Craftmjne".into(),
                    ..default()
                }),
                ..default()
            }),
        )
        .init_state::<AppState>()
        .add_plugins(bevy::diagnostic::FrameTimeDiagnosticsPlugin::default())
        .add_plugins((
            world::WorldPlugin,
            render::RenderSetupPlugin,
            player::PlayerPlugin,
            light::LightPlugin,
            sky::SkyPlugin,
            interact::InteractPlugin,
            inventory::InventoryPlugin,
            knap_ui::KnapUiPlugin,
            items::ItemsPlugin,
            health::HealthPlugin,
            commands::CommandsPlugin,
            chat::ChatPlugin,
            ui::UiPlugin,
            menu::MenuPlugin,
        ))
        .add_plugins((entities::EntitiesPlugin, block_models::BlockModelsPlugin, particles::ParticlesPlugin, damage::DamagePlugin, craftmjne::mobs::MobPlugin, craftmjne::mobs::render::MobVisualPlugin, states::StatesPlugin, craftmjne::curing::CuringPlugin))
        .add_plugins((craftmjne::packs::PackPlugin, craftmjne::pack_panel::PackPanelPlugin, craftmjne::fonts::FontPlugin, craftmjne::keybinds::KeybindPlugin, craftmjne::mod_controls::ModControlsPlugin, craftmjne::lang::LanguagePlugin, craftmjne::settings::SettingsPlugin, craftmjne::sound::SoundPlugin, craftmjne::shader_editor::ShaderEditorPlugin, craftmjne::far::FarPlugin))
        .insert_resource(craftmjne::far::FarDistance(graphics.far_distance));

    // CI / smoke mode: skip the menu, drop straight into a throwaway world,
    // let it stream in, save a screenshot, and exit. Run with:
    // CRAFT_SMOKE=1 cargo run -- --seed 7
    if let Some(name) = shot {
        for (i, world) in ["Survival Island", "Creative Sandbox", "Modded Test"].iter().enumerate() {
            let store = app.world().resource::<SaveStore>().clone();
            let _ = store.create_world(world, 100 + i as u32, if i == 1 { GameMode::Creative } else { GameMode::Survival });
        }
        if name == "pause" || name == "far" || name == "game" || name == "inventory" || (name == "shader" || name.starts_with("shader-")) {
            app.add_systems(Update, enter_smoke_world.run_if(in_state(AppState::MainMenu)));
        }
        // `CRAFT_CJK=ja|zh-Hans|zh-Hant` picks the regional forms of the Chinese/Japanese screen.
        if let Some(style) = std::env::var("CRAFT_CJK").ok().and_then(|l| craftmjne::cjk::Style::from_language(&l)) {
            app.insert_resource(craftmjne::cjk::CjkStyle(style));
        }
        if name == "shader" || name.starts_with("shader-") {
            app.insert_resource(craftmjne::shader_editor::DevMode(true)).add_systems(Update, open_shader_editor.run_if(in_state(AppState::InGame)));
        }
        if name == "far" {
            app.add_systems(Update, look_out.run_if(in_state(AppState::InGame)));
        }
        app.insert_resource(ShotScreen(name)).add_systems(Update, ui_shot);
    }
    if smoke {
        app.add_systems(Update, enter_smoke_world.run_if(in_state(AppState::MainMenu)))
            .add_systems(Update, smoke_test);
    }

    app.run();
}

/// Runs only while still in `MainMenu`, so it fires exactly once: creates a
/// throwaway world and jumps straight into it, skipping the menu entirely.
fn enter_smoke_world(
    mut commands: Commands,
    settings: Res<WorldSettings>,
    store: Res<SaveStore>,
    mut next_state: ResMut<NextState<AppState>>,
) {
    let (slug, mut meta) = store
        .create_world("smoke-test", settings.seed, GameMode::default())
        .expect("create smoke-test world");
    // Looking somewhere in particular is for a world as the game makes it
    // now, with great rivers.
    meta.great_rivers = view_point().is_some();
    commands.insert_resource(ActiveWorld { slug, meta });
    next_state.set(AppState::InGame);
}

fn smoke_test(
    mut commands: Commands,
    time: Res<Time>,
    mut phase: Local<u32>,
    mut exit: EventWriter<AppExit>,
    map: Res<craftmjne::world::ChunkMap>,
) {
    use bevy::render::view::screenshot::{save_to_disk, Screenshot};
    let t = time.elapsed_secs();
    if *phase == 0 && t > 20.0 {
        let (generated, meshed) = map.stats();
        info!("smoke: {generated} chunks generated, {meshed} meshed; capturing smoke.png");
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk("smoke.png"));
        *phase = 1;
    } else if *phase == 1 && t > 24.0 {
        info!("smoke: done");
        exit.write(AppExit::Success);
    }
}

/// The `shader` screenshot: once the world has had time to appear, opens the dev editor on
/// grass and picks a colour, so the picture shows the change live.
fn open_shader_editor(
    time: Res<Time>,
    mut done: Local<bool>,
    mut editor: ResMut<craftmjne::shader_editor::ShaderEditor>,
    mut players: Query<&mut craftmjne::player::Player>,
    shot: Res<ShotScreen>,
    mut clock: ResMut<craftmjne::sky::DayNightClock>,
) {
    use craftmjne::look::{Tab, Value};
    use craftmjne::world_editor::Page;
    // `shader-day|sunset|night|light` open the World side on that page.
    let page = match shot.0.as_str() {
        "shader-day" => Some(Tab::Day),
        "shader-sunset" => Some(Tab::Sunset),
        "shader-night" => Some(Tab::Night),
        "shader-light" => Some(Tab::Light),
        _ => None,
    };
    // Look down at the grass for the block side, out at the sky for the world side.
    for mut player in &mut players {
        match page {
            None => player.pitch = -0.9,
            // Due west, where the sun sets.
            Some(Tab::Sunset) => (player.pitch, player.yaw) = (0.15, std::f32::consts::FRAC_PI_2),
            Some(Tab::Light) => player.pitch = -0.4,
            Some(_) => player.pitch = 0.25,
        }
    }
    if *done || time.elapsed_secs() < 6.0 {
        return;
    }
    *done = true;
    let Some(page) = page else {
        editor.open_on("grass", "#d98030");
        return;
    };
    editor.open = true;
    editor.light_block = "torch".into();
    editor.show_page(Page::Look(page));
    if let Some(time) = page.time() {
        clock.elapsed = time;
        editor.freeze = true;
    }
    let colour = |c: &str| Value::Color(c.to_string());
    match page {
        Tab::Sunset => {
            editor.set_world("sunset.sky", colour("#3b3a6e"));
            editor.set_world("sunset.horizon", colour("#ff8a3c"));
            editor.set_world("sunset.light", colour("#ffb27a"));
            editor.set_world("sunset.glow_strength", Value::Number(1.0));
        }
        Tab::Night => editor.set_world("night.stars", Value::Number(1.2)),
        Tab::Light => {
            editor.set_world("grade.saturation", Value::Number(1.0));
            editor.set_world("light.ambient", Value::Number(0.055));
        }
        _ => {}
    }
}

/// The `far` screenshot: from high above the start, looking out over the far terrain.
/// `CRAFT_AT=x,z,height,yaw` chooses where `CRAFT_SHOT=far` looks from.
fn view_point() -> Option<[f32; 4]> {
    let value = std::env::var("CRAFT_AT").ok()?;
    let mut parts = value.split(',').map(|p| p.trim().parse().ok());
    Some([parts.next()??, parts.next()??, parts.next()??, parts.next()??])
}

fn look_out(mut players: Query<&mut craftmjne::player::Player>) {
    for mut player in &mut players {
        if player.spawned {
            player.fly = true;
            player.vel = Vec3::ZERO;
            player.pos.y = 150.0;
            player.pitch = -0.42;
            player.yaw = 1.1;
            if let Some([x, z, y, yaw]) = view_point() {
                player.pos = Vec3::new(x, y, z);
                player.yaw = yaw;
            }
        }
    }
}

/// Which screen `CRAFT_SHOT` asked for.
#[derive(Resource)]
struct ShotScreen(String);

/// Opens the requested screen, waits for it to draw, saves a screenshot and exits.
/// Screens: `main`, `worlds`, `create`, `mods`, `settings-<player|rendering|sound|
/// controls|options|mods>`, `pause`, `shader` (the dev editor), and `game` (the world with nothing over it). There is no other way to look at the UI from a
/// machine with no screen, so this is how menu changes get checked by eye.
fn ui_shot(
    mut commands: Commands,
    time: Res<Time>,
    shot: Res<ShotScreen>,
    mut phase: Local<u32>,
    mut next: ResMut<NextState<AppState>>,
    mut worlds_mode: ResMut<craftmjne::menu::WorldsScreenMode>,
    mut view: ResMut<craftmjne::settings::SettingsView>,
    mut paused: ResMut<craftmjne::state::PauseState>,
    mut inventory: ResMut<craftmjne::inventory::InventoryState>,
    mut focus: ResMut<craftmjne::menu_nav::MenuFocus>,
    buttons: Query<(Entity, &GlobalTransform), With<Button>>,
    buttons_roots: Query<Entity, With<craftmjne::menu::MainMenuRoot>>,
    mut exit: EventWriter<AppExit>,
) {
    use bevy::render::view::screenshot::{save_to_disk, Screenshot};
    use craftmjne::settings::{ControlsTab, Section};
    let t = time.elapsed_secs();
    let name = shot.0.as_str();
    let in_game = name == "pause" || name == "far" || name == "game" || name == "inventory" || (name == "shader" || name.starts_with("shader-"));
    let out = std::env::var("CRAFT_SHOT_OUT").unwrap_or_else(|_| "shot.png".to_string());
    match *phase {
        0 if t > 1.0 => {
            match name {
                "worlds" | "create" | "world-options" => next.set(AppState::Worlds),
                "mods" => next.set(AppState::Mods),
                n if n.starts_with("settings") => next.set(AppState::Settings),
                _ => {}
            }
            *phase = 1;
        }
        1 if t > 3.0 => {
            match name {
                "create" => *worlds_mode = craftmjne::menu::WorldsScreenMode::Create,
                "world-options" => *worlds_mode = craftmjne::menu::WorldsScreenMode::Options,
                "fonts" | "scripts" | "cjk" | "natives" | "world" | "asia1" | "asia2" | "mongol" | "joined" | "conjuncts" => {
                    let scripts = name == "scripts";
                    let cjk = name == "cjk";
                    let natives = name == "natives";
                    let world = name == "world";
                    let asia1 = name == "asia1";
                    let asia2 = name == "asia2";
                    let mongol = name == "mongol";
                    let joined = name == "joined";
                    let conjuncts = name == "conjuncts";
                    for e in &buttons_roots {
                        commands.entity(e).despawn();
                    }
                    commands.spawn((
                        Node { width: Val::Percent(100.0), height: Val::Percent(100.0), flex_direction: FlexDirection::Column, padding: UiRect::all(Val::Px(24.0)), row_gap: Val::Px(6.0), ..default() },
                        BackgroundColor(Color::srgb(0.16, 0.12, 0.09)),
                    ))
                    .with_children(|p| {
                        let sample: &[(f32, &str)] = if joined {
                            &[
                                (24.0, "Arabic:  مرحبا بالعالم السلام عليكم كيف حالك  لا"),
                                (24.0, "Persian: پارسی چای ژاله گل کتاب فارسی  گچپژ"),
                                (24.0, "Syriac:  ܣܘܪܝܝܐ ܫܠܡܐ ܒܝܬ ܡܠܟܐ ܐܠܗܐ ܟܬܒܐ ܒܪܝܫܝܬ"),
                                (24.0, "N'Ko:    ߒߞߏ ߞߊ߲ ߘߋ߲ ߛߓߍ ߝߊ߲ߠߊ ߊߋߌߍߎߏ"),
                                (24.0, "Mandaic: ࡌࡀࡍࡃࡀࡉࡀ ࡁࡂࡃࡄࡅࡆࡇࡈࡉ ࡌࡍࡎࡏ"),
                                (24.0, "Mongol:  ᠮᠣᠩᠭᠣᠯ ᠤᠯᠤᠰ ᠪᠢᠴᠢᠭ ᠮᠠᠨᠵᡠ ᡤᡳᠰᡠᠨ ᠲᠣᠳᠣ"),
                                (24.0, "Hindi:   क्षत्रिय ज्ञान श्री प्रेम धर्म कर्म क्या"),
                                (24.0, "Mixed: hello مرحبا ܣܘܪܝܝܐ world ᠮᠣᠩᠭᠣᠯ 123"),
                                (12.0, "مرحبا ܣܘܪܝܝܐ ߒߞߏ ࡌࡀࡍ ᠮᠣᠩᠭᠣᠯ क्षत्रिय (twelve)"),
                            ]
                        } else if conjuncts {
                            &[
                                (24.0, "Bengali: ক্ষ ক্ত স্ত র্ক  Gujarati: ક્ષ ત્ર ર્ક"),
                                (24.0, "Plain Gujarati: ક ષ ત ર  કષ તર"),
                                (24.0, "Odia: କ୍ଷ ଷ୍ଟ  Malayalam: ക്ഷ ന്ത  Gurmukhi: ਸ੍ਹ ਪ੍ਰ"),
                                (24.0, "Kannada: ಕ್ಷ ಸ್ತ ರ್ಕ  Telugu: క్ష స్త ప్ర"),
                                (24.0, "Khmer: ក្ខ ស្ត ក្រ ស្ថាន  Burmese: က္ခ ပ္ပ ဗုဒ္ဓ"),
                                (24.0, "Javanese: ꦏ꧀ꦐ  Balinese: ᬓ᭄ᬔ  Tibetan: ཀྐ སྒ བྲ  Sundanese: ᮊ᮫ᮌ"),
                                (24.0, "Sinhala: ක්‍ය ක්‍ර ක්‍ෂ  Tamil: க்ஷ ஸ்ரீ  Bengali ya-phala: ক্য ন্য"),
                                (24.0, "Malayalam chillu: ണ്‍ ന്‍ ര്‍ ല്‍ ള്‍  Khmer: ក្ខុ ស្តូ  Tibetan: ཀྐུ"),
                                (24.0, "Buginese: ᨀᨙ ᨀᨗ ᨀᨘ  Tagalog: ᜃᜒ ᜃᜓ  Batak: ᯂᯰ"),
                            ]
                        } else if mongol {
                            &[
                                (24.0, "Before (separate letters, left to right):  ᠮᠣᠩᠭᠣᠯ ᠤᠯᠤᠰ ᠪᠢᠴᠢᠭ"),
                                (24.0, "After (joined, upright, columns left to right) ->"),
                            ]
                        } else if asia1 {
                            &[
                                (24.0, "Монгол Улс, Улаанбаатар. Өнөөдөр сайхан үдэш. ӨөҮү ҢңҺһ"),
                                (24.0, "ᠮᠣᠩᠭᠣᠯ ᠤᠯᠤᠰ ᠪᠢᠴᠢᠭ ᠮᠠᠨᠵᡠ ᡤᡳᠰᡠᠨ ᠲᠣᠳᠣ ꡖꡍꡂꡛ ꡏꡡꡃꡡꡙ"),
                                (24.0, "ગુજરાતી ભાષા કેમ છો? નમસ્તે  ਪੰਜਾਬੀ ਭਾਸ਼ਾ ਸਤ ਸ੍ਰੀ ਅਕਾਲ"),
                                (24.0, "বাংলা ভাষা আমি বাংলায় গান গাই। অসমীয়া  தமிழ் மொழி வணக்கம் உலகம்"),
                                (24.0, "ಕನ್ನಡ ಭಾಷೆ ನಮಸ್ಕಾರ ಜಗತ್ತು  മലയാളം ഭാഷ നമസ്കാരം ലോകം"),
                                (24.0, "සිංහල භාෂාව ආයුබෝවන් ලෝකය  తెలుగు భాష నమస్కారం ప్రపంచం"),
                                (24.0, "ଓଡ଼ିଆ ଭାଷା ନମସ୍କାର  ދިވެހި ބަސް ހެޔޮ ދުވަހަކަށް"),
                                (24.0, "བོད་སྐད། བཀྲ་ཤིས་བདེ་ལེགས། སངས་རྒྱས། ཨོཾ་མ་ཎི་པདྨེ་ཧཱུྃ"),
                                (12.0, "Монгол ᠮᠣᠩᠭᠣᠯ ગુજરાતી ਪੰਜਾਬੀ বাংলা தமிழ் ಕನ್ನಡ മലയാളം සිංහල བོད་སྐད (twelve)"),
                            ]
                        } else if asia2 {
                            &[
                                (24.0, "ᱥᱟᱱᱛᱟᱲᱤ ᱯᱟᱹᱛᱷᱟᱲ ᱚᱞ ᱪᱤᱠᱤ  မြန်မာဘာသာ မင်္ဂလာပါ ကမ္ဘာ"),
                                (24.0, "ພາສາລາວ ສະບາຍດີ ໂລກ  ภาษาไทย สวัสดีชาวโลก ผู้ใหญ่ น้ำ"),
                                (24.0, "ភាសាខ្មែរ សួស្តីពិភពលោក ក្រុង  Tiếng Việt: Xin chào thế giới!"),
                                (24.0, "Nguyễn Thị Hương, Đà Nẵng, Hà Nội. ẤẦẨẪẬ ẮẰẲẴẶ ỂỆỐỒ ƠƯ ỵỹỷ"),
                                (24.0, "ᜊᜌ᜔ᜊᜌᜒᜈ᜔ ᜃᜈ᜔ᜆᜓ  ᜰᜲᜳ ᜱ  ᨒᨚᨈᨑ ᨅᨘᨁᨗᨔ  ᬩᬲᬩᬮᬶ ᬫᬦᬸᬲ"),
                                (24.0, "ꦧꦱꦗꦮ ꦱꦸꦩꦸꦮꦺ  ᮘᮞ ᮞᮥᮔ᮪ᮓ ᮎᮨᮔ᮪  ᯅᯖᯂ᯲ ᯖᯬᯅ"),
                                (24.0, "ꆈꌠꁱꂷ ꀀꀁꀂꀃ ꑍꆏ  𖼀𖼁𖼂 𖽐𖽑  𛅰𛅱𛅲 𛆀𛆁"),
                                (24.0, "ㄅㄆㄇㄈ ˊˇˋ˙ ㄓㄨㄥ ㄨㄣˊ ㄏㄢˋ ㄩˇ ㄓㄨˋ ㄧㄣ"),
                                (12.0, "ᱥᱟᱱᱛᱟᱲᱤ မြန်မာ ພາສາລາວ ไทย ខ្មែរ Việt ᜊᜌ᜔ᜊᜌᜒᜈ᜔ ᬩᬲᬩᬮᬶ ꆈꌠ (twelve)"),
                            ]
                        } else if world {
                            &[
                                (24.0, "Η γρήγορη καφέ αλεπού πηδά πάνω από το τεμπέλικο σκυλί. ΑΒΓΔΕΖΗΘΙΚΛΜΝΞΟΠΡΣΤΥΦΧΨΩ ΐΰ"),
                                (24.0, "Ἐν ἀρχῇ ἦν ὁ λόγος, καὶ ὁ λόγος ἦν πρὸς τὸν θεόν · Ϙ Ϡ Ϟ"),
                                (24.0, "Հայաստան Երևան, Բարև աշխարհ։ ԱԲԳԴԵԶ աբգդեզ"),
                                (24.0, "საქართველო თბილისი გამარჯობა მსოფლიო ᲐᲑᲒ Ⴀ ⴀ"),
                                (24.0, "ܣܘܪܝܝܐ ܫܠܡܐ ܒܝܬ ܡܠܟܐ ܐܠܗܐ ܟܬܒܐ ܒܪܝܫܝܬ  ܫܠܵܡܵܐ"),
                                (24.0, "ࡌࡀࡍࡃࡀࡉࡀ ࡁࡂࡃࡄࡅࡆࡇࡈࡉ ࡌࡍࡎࡏ ࡀࡔࡅࡄ"),
                                (24.0, "Ⲙⲉⲧⲣⲉⲙⲛ̀ⲭⲏⲙⲓ ⲁⲃⲅⲇⲉⲋⲍⲏⲑ ⲀⲂⲄⲆ ϣϥϧϩϫϭϯ"),
                                (24.0, "አማርኛ ኢትዮጵያ ሰላም ለዓለም ሀሁሂሃሄህሆ ግዕዝ ቀዳማዊ"),
                                (24.0, "ⵜⴰⵎⴰⵣⵉⵖⵜ ⴰⵣⵓⵍ ⵜⵉⴼⵉⵏⴰⵖ ⴰⵎⴰⵣⵉⵖ ⵏ ⴻⵓⵜⵉⴼⵉⵏⴰⵖ ⵯ ⵿"),
                                (24.0, "ߒߞߏ ߞߊ߲ ߘߋ߲ ߛߓߍ ߝߊ߲ߠߊ ߊߋߌߍߎߏ ߀߁߂߃"),
                                (24.0, "ꕙꔤ ꗳ ꔔꘋ ꕉꕮ ꘉꘋꖸ ꔀꔁꔂ"),
                                (12.0, "Αβγ Ա Ⴀ ܐ ࡀ Ⲁ አ ⵜ ߊ ꔀ (twelve)"),
                            ]
                        } else if natives {
                            &[
                                (24.0, "ᏣᎳᎩ ᏓᎶᏂᎨᏍᏗ ᎠᏂᏴᏫᏯ ᎣᏏᏲ ᏙᎯᏧ  ꭰꭱꭲꭳꭴ ꮃꮄꮅ ᏗᎦᏘ"),
                                (24.0, "ᓀᐦᐃᔭᐍᐏᐣ ᐊᓯᔾᔨᐧᐃᐧᑭᓯᓯᐤ ᐱᐢᑯᓯ ᑭᑌᐧᐃᓄᐊ ᑲᐦᐋᐧᐃ  ᐊᒥᐢᑯᐧᐃᓂᐃᐧᑯᐤ"),
                                (24.0, "ᐃᓄᒃᑎᑐᑦ ᓄᓇᕗᑦ ᐅᖃᐅᓯᖅ ᖃᓄᐃᓕᐅᕈᑎᒃ ᑕᑯᔭᒐᓕᒋᐊᖅ ᐊᐃᑉᐹᐱ ᓇᑦᑎᒍ"),
                                (24.0, "Þú ert íslensk? Já, Ðór ætlar að fara í Öxará. Þórður, Ásgeir, Æsa, Ólöf, Hrafnhildur Ýr."),
                                (24.0, "Yupʼik: Yup\u{2BC}ik, cetaman, ḿikelnguq, ńukaq, qayaq, u\u{361}gaaq, ll rr ss gg ng ńg  Inuit: łŋ ŁŊ  Cree: nêhiyawêwin wîpâc"),
                                (12.0, "ᏣᎳᎩ ᐃᓄᒃᑎᑐᑦ ᓀᐦᐃᔭᐍᐏᐣ Þórður Yupʼik łŋ (twelve)"),
                            ]
                        } else if cjk {
                            &[
                                (24.0, "ひらがな あいうえお かきくけこ さしすせそ たちつてと なにぬねの はひふへほ まみむめも やゆよ らりるれろ わをん"),
                                (24.0, "カタカナ アイウエオ カキクケコ ガギグゲゴ パピプペポ ヴ ー ｱｲｳｴｵ ｶﾞ"),
                                (24.0, "日本語のテキスト。「こんにちは、世界！」 漢字仮名交じり文"),
                                (24.0, "直 骨 令 刃 海 角 糸 飲 食 語 話 読 鳥 魚 雪 愛 国 学 校"),
                                (24.0, "中文文本。你好，世界！简体字：汉语 学习 电脑 门 车 马 鸟 鱼"),
                                (24.0, "繁體字：漢語 學習 電腦 門 車 馬 鳥 魚 龍 龜 鬱 體 灣"),
                                (24.0, "ㄅㄆㄇㄈ ㄉㄊㄋㄌ ㄍㄎㄏ ㄐㄑㄒ ㄓㄔㄕㄖ ㄗㄘㄙ ㄚㄛㄜ ㄧㄨㄩ"),
                                (24.0, "nǐ hǎo, shìjiè  mā má mǎ mà  lǜ nǚ  ǖ ǘ ǚ ǜ  Tōkyō Ōsaka"),
                                (24.0, "〒〃々〆〇〈〉《》「」『』【】〔〕〜 ① ② ③ ㈱ ㌔ ㍿ ＡＢＣ１２３"),
                                (24.0, "※ → ← ↑ ↓ ⇒ ≠ ≦ ≧ ∞ ∴ ─│┌┐└┘ ■□●○◎▲△▼▽◆◇ ★☆♪♯♭ †‡…‥—“”‘’ ℃ № Σ π α β"),
                                (24.0, "鬱 龍 驫 麤 齉 灕 㐂 𠀀 𠮷 𪚥"),
                                (12.0, "日本語 中文 繁體 ひらがな カタカナ nǐ hǎo (twelve)"),
                            ]
                        } else if scripts {
                            &[
                                (24.0, "Привет, мир! Съешь ещё этих мягких булок"),
                                (24.0, "АБВГДЕЁЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯ"),
                                (24.0, "абвгдеёжзийклмнопрстуфхцчшщъыьэюя ЇїЄєҐґ"),
                                (24.0, "שלום עולם אבגדהוזחטיכךלמםנןסעפףצץקרשת"),
                                (24.0, "안녕하세요 한국어 가나다라마바사 값 닭 읽 꽃"),
                                (24.0, "ㄱㄴㄷㄹㅁㅂㅅㅇㅈㅊㅋㅌㅍㅎ ㅏㅑㅓㅕㅗㅛㅜㅠㅡㅣ ㅘㅝㅢ"),
                                (24.0, "مرحبا بالعالم السلام عليكم كيف حالك"),
                                (24.0, "ابتثجحخدذرزسشصضطظعغفقكلمنهوي ءأإآؤئة"),
                                (24.0, "नमस्ते दुनिया। हिन्दी भाषा कितनी सुंदर है"),
                                (24.0, "कखगघङचछजझञटठडढणतथदधनपफबभमयरलळवशषसह"),
                                (24.0, "का कि की कु कू कृ के कै को कौ कं कँ कः अआइईउऊऋएऐओऔ ०१२३"),
                                (24.0, "السَّلامُ عَلَيْكُمْ  لا  الله  كِتابٌ  ٠١٢٣٤٥٦٧٨٩"),
                                (24.0, "پارسی چای ژاله گل کتاب فارسی  ٹ ڈ ڑ  ۰۱۲۳۴۵۶۷۸۹"),
                                (24.0, "שָׁלוֹם עוֹלָם בְּרֵאשִׁית"),
                                (24.0, "क्ष त्र ज्ञ श्री क्या प्रेम धर्म कर्म पत्र क्लेश अग्नि"),
                                (12.0, "Привет שלום 안녕하세요 مرحبا नमस्ते (twelve)"),
                            ]
                        } else {
                            &[
                            (24.0, "The quick brown fox jumps over the lazy dog."),
                            (24.0, "THE QUICK BROWN FOX! 0123456789 (){}[]<>+-=*/@#$%&"),
                            (24.0, "àéîõü ÀÉÎÕÜ ñÑ çÇ ¡Hola! ¿Qué? ß æÆ øØ © € £ ~^`|_"),
                            (12.0, "The quick brown fox jumps over the lazy dog. (twelve)"),
                            (24.0, "😀😃😄😁😆😅🤣😂🙂😉😊😇🥰😍🤩😘😋😛🤔😎😴😭😱😡💀👻🤖"),
                            (24.0, "❤🧡💛💚💙💜🖤⭐✨🔥💧☀☁❄⚡🌈🌳🌵🍎🍌🍉🍕🍔🍪☕🍺"),
                            (24.0, "🐶🐱🐭🐰🦊🐻🐼🐷🐸🦁🐢🐝🦋🐙🐳🔑💣🎁🏆👑💎💡🚀🏠🕐🌑🌓🌕⬆➡"),
                            (24.0, "🇺🇸🇫🇷🇩🇪🇯🇵🇧🇷🇬🇧🇨🇦🇦🇺🇮🇳🇨🇳🇰🇷🇮🇹🇪🇸🇲🇽🇷🇺🇿🇦🇳🇬🇪🇬🇸🇦🇹🇷🇺🇦🇸🇪🇳🇴🇨🇭🇪🇺🇺🇳"),
                            (24.0, "\u{1F3F4}\u{E0075}\u{E0073}\u{E0074}\u{E0078}\u{E007F} \u{1F3F4}\u{E0067}\u{E0062}\u{E0073}\u{E0063}\u{E0074}\u{E007F} \u{1F3F4}\u{E0067}\u{E0062}\u{E0065}\u{E006E}\u{E0067}\u{E007F} \u{1F3F3}\u{FE0F}\u{200D}\u{1F308} \u{1F3F4}\u{200D}\u{2620}\u{FE0F} \u{1F3C1}\u{1F6A9}\u{1F38C} \u{1F52B}"),
                            (24.0, "👍🏻👍🏼👍🏽👍🏾👍🏿 👋🏽 1\u{FE0F}\u{20E3}2\u{FE0F}\u{20E3}3\u{20E3}#\u{FE0F}\u{20E3}*\u{FE0F}\u{20E3} ♈♉♊♋♌♍♎♏♐♑♒♓⛎"),
                            ]
                        };
                        if mongol {
                            p.spawn(Node { flex_direction: FlexDirection::Row, column_gap: Val::Px(48.0), margin: UiRect::top(Val::Px(8.0)), ..default() }).with_children(|r| {
                                for (text, tint) in [
                                    ("ᠮᠣᠩᠭᠣᠯ ᠤᠯᠤᠰ ᠪᠢᠴᠢᠭ ᠮᠣᠩᠭᠣᠯ ᠤᠯᠤᠰ ᠪᠢᠴᠢᠭ ᠮᠣᠩᠭᠣᠯ", Color::WHITE),
                                    ("ᠮᠠᠨᠵᡠ ᡤᡳᠰᡠᠨ ᠮᠠᠨᠵᡠ ᡤᡳᠰᡠᠨ", Color::srgb(0.9, 0.8, 0.5)),
                                    ("ᠲᠣᠳᠣ ᠪᠢᠴᠢᠭ ᠲᠣᠳᠣ ᠪᠢᠴᠢᠭ ᠲᠣᠳᠣ", Color::srgb(0.6, 0.85, 1.0)),
                                ] {
                                    let mut e = r.spawn(craftmjne::mongolian::VerticalText::new(text, 300, 3));
                                    e.insert(ImageNode { color: tint, ..default() });
                                }
                            });
                        }
                        for (size, line) in sample.iter().copied() {
                            p.spawn((Text::new(line), TextFont { font_size: size, ..default() }, TextColor(Color::WHITE)));
                        }
                    });
                }
                "settings-rendering" => view.section = Section::Rendering,
                "settings-sound" => view.section = Section::Sound,
                "settings-saving" => view.section = Section::Saving,
                "settings-language" => {
                    view.section = Section::Language;
                    view.lang_open = Some("Español".into());
                }
                "settings-mods" => view.section = Section::Mods,
                "settings-controls" => view.section = Section::Controls,
                "settings-controller" => {
                    view.section = Section::Controls;
                    view.device = craftmjne::keybinds::Device::Controller;
                    view.search = "btn:".into();
                }
                "settings-options" => {
                    view.section = Section::Controls;
                    view.controls_tab = ControlsTab::Options;
                }
                _ => {}
            }
            *phase = 2;
        }
        2 if t > if name == "far" { 60.0 } else if in_game { 14.0 } else { 5.0 } => {
            if name == "pause" {
                paused.open = true;
            }
            if name == "inventory" {
                inventory.open = true;
            }
            *phase = 3;
        }
        3 if name == "inventory" && focus.entity.is_none() && t > 15.0 => {
            // Highlight a slot as a controller would, so the screenshot shows it.
            let mut all: Vec<_> = buttons.iter().map(|(e, g)| (e, g.translation())).collect();
            all.sort_by(|a, b| a.1.y.total_cmp(&b.1.y).then(a.1.x.total_cmp(&b.1.x)));
            focus.entity = all.get(12).map(|(e, _)| *e);
        }
        3 if t > if name == "far" { 61.0 } else if in_game { 16.0 } else { 7.0 } => {
            commands.spawn(Screenshot::primary_window()).observe(save_to_disk(out));
            *phase = 4;
        }
        4 if t > if name == "far" { 64.0 } else if in_game { 19.0 } else { 10.0 } => {
            exit.write(AppExit::Success);
        }
        _ => {}
    }
}
