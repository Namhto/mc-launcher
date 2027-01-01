//! The bridge between the UI and the core: the commands the UI may call, and the core's events.
//!
//! There is no launcher logic here. A command hands its arguments to the core and gives back the
//! answer. One that reads a file, asks somebody or waits does that inside `Core::answer` or
//! `Core::answer_async`, because Tauri gives the page no answer at all when a command panics.
//! `src/core/bindings.ts` is generated from this file and the core's types; after a change run
//! `npm run bindings` and look at the difference.

use std::thread;

use mc_launcher_core::auth::SignIn;
use mc_launcher_core::busy::Begun;
use mc_launcher_core::content::Kind;
use mc_launcher_core::content::change::{ModChange, ModRemoval};
use mc_launcher_core::content::choose::{ModVersion, VersionDoubts};
use mc_launcher_core::content::faults::ModFinding;
use mc_launcher_core::content::icons::{Icon, IconOf};
use mc_launcher_core::content::iris::{self, IrisPlan};
use mc_launcher_core::content::mods::{FoundMods, ModSearch};
use mc_launcher_core::content::packs::add::AddedPacks;
use mc_launcher_core::content::packs::copy::PacksElsewhere;
use mc_launcher_core::content::packs::find::{FoundPacks, PackSearch};
use mc_launcher_core::content::packs::online::PackUpdates;
use mc_launcher_core::content::packs::{InstancePack, PackKind};
use mc_launcher_core::content::plan::ModPlan;
use mc_launcher_core::content::portable::{Portable, PresetOf};
use mc_launcher_core::content::update::{InstanceMods, ModUpdates};
use mc_launcher_core::content::{FOUND_ON_A_PAGE, MODRINTH_HOLDS};
use mc_launcher_core::error::Result;
use mc_launcher_core::event::Event;
use mc_launcher_core::instance::{
    Instance, InstanceChange, InstanceCopy, Instances, LONGEST_NAME, NewInstance, WorldNames,
};
use mc_launcher_core::java::{JavaOptions, JavaTest, Memory, MemoryOf};
use mc_launcher_core::launch::{GameLog, Launch, LaunchWish, RunningGame, WindowForAGame};
use mc_launcher_core::loader::demand::LoaderTooOld;
use mc_launcher_core::loader::fabric::FabricVersions;
use mc_launcher_core::meta::GameVersions;
use mc_launcher_core::preset::apply::PresetPlanSeen;
use mc_launcher_core::preset::matrix::PresetGames;
use mc_launcher_core::preset::{PresetChange, PresetSeen, PresetsSeen};
use mc_launcher_core::settings::{CurrentSettings, SettingChange, USUAL_BACKUPS};
use mc_launcher_core::store::DataFolder;
use mc_launcher_core::task::Task;
use mc_launcher_core::text::say;
use mc_launcher_core::world::World;
use mc_launcher_core::world::backup::{RestoreTo, WorldBackup};
use mc_launcher_core::{AppInfo, Core, Outside, Page};
use serde::Serialize;
use specta::Type;
use tauri::{AppHandle, Manager, Runtime, State, Window, WindowEvent};
use tauri_specta::{ErrorHandlingMode, Event as _, collect_commands, collect_events};

use crate::files::{Chooser, Files, Question, hear_drags};
use crate::system;

/// Gives the UI an answer of the core as a value it has to look at, error or not. Anything else that
/// goes wrong, such as a command that does not exist, is a mistake in the program and is thrown.
const TYPED_ERROR: &str = r#"async function typedError<T, E>(result: Promise<T>): Promise<{ status: "ok"; data: T } | { status: "error"; error: E }> {
    try {
        return { status: "ok", data: await result };
    } catch (e) {
        if (typeof e === "object" && e !== null && "code" in e) return { status: "error", error: e as E };
        throw e instanceof Error ? e : new Error(String(e));
    }
}"#;

/// The one Tauri event that carries every event of the core.
#[derive(Debug, Clone, Serialize, Type, tauri_specta::Event)]
pub struct CoreEvent(pub Event);

/// The launcher's name, its version, and the day on which it was released.
#[tauri::command]
fn app_info() -> AppInfo {
    mc_launcher_core::app_info()
}

/// Opens a page about the launcher in the player's browser. The system starts a program for it, so this does
/// not run in the thread of the window.
#[tauri::command(async)]
fn open_page(core: State<'_, Core>, page: Page) -> Result<()> {
    core.answer("open_page", || core.open_page(page))
}

/// Takes a script error of the UI into the launcher log, which is a file.
#[tauri::command(async)]
fn report_problem(core: State<'_, Core>, text: String) -> Result<()> {
    core.answer("report_problem", || core.report_problem(&text))
}

/// What a report of a problem needs, as a text to copy: the version of the launcher, the
/// system, the Java that is installed and the last errors of the launcher log. It reads files, so it does
/// not run in the thread of the window.
#[tauri::command(async)]
fn diagnostics(core: State<'_, Core>) -> Result<String> {
    core.answer("diagnostics", || Ok(core.diagnostics()))
}

/// The settings of the launcher. They are read from their file, so this does not run in the thread of
/// the window.
#[tauri::command(async)]
fn settings(core: State<'_, Core>) -> Result<CurrentSettings> {
    core.answer("settings", || Ok(core.settings()))
}

/// Saves one setting. Two changes at the same time can end in either order, so the UI waits for the
/// first before it sends the second.
#[tauri::command(async)]
fn change_setting(core: State<'_, Core>, change: SettingChange) -> Result<()> {
    core.answer("change_setting", || core.change_setting(change))
}

/// The full path of the data folder.
#[tauri::command]
fn data_folder(core: State<'_, Core>) -> String {
    core.data().root().display().to_string()
}

/// How far the sign-in of the player is. It waits while the sign-in is being kept or deleted, so it
/// does not run in the thread of the window.
#[tauri::command(async)]
fn sign_in_state(core: State<'_, Core>) -> Result<SignIn> {
    core.answer("sign_in_state", || Ok(core.sign_in_state()))
}

/// Opens Microsoft's page in the player's browser and waits for them. How it goes on comes as events.
/// The first request of the launcher makes the network ready, so this does not run in the thread of the
/// window.
#[tauri::command(async)]
fn start_sign_in(core: State<'_, Core>) -> Result<()> {
    core.answer("start_sign_in", || core.start_sign_in())
}

/// Asks Microsoft for a code that the player can type on another device, and waits until it was used.
/// The code comes with an event. This makes the network ready, like `start_sign_in`.
#[tauri::command(async)]
fn start_sign_in_with_code(core: State<'_, Core>) -> Result<()> {
    core.answer("start_sign_in_with_code", || core.start_sign_in_with_code())
}

/// Opens that page once more. The system can take a moment for it, so this does not run in the thread
/// of the window.
#[tauri::command(async)]
fn open_sign_in_page(core: State<'_, Core>) -> Result<()> {
    core.answer("open_sign_in_page", || core.open_sign_in_page())
}

/// Stops waiting for the player. It writes into the launcher log, which is a file.
#[tauri::command(async)]
fn cancel_sign_in(core: State<'_, Core>) -> Result<()> {
    core.answer("cancel_sign_in", || {
        core.cancel_sign_in();
        Ok(())
    })
}

/// Signs the player out. It changes the credential store of the system and a file.
#[tauri::command(async)]
fn sign_out(core: State<'_, Core>) -> Result<()> {
    core.answer("sign_out", || core.sign_out())
}

/// Asks the services anew who the player is. A new name or skin comes with an event.
#[tauri::command]
async fn refresh_profile(core: State<'_, Core>) -> Result<()> {
    core.answer_async("refresh_profile", core.refresh_profile())
        .await
}

/// The ID of the player, to be copied. It can wait for the state of the sign-in, so it does not run in the
/// thread of the window.
#[tauri::command(async)]
fn player_id(core: State<'_, Core>) -> Result<Option<String>> {
    core.answer("player_id", || Ok(core.player_id()))
}

/// Every version of the game, for the player to choose from. It asks Mojang and waits for the answer.
#[tauri::command]
async fn game_versions(core: State<'_, Core>) -> Result<GameVersions> {
    core.answer_async("game_versions", core.game_versions())
        .await
}

/// What Fabric has for a version of the game. It can ask Fabric and wait for the answer.
#[tauri::command]
async fn fabric_versions(core: State<'_, Core>, game: String) -> Result<FabricVersions> {
    core.answer_async("fabric_versions", core.fabric_versions(&game))
        .await
}

/// Adds Fabric to a Vanilla instance, with the recommended loader. It asks Fabric and waits for the answer.
#[tauri::command]
async fn add_fabric(core: State<'_, Core>, instance: String) -> Result<Instance> {
    core.answer_async("add_fabric", core.add_fabric(&instance))
        .await
}

/// The mods of an instance that would need a newer version of the loader than this one. It opens each mod.
#[tauri::command(async)]
fn loader_too_old(
    core: State<'_, Core>,
    instance: String,
    loader: String,
) -> Result<Option<LoaderTooOld>> {
    core.answer("loader_too_old", || core.loader_too_old(&instance, &loader))
}

/// A page of the mods that an instance can have, or without one of those for every version of the game. It asks
/// Modrinth and waits for the answer.
#[tauri::command]
async fn find_mods(
    core: State<'_, Core>,
    instance: Option<String>,
    wanted: ModSearch,
) -> Result<FoundMods> {
    core.answer_async("find_mods", core.find_mods(instance.as_deref(), wanted))
        .await
}

/// The names of these mods, in the same order. It asks Modrinth and waits for the answer.
#[tauri::command]
async fn mod_names(core: State<'_, Core>, projects: Vec<String>) -> Result<Vec<Option<String>>> {
    core.answer_async("mod_names", core.mod_names(projects))
        .await
}

/// The presets of the player, and the files among them that cannot be used.
#[tauri::command(async)]
fn presets(core: State<'_, Core>) -> Result<PresetsSeen> {
    core.answer("presets", || core.presets())
}

/// Makes a new preset.
#[tauri::command(async)]
fn create_preset(core: State<'_, Core>, name: String) -> Result<PresetSeen> {
    core.answer("create_preset", || core.create_preset(&name))
}

/// Makes a copy of a preset.
#[tauri::command(async)]
fn duplicate_preset(core: State<'_, Core>, preset: String, name: String) -> Result<PresetSeen> {
    core.answer("duplicate_preset", || core.duplicate_preset(&preset, &name))
}

/// Changes one thing about a preset.
#[tauri::command(async)]
fn change_preset(
    core: State<'_, Core>,
    preset: String,
    change: PresetChange,
) -> Result<PresetSeen> {
    core.answer("change_preset", || core.change_preset(&preset, change))
}

/// Puts a preset into the recycle bin.
#[tauri::command(async)]
fn delete_preset(core: State<'_, Core>, preset: String) -> Result<()> {
    core.answer("delete_preset", || core.delete_preset(&preset))
}

/// Adds a mod to a preset. It can ask Modrinth for the name of its page.
#[tauri::command]
async fn add_to_preset(
    core: State<'_, Core>,
    preset: String,
    project: String,
    kind: Kind,
) -> Result<PresetSeen> {
    let work = core.add_to_preset(&preset, &project, kind);
    core.answer_async("add_to_preset", work).await
}

/// What of the mods and packs of an instance goes into a preset. It reads their files.
#[tauri::command]
async fn mods_for_preset(core: State<'_, Core>, instance: String) -> Result<Portable> {
    core.answer_async("mods_for_preset", core.mods_for_preset(&instance))
        .await
}

/// Saves the mods of an instance, its packs of Modrinth, or both as a new preset. It can ask Modrinth for the names of their pages.
#[tauri::command]
async fn save_as_preset(
    core: State<'_, Core>,
    instance: String,
    name: String,
    of: PresetOf,
) -> Result<PresetSeen> {
    let work = core.save_as_preset(&instance, &name, of);
    core.answer_async("save_as_preset", work).await
}

/// For which versions of the player's instances a preset is ready. With `asks` it asks Modrinth about what is old or not
/// known, and waits for the answer. Without it the answer comes at once, with what was known before.
#[tauri::command]
async fn preset_games(core: State<'_, Core>, preset: String, asks: bool) -> Result<PresetGames> {
    core.answer_async("preset_games", core.preset_games(&preset, asks))
        .await
}

/// What a preset gives in an instance, before anything is done. The player does without the `skipped` projects.
#[tauri::command]
async fn plan_preset(
    core: State<'_, Core>,
    instance: String,
    preset: String,
    skipped: Vec<String>,
) -> Result<PresetPlanSeen> {
    let plan = core.plan_preset(&instance, &preset, skipped);
    core.answer_async("plan_preset", plan).await
}

/// What a preset gives in a new instance of this version of the game, before there is one.
#[tauri::command]
async fn plan_new_instance(
    core: State<'_, Core>,
    game: String,
    preset: String,
) -> Result<PresetPlanSeen> {
    let plan = core.plan_new_instance(&preset, &game);
    core.answer_async("plan_new_instance", plan).await
}

/// Begins to apply a preset to an instance. `token` is that of the plan which the player has seen.
#[tauri::command]
async fn apply_preset(
    core: State<'_, Core>,
    instance: String,
    preset: String,
    skipped: Vec<String>,
    token: String,
) -> Result<Begun> {
    let begun = core.apply_preset(&instance, &preset, skipped, &token);
    core.answer_async("apply_preset", begun).await
}

/// Shows the player the folder with the presets.
#[tauri::command(async)]
fn show_presets_folder(core: State<'_, Core>) -> Result<()> {
    core.answer("show_presets_folder", || core.show_presets_folder())
}

/// What comes into an instance with a mod. It asks Modrinth and waits for the answer.
#[tauri::command]
async fn plan_mod(core: State<'_, Core>, instance: String, project: String) -> Result<ModPlan> {
    core.answer_async("plan_mod", core.plan_mod(&instance, &project))
        .await
}

/// Whether the mod Iris is loaded at the next start of an instance. It looks at its folder.
#[tauri::command]
async fn has_iris(core: State<'_, Core>, instance: String) -> Result<bool> {
    core.answer_async("has_iris", core.has_iris(&instance))
        .await
}

/// What an instance lacks for its shader packs. It asks Fabric and Modrinth and waits for the answers.
#[tauri::command]
async fn plan_iris(core: State<'_, Core>, instance: String) -> Result<IrisPlan> {
    core.answer_async("plan_iris", core.plan_iris(&instance))
        .await
}

/// The projects of the mods that are in an instance, on or off. It looks at its folder, and asks Modrinth about
/// the files that the launcher has not put there.
#[tauri::command]
async fn mods_there(core: State<'_, Core>, instance: String) -> Result<Vec<String>> {
    core.answer_async("mods_there", core.mods_there(&instance))
        .await
}

/// The icons of mods and packs that the launcher has, in the same order. It asks nobody.
#[tauri::command]
async fn icons(core: State<'_, Core>, of: Vec<IconOf>) -> Result<Vec<Icon>> {
    core.answer_async("icons", async { Ok(core.icons(of).await) })
        .await
}

/// Fetches the icons of projects, and gives what each has then. It asks Modrinth and waits for the answer.
#[tauri::command]
async fn fetch_icons(core: State<'_, Core>, projects: Vec<String>) -> Result<Vec<Option<String>>> {
    core.answer_async("fetch_icons", core.fetch_icons(projects))
        .await
}

/// The mods in the folder of an instance.
#[tauri::command]
async fn instance_mods(core: State<'_, Core>, instance: String) -> Result<InstanceMods> {
    core.answer_async("instance_mods", core.instance_mods(&instance))
        .await
}

/// Which mods of an instance have a newer build. It asks Modrinth and waits for the answer. `anew` asks also when
/// the last answer is only minutes old.
#[tauri::command]
async fn mod_updates(core: State<'_, Core>, instance: String, anew: bool) -> Result<ModUpdates> {
    core.answer_async("mod_updates", core.mod_updates(&instance, anew))
        .await
}

/// Opens the page of a mod in the player's browser.
#[tauri::command(async)]
fn open_mod_page(core: State<'_, Core>, project: String) -> Result<()> {
    core.answer("open_mod_page", || core.open_mod_page(&project))
}

/// Shows the player the folder with the mods of an instance.
#[tauri::command(async)]
fn show_mods_folder(core: State<'_, Core>, instance: String) -> Result<()> {
    core.answer("show_mods_folder", || core.show_mods_folder(&instance))
}

/// The packs of a kind in the folder of an instance.
#[tauri::command]
async fn instance_packs(
    core: State<'_, Core>,
    instance: String,
    kind: PackKind,
) -> Result<Vec<InstancePack>> {
    core.answer_async("instance_packs", core.instance_packs(&instance, kind))
        .await
}

/// A page of the packs of a kind that an instance can have. It asks Modrinth and waits for the answer.
#[tauri::command]
async fn find_packs(
    core: State<'_, Core>,
    instance: Option<String>,
    kind: PackKind,
    wanted: PackSearch,
) -> Result<FoundPacks> {
    let work = core.find_packs(instance.as_deref(), kind, wanted);
    core.answer_async("find_packs", work).await
}

/// The projects of the packs of a kind that are in an instance. It reads its files the first time, and asks Modrinth
/// about those that the launcher has not put there.
#[tauri::command]
async fn packs_there(
    core: State<'_, Core>,
    instance: String,
    kind: PackKind,
) -> Result<Vec<String>> {
    core.answer_async("packs_there", core.packs_there(&instance, kind))
        .await
}

/// Which packs of a kind have a newer build for an instance. It asks Modrinth and waits for the answer. `anew` asks also
/// when the last answer is only minutes old.
#[tauri::command]
async fn pack_updates(
    core: State<'_, Core>,
    instance: String,
    kind: PackKind,
    anew: bool,
) -> Result<PackUpdates> {
    core.answer_async("pack_updates", core.pack_updates(&instance, kind, anew))
        .await
}

/// Begins to add a pack from Modrinth to an instance.
#[tauri::command]
async fn install_pack(
    core: State<'_, Core>,
    instance: String,
    kind: PackKind,
    project: String,
) -> Result<Begun> {
    core.answer_async("install_pack", core.install_pack(&instance, kind, &project))
        .await
}

/// Begins to update a pack of an instance, or all of a kind when none is named.
#[tauri::command]
async fn update_packs(
    core: State<'_, Core>,
    instance: String,
    kind: PackKind,
    project: Option<String>,
) -> Result<Begun> {
    core.answer("update_packs", || {
        core.update_packs(&instance, kind, project.as_deref())
    })
}

/// Lets the player choose files and adds them to the packs of an instance. It waits for the player. When
/// they choose nothing, nothing happens.
#[tauri::command]
async fn choose_packs(
    core: State<'_, Core>,
    files: State<'_, Files>,
    instance: String,
    kind: PackKind,
) -> Result<AddedPacks> {
    let (title, files_of_it) = match kind {
        PackKind::Resource => (say("packs.choose"), say("packs.files")),
        PackKind::Shader => (say("shaders.choose"), say("shaders.files")),
    };
    let work = async {
        let chosen = (files.choose)(Question {
            title,
            kind: files_of_it,
            ending: "zip",
        });
        core.add_packs(&instance, kind, chosen.await).await
    };
    core.answer_async("choose_packs", work).await
}

/// Adds the files that the player has dropped on the window to the packs of an instance.
#[tauri::command]
async fn add_dropped_packs(
    core: State<'_, Core>,
    files: State<'_, Files>,
    instance: String,
    kind: PackKind,
) -> Result<AddedPacks> {
    let work = core.add_packs(&instance, kind, files.take_dropped());
    core.answer_async("add_dropped_packs", work).await
}

/// The packs of another instance, with what the player hears about the version of the game of this one, and which of them
/// it has already.
#[tauri::command]
async fn packs_of_another(
    core: State<'_, Core>,
    instance: String,
    kind: PackKind,
    from: String,
) -> Result<PacksElsewhere> {
    let work = core.packs_of_another(&instance, kind, &from);
    core.answer_async("packs_of_another", work).await
}

/// Begins to copy packs of another instance into this one, by the names of their files.
#[tauri::command]
async fn copy_packs(
    core: State<'_, Core>,
    instance: String,
    kind: PackKind,
    from: String,
    files: Vec<String>,
) -> Result<AddedPacks> {
    let work = core.copy_packs_of(&instance, kind, &from, files);
    core.answer_async("copy_packs", work).await
}

/// Turns a resource pack of an instance on or off, or removes a pack of any kind. While its game runs, that waits for the end.
#[tauri::command]
async fn change_pack(
    core: State<'_, Core>,
    instance: String,
    kind: PackKind,
    file: String,
    change: ModChange,
) -> Result<()> {
    core.answer_async(
        "change_pack",
        core.change_pack(&instance, kind, &file, change),
    )
    .await
}

/// Lets a resource pack of an instance change places with the next one that is on, above it or below it.
#[tauri::command]
async fn move_pack(
    core: State<'_, Core>,
    instance: String,
    file: String,
    is_up: bool,
) -> Result<()> {
    core.answer_async("move_pack", core.move_pack(&instance, &file, is_up))
        .await
}

/// Shows the player the folder with the packs of a kind of an instance.
#[tauri::command(async)]
fn show_packs_folder(core: State<'_, Core>, instance: String, kind: PackKind) -> Result<()> {
    core.answer("show_packs_folder", || {
        core.show_packs_folder(&instance, kind)
    })
}

/// Turns mods of an instance on or off, or removes them. While its game runs, that waits for the end.
#[tauri::command]
async fn change_mods(
    core: State<'_, Core>,
    instance: String,
    files: Vec<String>,
    change: ModChange,
) -> Result<()> {
    let changed = core.change_mods(&instance, files, change);
    core.answer_async("change_mods", changed).await
}

/// The libraries that nothing needs without a mod. It asks Modrinth and waits for the answer.
#[tauri::command]
async fn mod_removal(core: State<'_, Core>, instance: String, file: String) -> Result<ModRemoval> {
    core.answer_async("mod_removal", core.mod_removal(&instance, &file))
        .await
}

/// Begins to update a mod of an instance, or all of them when none is named.
#[tauri::command]
async fn update_mods(
    core: State<'_, Core>,
    instance: String,
    project: Option<String>,
) -> Result<Begun> {
    core.answer("update_mods", || {
        core.update_mods(&instance, project.as_deref())
    })
}

/// The versions of a mod that fit an instance, the newest first. It asks Modrinth and waits for the answer.
#[tauri::command]
async fn mod_versions(
    core: State<'_, Core>,
    instance: String,
    project: String,
) -> Result<Vec<ModVersion>> {
    core.answer_async("mod_versions", core.mod_versions(&instance, &project))
        .await
}

/// Why a version of a mod may not work in an instance. It fetches the files of the version to see what they say.
#[tauri::command]
async fn version_doubts(
    core: State<'_, Core>,
    instance: String,
    project: String,
    version: String,
) -> Result<VersionDoubts> {
    let doubts = core.version_doubts(&instance, &project, &version);
    core.answer_async("version_doubts", doubts).await
}

/// Ends the look at a version, when the player does not wait for it any more.
#[tauri::command]
async fn stop_version_doubts(core: State<'_, Core>) -> Result<()> {
    core.answer("stop_version_doubts", || {
        core.stop_version_doubts();
        Ok(())
    })
}

/// Begins to put another version of a mod into an instance, on which the mod stays.
#[tauri::command]
async fn choose_version(
    core: State<'_, Core>,
    instance: String,
    project: String,
    version: String,
    despite: bool,
) -> Result<Begun> {
    core.answer("choose_version", || {
        core.choose_version(&instance, &project, &version, despite)
    })
}

/// Lets a mod be updated again whose version the player had chosen.
#[tauri::command]
async fn let_mod_update(core: State<'_, Core>, instance: String, project: String) -> Result<()> {
    core.answer_async("let_mod_update", core.let_mod_update(&instance, &project))
        .await
}

/// Begins to put the mods of an instance back to what they were before the last update.
#[tauri::command]
async fn undo_update(core: State<'_, Core>, instance: String) -> Result<Begun> {
    core.answer("undo_update", || core.undo_update(&instance))
}

/// Begins to add a mod to an instance with all that it needs.
#[tauri::command]
async fn add_mod(
    core: State<'_, Core>,
    instance: String,
    project: String,
    despite: bool,
) -> Result<Begun> {
    let begun = core.add_mod(&instance, &project, despite);
    core.answer_async("add_mod", begun).await
}

/// Begins to add Iris to an instance with all that it needs, and Fabric when it has no mod loader.
#[tauri::command]
async fn add_iris(core: State<'_, Core>, instance: String, despite: bool) -> Result<Begun> {
    let begun = core.add_iris(&instance, despite);
    core.answer_async("add_iris", begun).await
}

/// One instance. It reads its file. That it is gone is an answer and nothing for the log, and the core logs a file
/// that is of no use.
#[tauri::command(async)]
fn instance(core: State<'_, Core>, id: String) -> Result<Instance> {
    // Only a mistake in the launcher is an error of the outer answer.
    core.answer("instance", || Ok(core.instance(&id)))?
}

/// The instances that have a folder now. It reads the folders, so it does not run in the thread of the
/// window.
#[tauri::command(async)]
fn instances(core: State<'_, Core>) -> Result<Instances> {
    core.answer("instances", || core.instances())
}

/// The worlds of an instance. It reads the size of each of their files.
#[tauri::command]
async fn worlds(core: State<'_, Core>, instance: String) -> Result<Vec<World>> {
    core.answer_async("worlds", core.worlds(&instance)).await
}

/// Shows the player the folder of a world.
#[tauri::command(async)]
fn show_world_folder(core: State<'_, Core>, instance: String, folder: String) -> Result<()> {
    core.answer("show_world_folder", || {
        core.show_world_folder(&instance, &folder)
    })
}

/// The backups of the worlds of an instance. It opens each of them.
#[tauri::command]
async fn world_backups(core: State<'_, Core>, instance: String) -> Result<Vec<WorldBackup>> {
    core.answer_async("world_backups", core.world_backups(&instance))
        .await
}

/// Makes a backup of a world, which is a task.
#[tauri::command(async)]
fn back_up_world(core: State<'_, Core>, instance: String, folder: String) -> Result<Begun> {
    core.answer("back_up_world", || core.back_up_world(&instance, &folder))
}

/// Makes a backup of a world and deletes the world then, which is a task.
#[tauri::command(async)]
fn delete_world(core: State<'_, Core>, instance: String, folder: String) -> Result<Begun> {
    core.answer("delete_world", || core.delete_world(&instance, &folder))
}

/// Takes a world out of a backup, which is a task.
#[tauri::command(async)]
fn restore_world(
    core: State<'_, Core>,
    instance: String,
    file: String,
    to: RestoreTo,
) -> Result<Begun> {
    core.answer("restore_world", || core.restore_world(&instance, &file, to))
}

/// Puts a backup of a world into the recycle bin.
#[tauri::command(async)]
fn delete_world_backup(core: State<'_, Core>, instance: String, file: String) -> Result<()> {
    core.answer("delete_world_backup", || {
        core.delete_world_backup(&instance, &file)
    })
}

/// Shows the player the folder with the backups of an instance.
#[tauri::command(async)]
fn show_backups_folder(core: State<'_, Core>, instance: String) -> Result<()> {
    core.answer("show_backups_folder", || {
        core.show_backups_folder(&instance)
    })
}

/// The names of the worlds of every instance. It reads a file of each world.
#[tauri::command(async)]
fn world_names(core: State<'_, Core>) -> Result<Vec<WorldNames>> {
    core.answer("world_names", || core.world_names())
}

/// Makes a new instance and begins to fetch the game for it, which is a task. The first request of the
/// launcher makes the network ready, so this does not run in the thread of the window.
#[tauri::command(async)]
fn create_instance(core: State<'_, Core>, wanted: NewInstance) -> Result<Instance> {
    core.answer("create_instance", || core.create_instance(wanted))
}

/// The name of the folder that a new instance of this name would get now. It looks at the folders.
#[tauri::command(async)]
fn instance_folder(core: State<'_, Core>, name: String) -> Result<String> {
    core.answer("instance_folder", || Ok(core.instance_folder(&name)))
}

/// Plays an instance, as a task: checks what the game needs, and gets what is not there.
#[tauri::command(async)]
fn play(core: State<'_, Core>, instance: String, wish: LaunchWish) -> Result<Begun> {
    core.answer("play", || core.play(&instance, wish))
}

/// What about the mods of an instance does not fit. With `projects` it asks Modrinth what can be installed.
#[tauri::command]
async fn mod_findings(
    core: State<'_, Core>,
    instance: String,
    projects: bool,
) -> Result<Vec<ModFinding>> {
    core.answer_async("mod_findings", core.mod_findings(&instance, projects))
        .await
}

/// How the last launch of an instance got on, when there was one since the launcher was started.
#[tauri::command]
fn launch_of(core: State<'_, Core>, instance: String) -> Option<Launch> {
    core.launch_of(&instance)
}

/// The games that run now.
#[tauri::command]
fn running_games(core: State<'_, Core>) -> Vec<RunningGame> {
    core.running_games()
}

/// Ends the game of an instance, whatever it has not saved.
#[tauri::command(async)]
fn stop_game(core: State<'_, Core>, instance: String) -> Result<()> {
    core.answer("stop_game", || core.stop_game(&instance))
}

/// What the game of an instance has written, from the line with the number `after` on.
#[tauri::command(async)]
fn game_log(core: State<'_, Core>, instance: String, after: u32) -> Result<GameLog> {
    core.answer("game_log", || core.game_log(&instance, after))
}

/// Shows the player the folder where the game of an instance keeps its logs.
#[tauri::command(async)]
fn show_log_folder(core: State<'_, Core>, instance: String) -> Result<()> {
    core.answer("show_log_folder", || core.show_log_folder(&instance))
}

/// Shows the player the folder of an instance.
#[tauri::command(async)]
fn show_instance_folder(core: State<'_, Core>, instance: String) -> Result<()> {
    core.answer("show_instance_folder", || {
        core.show_instance_folder(&instance)
    })
}

/// Shows the player the folder with the log of the launcher.
#[tauri::command(async)]
fn show_launcher_log(core: State<'_, Core>) -> Result<()> {
    core.answer("show_launcher_log", || core.show_launcher_log())
}

/// Changes one setting of an instance.
#[tauri::command(async)]
fn change_instance(
    core: State<'_, Core>,
    instance: String,
    change: InstanceChange,
) -> Result<Instance> {
    core.answer("change_instance", || {
        core.change_instance(&instance, change)
    })
}

/// What a slider for the memory goes by.
#[tauri::command(async)]
fn memory(core: State<'_, Core>, of: MemoryOf) -> Result<Memory> {
    core.answer("memory", || core.memory(&of))
}

/// The further options of Java that an instance has, and what its Java gets in the end.
#[tauri::command]
async fn java_options(core: State<'_, Core>, instance: String) -> Result<JavaOptions> {
    core.answer_async("java_options", core.java_options(&instance))
        .await
}

/// What the Java of an instance says to its options.
#[tauri::command]
async fn test_java_options(core: State<'_, Core>, instance: String) -> Result<JavaTest> {
    core.answer_async("test_java_options", core.test_java_options(&instance))
        .await
}

/// Ends that test, when the player does not wait for it any more.
#[tauri::command]
async fn stop_java_test(core: State<'_, Core>) -> Result<()> {
    core.answer("stop_java_test", || {
        core.stop_java_test();
        Ok(())
    })
}

/// Checks the game files of an instance, as a task.
#[tauri::command(async)]
fn verify_instance(core: State<'_, Core>, instance: String) -> Result<Begun> {
    core.answer("verify_instance", || core.verify_instance(&instance))
}

/// Copies an instance under another name, as a task whose number is the answer.
#[tauri::command(async)]
fn duplicate_instance(
    core: State<'_, Core>,
    instance: String,
    wanted: InstanceCopy,
) -> Result<u32> {
    core.answer("duplicate_instance", || {
        core.duplicate_instance(&instance, wanted)
    })
}

/// Puts an instance into the recycle bin, which can take the system a while. `typed` is its name as the
/// player typed it, for one with worlds.
#[tauri::command(async)]
fn delete_instance(core: State<'_, Core>, instance: String, typed: String) -> Result<()> {
    core.answer("delete_instance", || {
        core.delete_instance(&instance, &typed)
    })
}

/// The long work of the launcher as it is now: what runs, what failed and what has finished.
#[tauri::command]
fn tasks(core: State<'_, Core>) -> Vec<Task> {
    core.tasks().list()
}

/// Stops a running task.
#[tauri::command]
fn cancel_task(core: State<'_, Core>, task: u32) {
    core.tasks().cancel(task);
}

/// Runs a failed task again. When that does not work, a line goes into the launcher log, which is a file.
#[tauri::command(async)]
fn retry_task(core: State<'_, Core>, task: u32) -> Result<()> {
    core.answer("retry_task", || core.tasks().retry(task))
}

/// Takes a task that has ended out of the list.
#[tauri::command]
fn dismiss_task(core: State<'_, Core>, task: u32) {
    core.tasks().dismiss(task);
}

/// Takes the finished and the cancelled tasks out of the list.
#[tauri::command]
fn clear_finished_tasks(core: State<'_, Core>) {
    core.tasks().clear_finished();
}

/// Closes the window of the launcher, whatever still runs, and with it the launcher.
struct Closer(Box<dyn Fn() + Send + Sync>);

/// Ends what still runs and closes the launcher.
#[tauri::command(async)]
fn close_launcher(core: State<'_, Core>, closer: State<'_, Closer>) {
    end_and_close(&core, &closer);
}

fn end_and_close(core: &Core, closer: &Closer) {
    // It is logged, and the window closes all the same.
    let _ = core.answer("close_launcher", || {
        core.end();
        Ok(())
    });
    (closer.0)();
}

/// The window goes out of the way of a game and comes back when that broke, as the core says.
fn make_way<R: Runtime>(app: &AppHandle<R>, window: WindowForAGame) {
    match window {
        WindowForAGame::Stays => {}
        WindowForAGame::GoesDown => {
            for window in app.webview_windows().values() {
                let _ = window.minimize();
            }
        }
        WindowForAGame::ComesBack => {
            for window in app.webview_windows().values() {
                let _ = window.unminimize();
            }
        }
        WindowForAGame::Closes => {
            let app = app.clone();
            // The task that started the game is not quite done, and the closing waits for it.
            thread::spawn(move || close_launcher(app.state(), app.state()));
        }
    }
}

/// While a task runs, the launcher does not close at once: the UI asks the player first.
fn ask_before_closing<R: Runtime>(window: &Window<R>, event: &WindowEvent) {
    let WindowEvent::CloseRequested { api, .. } = event else {
        return;
    };
    let Some(core) = window.try_state::<Core>() else {
        return;
    };
    if core.asks_before_the_end() {
        api.prevent_close();
        // It can be closed from the taskbar, and nobody sees a question in a window that is down there.
        let _ = window.unminimize();
    } else if core.is_testing_java() {
        // It ends first. That can take a moment, and nothing waits on the thread of the window.
        api.prevent_close();
        let app = window.app_handle().clone();
        thread::spawn(move || close_launcher(app.state(), app.state()));
    }
}

fn definition<R: Runtime>() -> tauri_specta::Builder<R> {
    tauri_specta::Builder::new()
        .commands(collect_commands![
            app_info,
            open_page,
            report_problem,
            diagnostics,
            settings,
            change_setting,
            data_folder,
            sign_in_state,
            start_sign_in,
            start_sign_in_with_code,
            open_sign_in_page,
            cancel_sign_in,
            sign_out,
            refresh_profile,
            player_id,
            game_versions,
            fabric_versions,
            add_fabric,
            loader_too_old,
            find_mods,
            mod_names,
            presets,
            create_preset,
            duplicate_preset,
            change_preset,
            delete_preset,
            add_to_preset,
            mods_for_preset,
            save_as_preset,
            preset_games,
            plan_preset,
            plan_new_instance,
            apply_preset,
            show_presets_folder,
            mods_there,
            icons,
            fetch_icons,
            instance_mods,
            mod_findings,
            mod_updates,
            open_mod_page,
            show_mods_folder,
            instance_packs,
            find_packs,
            packs_there,
            pack_updates,
            install_pack,
            update_packs,
            choose_packs,
            add_dropped_packs,
            packs_of_another,
            copy_packs,
            change_pack,
            move_pack,
            show_packs_folder,
            change_mods,
            mod_removal,
            update_mods,
            undo_update,
            mod_versions,
            version_doubts,
            stop_version_doubts,
            choose_version,
            let_mod_update,
            plan_mod,
            add_mod,
            has_iris,
            plan_iris,
            add_iris,
            instance,
            instances,
            world_names,
            worlds,
            show_world_folder,
            world_backups,
            back_up_world,
            delete_world,
            restore_world,
            delete_world_backup,
            show_backups_folder,
            create_instance,
            play,
            launch_of,
            running_games,
            stop_game,
            game_log,
            show_log_folder,
            show_instance_folder,
            show_launcher_log,
            change_instance,
            memory,
            java_options,
            test_java_options,
            stop_java_test,
            verify_instance,
            duplicate_instance,
            delete_instance,
            instance_folder,
            tasks,
            cancel_task,
            retry_task,
            dismiss_task,
            clear_finished_tasks,
            close_launcher
        ])
        .events(collect_events![CoreEvent])
        // What both sides go by is written down in the core alone.
        .constant("FOUND_ON_A_PAGE", FOUND_ON_A_PAGE)
        .constant("IRIS", iris::PROJECT)
        .constant("LONGEST_INSTANCE_NAME", LONGEST_NAME)
        .constant("MODRINTH_HOLDS", MODRINTH_HOLDS)
        .constant("USUAL_BACKUPS", USUAL_BACKUPS)
        .error_handling(ErrorHandlingMode::Result)
        .typed_error_impl(TYPED_ERROR)
        // Every type of the core looks the same in both directions, so one TypeScript type each is enough.
        .disable_serde_phases()
        // For byte counts and the like. JavaScript is exact up to 9 petabytes.
        .dangerously_cast_bigints_to_number()
}

/// Adds the commands and the core to the app. It uses the one setup hook that Tauri has, so anything
/// else that has to happen at the start goes in here too. `chooser` asks for files in place of the dialog of the system.
pub fn connect<R: Runtime>(
    app: tauri::Builder<R>,
    data: DataFolder,
    outside: Outside,
    chooser: Option<Chooser>,
) -> tauri::Builder<R> {
    let definition = definition();
    app.invoke_handler(definition.invoke_handler())
        .on_window_event(ask_before_closing)
        .on_window_event(hear_drags)
        .setup(move |app| {
            definition.mount_events(app)?;
            let handle = app.handle().clone();
            let core = Core::with_outside(data, outside, move |event| {
                match &event {
                    // No screen shows the log of the launcher. It is in its file.
                    Event::Log(_) => return,
                    Event::Window(window) => make_way(&handle, *window),
                    _ => {}
                }
                // This fails only while the app ends, when nobody listens any more.
                let _ = CoreEvent(event).emit(&handle);
            });
            let look = core.is_to_look_for_games();
            app.manage(core);
            let handle = app.handle().clone();
            app.manage(Files::new(chooser.unwrap_or_else(|| {
                Box::new(move |question| {
                    let window = handle.webview_windows().into_values().next();
                    system::choose_files(window.as_ref(), question)
                })
            })));
            let handle = app.handle().clone();
            // This is the thread of the window, and it draws nothing before the hook has ended.
            thread::spawn(move || {
                let core = handle.state::<Core>();
                // It is logged, and an instance whose game is not found says so at the next Play.
                let _ = core.answer("find_running_games", || core.find_running_games());
                drop(look);
                // Without a new session the player is told so, and the app starts all the same.
                let _ = core.answer("renew_sign_in", || core.renew_sign_in());
            });
            let handle = app.handle().clone();
            app.manage(Closer(Box::new(move || {
                for window in handle.webview_windows().values() {
                    let _ = window.destroy();
                }
            })));
            Ok(())
        })
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::sync::mpsc;
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    use mc_launcher_core::busy::{ForInstance, InstanceWork};
    use mc_launcher_core::error::{Error, ErrorCode};
    use mc_launcher_core::event::LogLevel;
    use mc_launcher_core::task::TaskState;
    use mc_launcher_core::text::Text;
    use serde_json::{Value, json};
    use tauri::ipc::{CallbackFn, InvokeBody};
    use tauri::test::{INVOKE_KEY, MockRuntime, mock_builder, mock_context, noop_assets};
    use tauri::webview::InvokeRequest;
    use tauri::{Listener, WebviewWindow, WebviewWindowBuilder};
    use tempfile::TempDir;

    use super::*;

    /// The app with a window that is not drawn, and every event that reaches the UI.
    fn window() -> (WebviewWindow<MockRuntime>, mpsc::Receiver<Value>, TempDir) {
        window_with(Outside::default())
    }

    fn window_with(
        outside: Outside,
    ) -> (WebviewWindow<MockRuntime>, mpsc::Receiver<Value>, TempDir) {
        let folder = tempfile::tempdir().expect("there is a temporary folder");
        let (window, events) = open(outside, folder.path());
        (window, events, folder)
    }

    /// The app with this data folder.
    fn open(
        outside: Outside,
        folder: &Path,
    ) -> (WebviewWindow<MockRuntime>, mpsc::Receiver<Value>) {
        let data = DataFolder::open(folder).expect("the data folder opens");
        let chooser = crate::outside::chooser_of_a_test(folder.to_owned());
        let mut app = connect(mock_builder(), data, outside, Some(chooser))
            .build(mock_context(noop_assets()))
            .expect("the app builds");
        // The setup runs with the first turn of the event loop.
        #[allow(deprecated)]
        app.run_iteration(|_, _| {});
        let window = WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .expect("the window builds");
        let (sender, events) = mpsc::channel();
        window.listen_any("core-event", move |event| {
            let _ = sender.send(serde_json::from_str(event.payload()).expect("events are JSON"));
        });
        (window, events)
    }

    /// Windows keeps the launcher from a file for a while, as when a virus scanner has it. A start that waited for
    /// that on the thread of the window would have given up before the window is there.
    #[cfg(windows)]
    #[test]
    fn the_window_does_not_wait_until_the_instances_are_read() {
        use std::os::windows::fs::OpenOptionsExt;
        let folder = tempfile::tempdir().expect("there is a temporary folder");
        let first = folder.path().join("instances/first");
        fs::create_dir_all(&first).unwrap();
        fs::write(first.join("instance.json"), "{").unwrap();
        let raw = first.join("java-crash.raw");
        fs::write(&raw, "Java has crashed").unwrap();
        let held = fs::File::options().read(true).share_mode(0).open(&raw);

        let (_window, _events) = open(Outside::default(), folder.path());
        drop(held);

        let began = Instant::now();
        while raw.exists() {
            assert!(
                began.elapsed() < Duration::from_secs(20),
                "nobody saw to it"
            );
            thread::sleep(Duration::from_millis(5));
        }
        let kept = fs::read_to_string(first.join("java-crash.log")).unwrap();
        assert_eq!(kept, "Java has crashed");
    }

    /// A game of an earlier launcher may still run in the same worlds. Until that is known nothing begins, however long
    /// the start takes. Here it waits for a file that somebody else has.
    #[cfg(windows)]
    #[test]
    fn what_a_player_begins_at_the_start_waits_until_the_games_are_known() {
        use std::os::windows::fs::OpenOptionsExt;
        use std::sync::atomic::{AtomicBool, Ordering};
        let folder = tempfile::tempdir().expect("there is a temporary folder");
        let first = folder.path().join("instances/first");
        fs::create_dir_all(&first).unwrap();
        fs::write(first.join("instance.json"), "{").unwrap();
        let raw = first.join("java-crash.raw");
        fs::write(&raw, "Java has crashed").unwrap();
        let held = fs::File::options().read(true).share_mode(0).open(&raw);
        let is_free = AtomicBool::new(false);
        let (window, _events) = open(Outside::default(), folder.path());

        thread::scope(|threads| {
            threads.spawn(|| {
                thread::sleep(Duration::from_millis(300));
                is_free.store(true, Ordering::SeqCst);
                drop(held);
            });
            let arguments = json!({ "instance": "first", "typed": "" });
            let _ = call(&window, "delete_instance", arguments);
            assert!(is_free.load(Ordering::SeqCst), "it did not wait");
        });
    }

    /// Calls a command the way the web view does.
    fn call(
        window: &WebviewWindow<MockRuntime>,
        command: &str,
        arguments: Value,
    ) -> std::result::Result<Value, Value> {
        let url = if cfg!(windows) {
            "http://tauri.localhost"
        } else {
            "tauri://localhost"
        };
        tauri::test::get_ipc_response(
            window,
            InvokeRequest {
                cmd: command.into(),
                callback: CallbackFn(0),
                error: CallbackFn(1),
                url: url.parse().expect("the address is valid"),
                body: InvokeBody::Json(arguments),
                headers: Default::default(),
                invoke_key: INVOKE_KEY.into(),
            },
        )
        .map(|body| body.deserialize().expect("answers are JSON"))
    }

    #[test]
    fn a_command_gives_the_ui_a_typed_result() {
        let (window, _events, _folder) = window();

        assert_eq!(
            call(&window, "app_info", json!({})),
            Ok(
                json!({ "name": "MC Launcher", "version": env!("CARGO_PKG_VERSION"), "released": null })
            )
        );
    }

    #[test]
    fn a_command_that_fails_gives_the_ui_a_typed_error_and_the_log_its_detail() {
        let (window, events, folder) = window();

        let answer = call(&window, "report_problem", json!({ "text": " " }));

        assert_eq!(
            answer,
            Err(json!({ "code": "invalidInput", "message": "There is nothing to report." }))
        );
        let log = fs::read_to_string(folder.path().join("logs/launcher.log")).unwrap();
        let line = log.lines().last().expect("the error is logged");
        assert!(line.contains("report_problem: InvalidInput"), "{line}");
        assert!(line.contains("without a text"), "{line}");
        // The page gets nothing of the log.
        assert_eq!(events.try_iter().count(), 0);
    }

    /// Tauri gives the page no answer when a command panics, and the page would wait for ever.
    #[test]
    fn a_command_with_a_mistake_answers_that_it_is_broken_and_the_launcher_goes_on() {
        let outside = Outside {
            recycle: Box::new(|_| panic!("token=abc")),
            ..Outside::default()
        };
        let (window, _events, folder) = window_with(outside);
        let first = folder.path().join("instances/first");
        fs::create_dir_all(&first).unwrap();
        let content = r#"{ "schema": 1, "name": "First", "game": { "version": "26.4.1", "type": "release" } }"#;
        fs::write(first.join("instance.json"), content).unwrap();

        let arguments = json!({ "instance": "first", "typed": "" });
        let broken = call(&window, "delete_instance", arguments).unwrap_err();

        assert_eq!(broken["code"], "internal");
        assert!(!broken.to_string().contains("token"), "{broken}");
        let log = fs::read_to_string(folder.path().join("logs/launcher.log")).unwrap();
        assert!(log.contains("delete_instance: Internal"), "{log}");
        assert!(!log.contains("token"), "{log}");
        // What the command held does not keep the next one out.
        let change = json!({ "instance": "first", "change": { "type": "name", "data": "Second" } });
        let changed = call(&window, "change_instance", change).unwrap();
        assert_eq!(changed["name"], "Second");
    }

    /// A command that is not among these does its work in `Core::answer` or `Core::answer_async`, where a mistake in
    /// the launcher becomes an answer.
    #[test]
    fn every_command_but_those_that_only_look_into_the_memory_answers_also_after_a_mistake() {
        // The last one does it in a function that the closing by the window calls as well.
        const WITHOUT: [&str; 9] = [
            "app_info",
            "data_folder",
            "launch_of",
            "running_games",
            "tasks",
            "cancel_task",
            "dismiss_task",
            "clear_finished_tasks",
            "close_launcher",
        ];
        let (commands, _) = include_str!("bridge.rs").split_once("mod tests {").unwrap();
        let mut commands = commands.split("\n#[tauri::command");
        commands.next();
        let without: Vec<&str> = commands
            .map(|command| command.split("\n}\n").next().unwrap())
            .filter(|command| !command.contains("core.answer"))
            .map(|command| {
                let (_, name) = command.split_once("fn ").unwrap();
                name.split('(').next().unwrap()
            })
            .collect();

        assert_eq!(without, WITHOUT);
    }

    #[test]
    fn the_ui_gets_the_diagnostics_as_one_text() {
        let (window, _events, _folder) = window();
        window.state::<Core>().log(LogLevel::Error, "it broke");

        let answer = call(&window, "diagnostics", json!({})).expect("there is an answer");

        let text = answer.as_str().expect("it is a text");
        assert!(text.starts_with("MC Launcher "), "{text}");
        assert!(text.ends_with("Z it broke\n"), "{text}");
    }

    #[test]
    fn the_ui_reads_and_changes_the_settings() {
        let (window, _events, folder) = window();
        let settings = |value: &str| {
            let settings = json!({ "whenGameStarts": value, "gameWindow": "maximised", "java": {},
                "layout": "cards", "searchWorldNames": true, "keptBackups": 5, "collapsedSidebar": false });
            Ok(json!({ "settings": settings, "problem": null }))
        };
        assert_eq!(call(&window, "settings", json!({})), settings("keepOpen"));

        let change = |value: &str| {
            let change = json!({ "type": "whenGameStarts", "data": value });
            call(&window, "change_setting", json!({ "change": change }))
        };
        assert_eq!(change("minimise"), Ok(Value::Null));
        assert!(change("explode").is_err());

        assert_eq!(call(&window, "settings", json!({})), settings("minimise"));
        assert_eq!(
            call(&window, "data_folder", json!({})),
            Ok(json!(folder.path().display().to_string()))
        );
    }

    #[test]
    fn the_events_reach_the_ui_and_the_lines_of_the_log_do_not() {
        let (window, events, _folder) = window();
        let core = window.state::<Core>();

        let task = Task {
            id: 7,
            title: Text::unlisted("Getting the game"),
            instance: Some(ForInstance {
                id: "survival".to_owned(),
                work: InstanceWork::Verify,
                project: None,
            }),
            state: TaskState::Running,
            stage: Text::unlisted("Downloading"),
            part: Some(InstanceWork::BackUpWorld),
            percent: Some(50),
            done_bytes: Some(5_000_000_000),
            total_bytes: None,
            ended: None,
            ending: None,
            made: None,
        };
        core.send(Event::Task(task.clone()));
        core.send(Event::Task(Task {
            state: TaskState::Failed(Error::new(
                ErrorCode::InvalidInput,
                Text::unlisted("No."),
                "for the log",
            )),
            ended: Some(1_798_200_000),
            ending: Some(3),
            ..task
        }));
        core.send(Event::TasksGone(vec![7, 8]));
        core.log(LogLevel::Info, "hello");
        core.send(Event::CloseAsked);

        let running = json!({
            "id": 7, "title": "Getting the game", "part": "backUpWorld",
            "instance": { "id": "survival", "work": "verify" }, "state": { "type": "running" },
            "stage": "Downloading", "percent": 50, "doneBytes": 5_000_000_000_u64,
            "totalBytes": null, "ended": null, "ending": null, "made": null });
        let mut failed = running.clone();
        failed["state"] = json!({
            "type": "failed", "error": { "code": "invalidInput", "message": "No." } });
        failed["ended"] = json!(1_798_200_000);
        failed["ending"] = json!(3);
        assert_eq!(
            events.try_iter().collect::<Vec<_>>(),
            [
                json!({ "type": "task", "data": running }),
                json!({ "type": "task", "data": failed }),
                json!({ "type": "tasksGone", "data": [7, 8] }),
                json!({ "type": "closeAsked" }),
            ]
        );
    }

    #[test]
    fn the_ui_gets_the_versions_of_the_game_also_without_a_network() {
        let mut outside = Outside::default();
        outside.net.http_to_this_computer = true;
        // Nobody answers there.
        outside.meta.versions = "http://127.0.0.1:9/versions".into();
        let (window, _events, folder) = window_with(outside);
        let ask = || call(&window, "game_versions", json!({}));
        assert_eq!(ask().expect_err("there is no list yet")["code"], "network");

        let kept = json!({ "schema": 1, "etag": null, "updated": 1_798_200_000, "latest": "26.4.1",
            "versions": [{ "id": "26.4.1", "kind": "release", "released": 1_797_518_200,
                "url": "https://piston-meta.mojang.com/a.json", "sha1": "2e78" }] });
        fs::write(folder.path().join("cache/versions.json"), kept.to_string()).unwrap();

        let mut list = ask().expect("there is a list");
        let problem = list["problem"].take();
        assert_eq!(problem["code"], "network");
        let versions = json!([{ "id": "26.4.1", "kind": "release", "released": 1_797_518_200 }]);
        assert_eq!(
            list,
            json!({ "latest": "26.4.1", "versions": versions, "updated": 1_798_200_000, "problem": null })
        );
    }

    #[test]
    fn what_fabric_has_for_a_version_reaches_the_ui() {
        let mut outside = Outside::default();
        outside.net.first_pause = Duration::from_millis(1);
        outside.net.http_to_this_computer = true;
        // Nobody answers there.
        outside.meta.fabric = "http://127.0.0.1:9/fabric".into();
        let (window, _events, folder) = window_with(outside);
        let ask = |game| call(&window, "fabric_versions", json!({ "game": game }));
        assert_eq!(ask("26.4.1").expect_err("no list")["code"], "network");

        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let kept = |list: &str, content: serde_json::Value| {
            let mut file = json!({ "schema": 1, "updated": now.as_secs() });
            file[list] = content;
            let path = folder.path().join(format!("cache/fabric-{list}.json"));
            fs::write(path, file.to_string()).unwrap();
        };
        let all = json!([{ "version": "0.20.1", "stable": true }]);
        kept("games", json!(["26.4.1"]));
        kept("loaders", all.clone());

        let support = json!({ "type": "supported", "data": { "usual": "0.20.1", "all": all } });
        let found = ask("26.4.1").expect("there are lists");
        assert_eq!(found, json!({ "support": support, "problem": null }));
        let found = ask("1.8.9").expect("there are lists");
        let support = json!({ "type": "notSupported" });
        assert_eq!(found, json!({ "support": support, "problem": null }));

        // One press makes an instance one of Fabric, with the recommended loader.
        for (id, version) in [("plain", "26.4.1"), ("old", "1.8.9")] {
            let game = json!({ "version": version, "type": "release" });
            let instance = folder.path().join("instances").join(id);
            fs::create_dir_all(&instance).unwrap();
            let kept = json!({ "schema": 1, "name": id, "game": game }).to_string();
            fs::write(instance.join("instance.json"), kept).unwrap();
        }
        let add = |id| call(&window, "add_fabric", json!({ "instance": id }));
        let loader = json!({ "kind": "fabric", "version": "0.20.1" });
        assert_eq!(add("plain").unwrap()["loader"], loader);
        let refused = add("old").unwrap_err();
        assert_eq!(refused["code"], "invalidInput");
        assert_eq!(refused["message"], "Fabric does not support 1.8.9.");
        // One that has a loader keeps it.
        let own = json!({ "kind": "fabric", "version": "0.19.3" });
        let change = json!({ "instance": "plain", "change": { "type": "loader", "data": own } });
        call(&window, "change_instance", change).unwrap();
        assert_eq!(add("plain").unwrap()["loader"], own);
    }

    #[test]
    fn the_mods_for_an_instance_reach_the_ui() {
        let server = mc_launcher_test_server::Server::start();
        let mut outside = Outside::default();
        outside.net.http_to_this_computer = true;
        outside.content.modrinth = server.url("/v2");
        outside.content.hosts = vec!["127.0.0.1".into()];
        let hit = json!({ "project_id": "AANobbMI", "slug": "sodium", "title": "Sodium",
            "description": "Frame rates.", "downloads": 9, "categories": ["fabric", "game-mechanics"],
            "icon_url": server.url("/icon.gif") });
        let icon = b"GIF89a\x01\0\x01\0\0\0\0,\0\0\0\0\x01\0\x01\0\0";
        let icon = mc_launcher_test_server::Answer::status(200).body(*icon);
        server.serve("/icon.gif", [icon]);
        let hashes = json!({ "sha1": "0".repeat(40), "sha512": "0".repeat(128) });
        let file = json!({ "url": server.url("/a.jar"), "filename": "a.jar", "size": 1, "hashes": hashes });
        let build = json!([{ "id": "b1", "project_id": "AANobbMI", "version_number": "1",
            "version_type": "beta", "date_published": "2026-12-01T00:00:00Z", "game_versions": [],
            "files": [file] }]);
        let page = json!({ "hits": [hit], "total_hits": 21 });
        for (path, answer) in [
            ("/v2/search", page),
            ("/v2/project/AANobbMI/version", build),
        ] {
            let answer = mc_launcher_test_server::Answer::status(200).body(answer.to_string());
            server.serve(path, [answer]);
        }
        let (window, _events, folder) = window_with(outside);
        let loader = json!({ "kind": "fabric", "version": "0.20.1" });
        for (id, loader) in [("modded", loader), ("plain", json!(null))] {
            let game = json!({ "version": "26.4.1", "type": "release" });
            let kept = json!({ "schema": 1, "name": id, "game": game, "loader": loader });
            let instance = folder.path().join("instances").join(id);
            fs::create_dir_all(&instance).unwrap();
            fs::write(instance.join("instance.json"), kept.to_string()).unwrap();
        }
        let ask = |id: &str, unfinished: bool| {
            let wanted = json!({ "words": "", "categories": ["game-mechanics"], "order": "relevance",
                "page": 0, "unfinished": unfinished, "without": ["P7dR8mSH"] });
            call(
                &window,
                "find_mods",
                json!({ "instance": id, "wanted": wanted }),
            )
        };

        let one = json!({ "id": "AANobbMI", "name": "Sodium", "summary": "Frame rates.",
            "downloads": 9, "categories": ["game-mechanics"], "stage": "beta" });
        let all = json!({ "mods": [one], "total": 21, "leftOut": 0, "there": 0 });
        assert_eq!(ask("modded", true).unwrap(), all);
        let finished = json!({ "mods": [], "total": 21, "leftOut": 1, "there": 0 });
        assert_eq!(ask("modded", false).unwrap(), finished);
        for id in ["plain", "nobody"] {
            assert_eq!(ask(id, false).unwrap_err()["code"], "invalidInput", "{id}");
        }

        // The icon of its project, before it was fetched and after that.
        let kept = || {
            let project = json!({ "type": "project", "data": "AANobbMI" });
            let file = json!({ "type": "file", "data": { "instance": "modded", "file": "a.jar" } });
            call(&window, "icons", json!({ "of": [project, file] })).unwrap()
        };
        let none = json!({ "picture": null, "isFresh": true });
        assert_eq!(kept(), json!([{ "picture": null, "isFresh": false }, none]));
        let projects = json!({ "projects": ["AANobbMI"] });
        let picture = "data:image/gif;base64,R0lGODlhAQABAAAAACwAAAAAAQABAAA=";
        assert_eq!(
            call(&window, "fetch_icons", projects).unwrap(),
            json!([picture])
        );
        assert_eq!(
            kept(),
            json!([{ "picture": picture, "isFresh": true }, none])
        );
    }

    /// The end of the task that a command has begun.
    fn end_of(window: &WebviewWindow<MockRuntime>, begun: &Value) -> Value {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let tasks = call(window, "tasks", json!({})).unwrap();
            let mut tasks = tasks.as_array().unwrap().iter();
            let task = tasks.find(|task| task["id"] == begun["data"]).unwrap();
            if task["state"]["type"] != "running" {
                return task.clone();
            }
            assert!(Instant::now() < deadline, "{task} goes on");
            thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn packs_are_found_installed_and_updated() {
        use mc_launcher_test_server::{Answer, Server};

        let server = Server::start();
        let mut outside = Outside::default();
        outside.net.http_to_this_computer = true;
        outside.content.modrinth = server.url("/v2");
        outside.content.hosts = vec!["127.0.0.1".into()];
        let pack = include_bytes!("../tests/pack.zip");
        // `sha1sum pack.zip` and `sha512sum pack.zip`
        let sha1 = "a524568da07a097b58e5e50eab69147ce08643e2";
        let sha512 = concat!(
            "436a2e4e15e0c96fcd3485ff57fc0c2f77c7b8a164ae23e2e724e18dad0ae4e0",
            "db5b3bd87fdc7d37957350b5e724ddbccecfd6245764b5ac285d33cb5a4b0a25"
        );
        let project = json!({ "project_id": "50dA9Sha", "slug": "fancy", "title": "Fancy", "downloads": 9,
            "description": "Shiny blocks.", "categories": ["minecraft", "16x"], "game_versions": [],
            "updated": "2026-12-01T00:00:00Z" });
        let file = json!({ "url": server.url("/fancy.zip"), "filename": "Fancy.zip", "size": pack.len(),
            "hashes": { "sha1": sha1, "sha512": sha512 } });
        let build = json!({ "id": "b1", "project_id": "50dA9Sha", "version_number": "1.2",
            "version_type": "release", "date_published": "2026-12-01T00:00:00Z",
            "game_versions": ["1.8.9"], "files": [file] });
        for (path, answer) in [
            ("/v2/search", json!({ "hits": [project], "total_hits": 1 })),
            ("/v2/project/50dA9Sha", project),
            ("/v2/project/50dA9Sha/version", json!([build])),
            ("/v2/version_files", json!({ sha512: build })),
            ("/v2/version_files/update", json!({ sha512: build })),
        ] {
            server.serve(path, [Answer::status(200).body(answer.to_string())]);
        }
        server.serve("/fancy.zip", [Answer::status(200).body(pack.to_vec())]);
        let (window, _events, folder) = window_with(outside);
        let instance = folder.path().join("instances/pvp");
        fs::create_dir_all(&instance).unwrap();
        let kept = json!({ "schema": 1, "name": "PvP", "game": { "version": "1.8.9", "type": "release" } });
        fs::write(instance.join("instance.json"), kept.to_string()).unwrap();
        let ask = |command: &str, more: Value| {
            let mut args = json!({ "instance": "pvp", "kind": "resource" });
            args.as_object_mut()
                .unwrap()
                .extend(more.as_object().unwrap().clone());
            call(&window, command, args).unwrap()
        };

        let wanted = json!({ "words": "", "categories": [["realistic"], ["16x", "512x+"]],
            "order": "relevance", "page": 0, "older": true, "without": [] });
        let one = json!({ "id": "50dA9Sha", "name": "Fancy", "summary": "Shiny blocks.",
            "categories": ["16x"], "stage": "release", "size": pack.len(), "newestFor": null,
            "isTooOld": false });
        let all = json!({ "packs": [one], "total": 1, "there": 0, "older": 0 });
        assert_eq!(ask("find_packs", json!({ "wanted": wanted })), all);
        assert_eq!(ask("packs_there", json!({})), json!([]));
        let begun = ask("install_pack", json!({ "project": "50dA9Sha" }));
        assert_eq!(end_of(&window, &begun)["stage"], "Added: Fancy");
        assert_eq!(ask("packs_there", json!({})), json!(["50dA9Sha"]));
        let pack = &ask("instance_packs", json!({}))[0];
        assert_eq!(
            (&pack["project"], &pack["version"], &pack["stage"]),
            (&json!("50dA9Sha"), &json!("1.2"), &json!("release"))
        );
        assert_eq!(pack["shownFile"], "Fancy.zip");
        let updates =
            json!({ "newer": [], "known": ["Fancy.zip"], "unknown": [], "joined": false });
        assert_eq!(ask("pack_updates", json!({ "anew": true })), updates);
        let begun = ask("update_packs", json!({ "project": null }));
        let task = end_of(&window, &begun);
        assert_eq!(task["instance"]["work"], "updatePacks");
        assert_eq!(task["stage"], "Every resource pack is up to date");

        // The same for the other kind, which has a folder of its own.
        let shaders = json!({ "kind": "shader" });
        assert_eq!(ask("packs_there", shaders.clone()), json!([]));
        let begun = ask("update_packs", json!({ "kind": "shader", "project": null }));
        let task = end_of(&window, &begun);
        assert_eq!(task["instance"]["work"], "updateShaders");
        assert_eq!(task["stage"], "Every shader pack is up to date");
    }

    #[test]
    fn packs_that_the_player_chooses_or_drops_go_into_the_instance() {
        use tauri::{DragDropEvent, PhysicalPosition};

        let (window, events, folder) = window();
        let instance = folder.path().join("instances/pvp");
        fs::create_dir_all(&instance).unwrap();
        let kept = json!({ "schema": 1, "name": "PvP", "game": { "version": "1.8.9", "type": "release" } });
        fs::write(instance.join("instance.json"), kept.to_string()).unwrap();
        // The archive of the tests of the core, with nothing but `pack.mcmeta` in it.
        let pack = folder.path().join("Fancy.zip");
        fs::write(&pack, include_bytes!("../tests/pack.zip")).unwrap();
        let other = folder.path().join("other.zip");
        fs::write(&other, "no archive").unwrap();
        let of_kind = |command: &str, kind: &str| {
            let args = json!({ "instance": "pvp", "kind": kind });
            call(&window, command, args).unwrap()
        };
        let ask = |command: &str| of_kind(command, "resource");

        // The player closes the dialog without a file.
        let nothing = json!({ "begun": null, "refused": [] });
        assert_eq!(ask("choose_packs"), nothing);
        assert_eq!(ask("add_dropped_packs"), nothing);

        let chosen = format!("{}\n{}\n", pack.display(), other.display());
        fs::write(folder.path().join("chosen.txt"), chosen).unwrap();
        let answer = ask("choose_packs");
        assert_eq!(
            answer["refused"],
            json!([{ "name": "other.zip", "why": "damaged" }])
        );
        assert_eq!(end_of(&window, &answer["begun"])["stage"], "Added: Fancy");
        assert_eq!(of_kind("instance_packs", "shader"), json!([]));
        assert_eq!(
            of_kind("choose_packs", "shader")["refused"][0],
            json!({ "name": "Fancy.zip", "why": "noPack" })
        );
        let packs = ask("instance_packs");
        assert_eq!(packs[0]["name"], "Fancy");
        assert_eq!(packs[0]["description"], "A pack for tests");
        assert_eq!(packs[0]["formats"], json!({ "from": "15", "to": "15" }));

        // Another instance gets it from this one.
        let copy = folder.path().join("instances/copy");
        fs::create_dir_all(&copy).unwrap();
        fs::write(copy.join("instance.json"), kept.to_string()).unwrap();
        let mut args = json!({ "instance": "copy", "kind": "resource", "from": "pvp" });
        let found = call(&window, "packs_of_another", args.clone()).unwrap();
        assert_eq!(found["packs"][0]["otherVersion"]["age"], "newer");
        assert_eq!(found["there"], json!([]));
        args["files"] = json!(["Fancy.zip"]);
        let answer = call(&window, "copy_packs", args).unwrap();
        assert_eq!(end_of(&window, &answer["begun"])["stage"], "Added: Fancy");
        assert!(copy.join(".minecraft/resourcepacks/Fancy.zip").is_file());
        let mut args = json!({ "instance": "copy", "kind": "resource", "from": "pvp" });
        let found = call(&window, "packs_of_another", args.take()).unwrap();
        assert_eq!(found["there"], json!(["Fancy.zip"]));

        let app = window.app_handle();
        let position = PhysicalPosition::default();
        let paths = vec![pack];
        let none = Vec::new();
        let _ = events.try_iter().count();
        crate::files::dragged(
            app,
            &DragDropEvent::Enter {
                paths: none,
                position,
            },
        );
        let enter = |paths| DragDropEvent::Enter { paths, position };
        crate::files::dragged(app, &enter(paths.clone()));
        crate::files::dragged(app, &DragDropEvent::Leave);
        crate::files::dragged(
            app,
            &DragDropEvent::Drop {
                paths: paths.clone(),
                position,
            },
        );
        let drags = events.try_iter().filter(|event| event["type"] == "drag");
        let drags: Vec<_> = drags.map(|event| event["data"].clone()).collect();
        assert_eq!(drags, ["over", "gone", "dropped"]);

        let answer = ask("add_dropped_packs");
        let task = end_of(&window, &answer["begun"]);
        assert_eq!(task["stage"], "In this instance already: Fancy");
        // They are for one screen, once, and a new drag forgets them.
        assert_eq!(ask("add_dropped_packs"), nothing);
        crate::files::dragged(
            app,
            &DragDropEvent::Drop {
                paths: paths.clone(),
                position,
            },
        );
        crate::files::dragged(app, &enter(paths));
        assert_eq!(ask("add_dropped_packs"), nothing);
    }

    #[test]
    fn a_page_about_the_launcher_opens_in_the_browser() {
        let opened = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen = std::sync::Arc::clone(&opened);
        let outside = Outside {
            browser: Box::new(move |address| {
                seen.lock().unwrap().push(address.to_owned());
                Ok(())
            }),
            ..Outside::default()
        };
        let (window, _events, _folder) = window_with(outside);

        for page in ["website", "issues", "privacy"] {
            assert_eq!(
                call(&window, "open_page", json!({ "page": page })),
                Ok(Value::Null)
            );
        }
        // The window cannot name an address of its own.
        assert!(call(&window, "open_page", json!({ "page": "https://a.example" })).is_err());
        // A core with no browser says that nothing opened.
        let (none, _events, _folder) = window_with(Outside::default());
        let refused = call(&none, "open_page", json!({ "page": "website" }));
        assert_eq!(
            refused.expect_err("there is no browser")["code"],
            "unavailable"
        );

        let home = "https://github.com/Namhto/mc-launcher";
        let privacy = format!("{home}#sign-in-game-files-and-privacy");
        assert_eq!(
            *opened.lock().unwrap(),
            [home, &format!("{home}/issues"), &privacy]
        );
    }

    #[test]
    fn the_ui_gets_the_instances() {
        let (window, _events, folder) = window();
        let one = folder.path().join("instances/survival");
        std::fs::create_dir(&one).unwrap();
        let content = r#"{ "schema": 1, "name": "Survival", "game": { "version": "26.4.1", "type": "release" } }"#;
        std::fs::write(one.join("instance.json"), content).unwrap();

        let instances = call(&window, "instances", json!({})).expect("there is a list");

        assert_eq!(
            instances,
            json!({ "all": [{ "id": "survival", "name": "Survival",
                "game": { "version": "26.4.1", "type": "release" }, "loader": null, "worlds": 0,
                "mods": 0, "resourcePacks": 0, "shaderPacks": 0, "packInGame": false, "lastPlayed": null, "window": null, "java": {}, "installed": false, "colour": "green", "presets": [], "modpack": false }], "unusable": [] })
        );
        let world = one.join(".minecraft/saves/Oakridge");
        std::fs::create_dir_all(&world).unwrap();
        std::fs::write(world.join("level.dat"), "").unwrap();
        assert_eq!(
            call(&window, "world_names", json!({})).unwrap(),
            json!([{ "instance": "survival", "names": ["Oakridge"] }])
        );
        let change =
            json!({ "instance": "survival", "change": { "type": "window", "data": "fullScreen" } });
        let changed = call(&window, "change_instance", change).unwrap();
        assert_eq!(changed["window"], "fullScreen");
        let loader = json!({ "kind": "fabric", "version": "0.19.3" });
        let change =
            json!({ "instance": "survival", "change": { "type": "loader", "data": loader } });
        assert_eq!(
            call(&window, "change_instance", change).unwrap()["loader"],
            loader
        );
        let change =
            json!({ "instance": "survival", "change": { "type": "loader", "data": null } });
        let changed = call(&window, "change_instance", change).unwrap();
        assert_eq!(changed["loader"], json!(null));
        let asked = json!({ "instance": "survival", "loader": "0.19.3" });
        assert_eq!(call(&window, "loader_too_old", asked).unwrap(), json!(null));
        let own = json!({ "instance": "survival", "projects": false });
        assert_eq!(call(&window, "mod_findings", own).unwrap(), json!([]));
        let gone = call(&window, "verify_instance", json!({ "instance": "pvp" })).unwrap_err();
        assert_eq!(gone["code"], "invalidInput");
        let play = json!({ "instance": "survival", "wish": { "despiteMods": false, "withoutOptions": false, "withoutBackup": false } });
        let refused = call(&window, "play", play).unwrap_err();
        assert_eq!(refused["code"], "signIn");
    }

    #[test]
    fn the_ui_gets_the_worlds_of_an_instance_and_shows_their_folders() {
        let (shown, shows) = mpsc::channel();
        let outside = Outside {
            show_folder: Box::new(move |folder| {
                shown.send(folder.to_owned()).unwrap();
                Ok(())
            }),
            ..Outside::default()
        };
        let (window, _events, folder) = window_with(outside);
        let one = folder.path().join("instances/survival");
        let world = one.join(".minecraft/saves/Oakridge");
        fs::create_dir_all(&world).unwrap();
        fs::write(world.join("level.dat"), "damaged").unwrap();
        let content =
            r#"{ "schema": 1, "name": "A", "game": { "version": "26.4.1", "type": "release" } }"#;
        fs::write(one.join("instance.json"), content).unwrap();

        let worlds = call(&window, "worlds", json!({ "instance": "survival" }));
        let expected = json!([{ "folder": "Oakridge", "shownFolder": "Oakridge", "name": "Oakridge", "mode": null, "lastPlayed": null,
            "size": 7, "savedIn": null, "fault": "damaged", "picture": null }]);
        assert_eq!(worlds, Ok(expected));

        let show = |name: &str| {
            let which = json!({ "instance": "survival", "folder": name });
            call(&window, "show_world_folder", which)
        };
        assert_eq!(show("Oakridge"), Ok(Value::Null));
        assert_eq!(shows.try_recv(), Ok(world.clone()));
        let begun = |command: &str, asked: Value| {
            let task = call(&window, command, asked).unwrap()["data"].clone();
            let began = Instant::now();
            while call(&window, "tasks", json!({})).unwrap()[0]["state"]["type"] != "finished" {
                assert!(began.elapsed().as_secs() < 10, "the task goes on");
                std::thread::sleep(Duration::from_millis(10));
            }
            call(&window, "dismiss_task", json!({ "task": task })).unwrap();
        };
        let which = || json!({ "instance": "survival", "folder": "Oakridge" });
        begun("back_up_world", which());
        begun("delete_world", which());
        assert!(!world.exists());
        let asked = || json!({ "instance": "survival" });
        let backups = call(&window, "world_backups", asked()).unwrap();
        let reasons = [&backups[0]["reason"], &backups[1]["reason"]];
        assert_eq!(reasons, ["beforeDelete", "player"]);
        let file = &backups[0]["file"];
        begun(
            "restore_world",
            json!({ "instance": "survival", "file": file, "to": "new" }),
        );
        assert!(world.exists());
        call(&window, "show_backups_folder", asked()).unwrap();
        assert_eq!(shows.try_recv(), Ok(one.join("backups")));
        let which = json!({ "instance": "survival", "file": "none.zip" });
        let gone = call(&window, "delete_world_backup", which).unwrap_err();
        assert_eq!(gone["code"], "invalidInput");
        assert_eq!(show("../saves").unwrap_err()["code"], "invalidInput");
        assert_eq!(show("Gone").unwrap_err()["code"], "invalidInput");
        shows.try_recv().unwrap_err();
    }

    #[test]
    fn the_ui_makes_a_preset_changes_it_and_deletes_it() {
        let server = mc_launcher_test_server::Server::start();
        let (shown, shows) = mpsc::channel();
        let mut outside = Outside {
            recycle: Box::new(|file| fs::remove_file(file)),
            show_folder: Box::new(move |folder| {
                shown.send(folder.to_owned()).unwrap();
                Ok(())
            }),
            ..Outside::default()
        };
        outside.net.http_to_this_computer = true;
        outside.net.tries = 1;
        outside.content.modrinth = server.url("/v2");
        let sodium = json!({ "id": "AANobbMI", "slug": "sodium", "title": "Sodium", "description": "",
            "downloads": 9, "game_versions": [], "updated": "2026-12-01T00:00:00Z" });
        let answer = json!([sodium]).to_string();
        let answer = mc_launcher_test_server::Answer::status(200).body(answer);
        server.serve("/v2/projects", [answer]);
        let (window, _events, folder) = window_with(outside);
        let ask = |command: &str, arguments: Value| call(&window, command, arguments);

        let none = json!({ "all": [], "unusable": [] });
        assert_eq!(ask("presets", json!({})), Ok(none.clone()));
        let java = json!({ "memoryMb": null, "gc": null, "options": "", "count": 0, "off": 0 });
        let made = json!({ "id": "mine", "name": "Mine", "builds": "release", "java": java, "entries": [],
            "fabric": "nothing", "brings": false });
        assert_eq!(
            ask("create_preset", json!({ "name": "Mine" })),
            Ok(made.clone())
        );
        let entry = json!({ "project": "AANobbMI", "kind": "mod", "short": "sodium" });
        let mut with_sodium = made.clone();
        with_sodium["entries"] = json!([entry]);
        with_sodium["fabric"] = json!("needed");
        with_sodium["brings"] = json!(true);
        let add = |project: &str| {
            let arguments = json!({ "preset": "mine", "project": project, "kind": "mod" });
            ask("add_to_preset", arguments)
        };
        assert_eq!(add("AANobbMI"), Ok(with_sodium.clone()));
        assert_eq!(add("../x").unwrap_err()["code"], "invalidInput");
        let names = ask("mod_names", json!({ "projects": ["gvQqBUqZ", "AANobbMI"] }));
        assert_eq!(names, Ok(json!([null, "Sodium"])));
        let games = ask("preset_games", json!({ "preset": "mine", "asks": false }));
        let entry = json!({ "project": "AANobbMI", "kind": "mod", "cells": [] });
        let expected = json!({ "games": [], "mods": 1, "entries": [entry], "problem": null });
        assert_eq!(games, Ok(expected));
        let games = ask("preset_games", json!({ "preset": "none", "asks": true }));
        assert_eq!(games.unwrap_err()["code"], "invalidInput");

        let mut copy = with_sodium;
        copy["id"] = json!("mine-copy");
        copy["name"] = json!("Mine copy");
        let wanted = json!({ "preset": "mine", "name": "Mine copy" });
        assert_eq!(ask("duplicate_preset", wanted), Ok(copy.clone()));
        let out = json!({ "type": "remove", "data": { "project": "AANobbMI", "kind": "mod" } });
        let changed = ask("change_preset", json!({ "preset": "mine", "change": out }));
        assert_eq!(changed, Ok(made));
        for (kind, data) in [
            ("memory", json!(6144)),
            ("collector", json!("zgc")),
            ("javaOptions", json!("-server  -Da=1")),
        ] {
            let change = json!({ "type": kind, "data": data });
            ask(
                "change_preset",
                json!({ "preset": "mine", "change": change }),
            )
            .unwrap();
        }
        let all = ask("presets", json!({})).unwrap();
        let java = json!({ "memoryMb": 6144, "gc": "zgc", "options": "-server -Da=1", "count": 2, "off": 1 });
        assert_eq!(all["all"][0]["java"], java);
        assert_eq!(
            ask("delete_preset", json!({ "preset": "mine" })),
            Ok(Value::Null)
        );
        let left = json!({ "all": [copy], "unusable": [] });
        assert_eq!(ask("presets", json!({})), Ok(left));

        // An instance without a mod that Modrinth knows has nothing for one.
        let mods = folder.path().join("instances/modded/.minecraft/mods");
        fs::create_dir_all(&mods).unwrap();
        fs::write(mods.join("mine.jar"), "my own").unwrap();
        let kept = r#"{ "schema": 1, "name": "Modded", "game": { "version": "26.4.1", "type": "release" } }"#;
        fs::write(folder.path().join("instances/modded/instance.json"), kept).unwrap();
        let told = json!({ "mods": [], "pinned": [], "local": ["mine.jar"], "off": [], "libraries": false, "strays": [], "packs": [] });
        let asked = json!({ "instance": "modded" });
        assert_eq!(ask("mods_for_preset", asked), Ok(told));
        let wanted = json!({ "instance": "modded", "name": "Mine", "of": "mods" });
        let refused = ask("save_as_preset", wanted).unwrap_err();
        assert_eq!(refused["code"], "invalidInput");

        // Without an answer from Modrinth the mod goes in all the same.
        let added = json!({ "preset": "mine-copy", "project": "gvQqBUqZ", "kind": "mod" });
        let added = ask("add_to_preset", added).unwrap();
        let entry = json!({ "project": "gvQqBUqZ", "kind": "mod", "short": null });
        assert_eq!(added["entries"][1], entry);

        assert_eq!(ask("show_presets_folder", json!({})), Ok(Value::Null));
        assert_eq!(shows.recv().unwrap(), folder.path().join("presets"));
        // A preset that is not there gives nothing to a new instance either.
        let of = json!({ "game": "1.1", "preset": "none" });
        assert_eq!(
            ask("plan_new_instance", of).unwrap_err()["code"],
            "invalidInput"
        );
        let of = json!({ "instance": "modded", "preset": "none", "skipped": [], "token": "" });
        for command in ["plan_preset", "apply_preset"] {
            let refused = ask(command, of.clone()).unwrap_err();
            assert_eq!(refused["code"], "invalidInput");
        }
    }

    #[test]
    fn the_ui_duplicates_and_deletes_an_instance() {
        let outside = Outside {
            recycle: Box::new(|folder| std::fs::remove_dir_all(folder)),
            ..Outside::default()
        };
        let (window, events, folder) = window_with(outside);
        let folder = folder.path().join("instances");
        let world = folder.join("survival/.minecraft/saves/Oakridge");
        std::fs::create_dir_all(&world).unwrap();
        std::fs::write(world.join("level.dat"), "").unwrap();
        let content = r#"{ "schema": 1, "name": "Survival", "game": { "version": "26.4.1", "type": "release" } }"#;
        std::fs::write(folder.join("survival/instance.json"), content).unwrap();

        let wanted =
            json!({ "instance": "survival", "wanted": { "name": "Test", "worlds": true } });
        assert_eq!(call(&window, "duplicate_instance", wanted), Ok(json!(1)));
        // The copy is in its place a moment before its task ends, and until then nothing else can begin.
        task_event(&events, |task| task["state"]["type"] == "finished");
        assert!(folder.join("test").is_dir());
        let tasks = call(&window, "tasks", json!({})).unwrap();
        assert_eq!(tasks[0]["title"], "Test: copying the instance");

        let delete = |typed: &str| {
            let arguments = json!({ "instance": "survival", "typed": typed });
            call(&window, "delete_instance", arguments)
        };
        assert_eq!(delete("").unwrap_err()["code"], "invalidInput");
        assert_eq!(delete("Survival"), Ok(Value::Null));
        assert!(!folder.join("survival").exists());
        assert!(folder.join("test/.minecraft/saves/Oakridge").is_dir());
    }

    #[test]
    fn the_ui_makes_an_instance_and_its_game_is_fetched() {
        let mut outside = Outside::default();
        // Nobody answers there.
        outside.net.http_to_this_computer = true;
        outside.net.tries = 1;
        outside.meta.versions = "http://127.0.0.1:9/versions".into();
        let (window, _events, folder) = window_with(outside);
        let game = json!({ "version": "26.4.1", "type": "release" });

        let shown = call(&window, "instance_folder", json!({ "name": "Survival" }));
        let wanted = json!({ "name": "Survival", "game": game, "folder": null });
        let made = call(&window, "create_instance", json!({ "wanted": wanted }));
        let wanted = json!({ "name": "Mine", "game": game, "folder": "survival" });
        let refused = call(&window, "create_instance", json!({ "wanted": wanted }));

        assert_eq!(shown, Ok(json!("survival")));
        let made = made.expect("the instance is made");
        assert_eq!(
            (&made["id"], &made["name"], &made["game"]),
            (&json!("survival"), &json!("Survival"), &game)
        );
        assert!(
            folder
                .path()
                .join("instances/survival/instance.json")
                .is_file()
        );
        assert_eq!(refused.unwrap_err()["code"], "invalidInput");
        let tasks = call(&window, "tasks", json!({})).unwrap();
        assert_eq!(tasks.as_array().unwrap().len(), 1);
        assert_eq!(tasks[0]["title"], "Survival: getting the game");
        // It ends before the folder goes, into which it writes.
        call(&window, "cancel_task", json!({ "task": tasks[0]["id"] })).unwrap();
        while call(&window, "tasks", json!({})).unwrap()[0]["state"]["type"] == "running" {
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn the_ui_signs_the_player_out() {
        let (window, _events, _folder) = window();

        // Nobody is signed in, so there is nothing to do.
        assert_eq!(call(&window, "sign_out", json!({})), Ok(Value::Null));
    }

    #[test]
    fn the_ui_starts_a_sign_in_and_hears_how_it_ends() {
        // This core has no browser, so nothing opens and nobody is asked.
        let (window, events, _folder) = window();
        let state = || call(&window, "sign_in_state", json!({})).expect("there is a state");
        assert_eq!(
            state(),
            json!({ "type": "signedOut", "problem": null, "failed": null })
        );

        assert_eq!(call(&window, "start_sign_in", json!({})), Ok(Value::Null));

        let mut heard = Vec::new();
        while heard.len() < 2 {
            let event = events
                .recv_timeout(std::time::Duration::from_secs(20))
                .expect("an event comes");
            if event["type"] == "signIn" {
                heard.push(event["data"].clone());
            }
        }
        assert_eq!(heard[0], json!({ "type": "inBrowser" }));
        assert_eq!(heard[1]["type"], "signedOut");
        assert_eq!(heard[1]["problem"]["code"], "unavailable");
        assert_eq!(heard[1]["failed"], "microsoft");
        assert_eq!(state(), heard[1]);
        // Nothing is going on, so these two have nothing to do.
        assert_eq!(
            call(&window, "open_sign_in_page", json!({})),
            Ok(Value::Null)
        );
        assert_eq!(call(&window, "cancel_sign_in", json!({})), Ok(Value::Null));
        assert_eq!(state(), heard[1]);
    }

    /// Waits until an event of a task fits, and gives that task.
    fn task_event(events: &mpsc::Receiver<Value>, fits: impl Fn(&Value) -> bool) -> Value {
        loop {
            let event = events
                .recv_timeout(std::time::Duration::from_secs(20))
                .expect("an event comes");
            if event["type"] == "task" && fits(&event["data"]) {
                return event["data"].clone();
            }
        }
    }

    #[test]
    fn the_ui_sees_the_tasks_and_can_cancel_try_again_and_take_them_out() {
        let (window, events, _folder) = window();
        let core = window.state::<Core>();
        assert_eq!(call(&window, "tasks", json!({})), Ok(json!([])));

        // A task that fails the first time, and then runs until it is stopped.
        let tries = std::sync::atomic::AtomicU32::new(0);
        let id = core
            .tasks()
            .start(Text::unlisted("Backup of Oakridge"), move |step| {
                let first = tries.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0;
                async move {
                    if first {
                        return Err(Error::new(
                            ErrorCode::Storage,
                            Text::unlisted("The disk is full."),
                            "a test",
                        ));
                    }
                    step.stage(Text::unlisted("Copying"));
                    step.stop().cancelled().await;
                    Err(Error::new(
                        ErrorCode::Cancelled,
                        Text::unlisted("Cancelled."),
                        "a test",
                    ))
                }
            })
            .expect("the task starts");
        let failed = task_event(&events, |task| task["state"]["type"] == "failed");
        assert_eq!(failed["state"]["error"]["message"], "The disk is full.");
        assert_eq!(call(&window, "tasks", json!({})), Ok(json!([failed])));

        assert_eq!(
            call(&window, "retry_task", json!({ "task": id })),
            Ok(Value::Null)
        );
        task_event(&events, |task| task["stage"] == "Copying");
        assert_eq!(
            call(&window, "cancel_task", json!({ "task": id })),
            Ok(Value::Null)
        );
        let cancelled = task_event(&events, |task| task["state"]["type"] == "cancelled");
        assert_eq!(call(&window, "tasks", json!({})), Ok(json!([cancelled])));

        assert_eq!(
            call(&window, "clear_finished_tasks", json!({})),
            Ok(Value::Null)
        );
        assert_eq!(call(&window, "tasks", json!({})), Ok(json!([])));
        assert_eq!(
            call(&window, "dismiss_task", json!({ "task": id })),
            Ok(Value::Null)
        );
    }

    #[test]
    fn closing_the_launcher_asks_first_and_ends_what_still_runs() {
        let (window, events, _folder) = window();
        let core = window.state::<Core>();
        assert!(!core.asks_before_the_end(), "nothing runs");
        assert_eq!(events.try_iter().count(), 0);
        let waits = |step: mc_launcher_core::task::Step| async move {
            step.stop().cancelled().await;
            Err(Error::new(
                ErrorCode::Cancelled,
                Text::unlisted("Cancelled."),
                "a test",
            ))
        };
        core.tasks()
            .start(Text::unlisted("Backup of Oakridge"), waits)
            .expect("the task starts");
        assert!(core.asks_before_the_end());
        assert!(
            events
                .try_iter()
                .any(|event| event == json!({ "type": "closeAsked" }))
        );

        let (closed, closes) = mpsc::channel();
        let closer = Closer(Box::new(move || {
            let _ = closed.send(());
        }));
        end_and_close(&core, &closer);
        assert_eq!(core.tasks().list()[0].state, TaskState::Cancelled);
        assert_eq!(closes.try_iter().count(), 1);

        assert!(!core.asks_before_the_end(), "it is over");
        assert_eq!(call(&window, "close_launcher", json!({})), Ok(Value::Null));
    }

    #[test]
    fn no_game_runs_at_first_and_there_is_nothing_to_stop() {
        let (window, _events, _folder) = window();

        assert_eq!(call(&window, "running_games", json!({})), Ok(json!([])));
        let answer = call(&window, "stop_game", json!({ "instance": "survival" }));
        assert_eq!(answer, Ok(Value::Null));
    }

    #[test]
    fn a_command_that_is_not_listed_is_refused() {
        let (window, _events, _folder) = window();

        assert!(call(&window, "read_token", json!({})).is_err());
    }

    /// Writes the TypeScript side anew and fails when that changed the file, so that nobody can
    /// change a type here and forget the UI.
    #[test]
    fn the_typescript_bindings_are_up_to_date() {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/core/bindings.ts");
        let before = fs::read_to_string(&file).unwrap_or_default();

        // The generated code has unused parts, which this project's compiler settings refuse.
        let typescript = specta_typescript::Typescript::default().header("// @ts-nocheck\n");
        definition::<MockRuntime>()
            .export(typescript, &file)
            .expect("the bindings can be written");

        let after = fs::read_to_string(&file).expect("the bindings exist");
        assert!(
            before == after,
            "src/core/bindings.ts was out of date and has been written anew. Look at the \
             difference, adapt the UI and commit it."
        );
    }
}
