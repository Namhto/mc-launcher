# Product: what the launcher is and what it must do

Taken on 24 Dec 2026 from the original plan page, which no longer exists, plus the decisions the user made in conversation that day.

**MC Launcher** (working title) is a desktop launcher for Minecraft: Java Edition. Every configured game version is its own folder (an *instance*), mods come as presets that are resolved for the version the player picks, and worlds stay with the version they were played on until the player upgrades a copy.

Epic and story numbers (E4, E6-3) point at the Trello board, see `roadmap.md`.

## In one paragraph

The app has two layers. A core library owns every rule about files, downloads, accounts and launching. A thin UI sends it commands and draws its state. On disk, everything a player can change sits in one folder per instance. Everything that is identical for everyone (game jars, libraries, assets, Java runtimes) is stored once, read-only and checked by hash.

## What the brief asks and how the design answers

| Brief | Design answer | Epics |
|---|---|---|
| Configure and run different versions | An **instance** is a named pair of game version and loader with its own settings. Versions come from Mojang's manifest and the matching Java runtime is fetched automatically. | E4 E5 E6 |
| Mods with Fabric | Fabric Loader is installed from Fabric Meta as a profile layered over the vanilla version. Mods come from Modrinth, filtered to the instance's game version and loader. | E7 E8 |
| Presets of mods, downloaded for the wanted version | A preset is a list of projects with no files in it. A resolver picks the right build of each mod for a game version, adds dependencies, reports gaps and writes a lockfile. | E9 |
| Each version in its own folder, independent | `instances/<id>/` holds all changeable state and is the game directory. The shared store holds only files that are the same for everyone and can never be altered by a game. | E5 |
| Worlds tied to a configured version | Saves live inside the instance. No screen lists or opens a world from another instance. The launcher reads each world's saved-in version from `level.dat`. | E12 |
| A world can be upgraded | Upgrade by copy: back up, copy into an instance on a newer version, let Minecraft convert it on first load. The original is never touched and a move to an older version is refused. | E12 |
| Shader packs and resource packs per version | Each instance has its own `resourcepacks` and `shaderpacks` folders and its own order. Shader packs need Iris, so the launcher offers to add Fabric, Iris and Sodium in one step. | E11 |
| Microsoft authentication, profile, skin | Sign-in in the system browser, then the Xbox Live and Minecraft token chain. Tokens stay in the OS credential store. Profile, skin and cape use Minecraft services. | E3 E15 |

## Further requests and how the design answers

| Request | Design answer | Epics |
|---|---|---|
| Java settings per preset, overridable per instance | Memory is a slider in gigabytes. Each Java setting is taken from the instance, else from its preset, else from the launcher default, and the screen says which. Extra options are edited one per row, explained where known, and can be tested before playing. | E6 E10 |
| Modpacks from Modrinth | Their own feature. A modpack is exact files and settings for one game version, so it installs as a new instance. A preset is a list that is resolved for any version. The two meet in one place: a pack's mod list can be saved as a preset. | E13 E17 |
| Sharing presets | Export and import share a preset as a file and move it to another computer. A preset file shares the list. A pack file shares an exact setup. | E17 E24 |
| Servers: shared or per version | One server list for the launcher, with a scope on each server: the instances it fits, every instance, or instances the player chooses. The launcher writes each instance's own list before the game starts. | E16 |

## Features beyond the brief

| Feature | What it does | Epic | Milestone |
|---|---|---|---|
| Move up to a new game version | One flow creates a new instance on the new version, resolves the mods again, copies packs and game settings, and upgrades chosen worlds as copies. The old instance stays as it is. | E14 E17 | M3 M4 |
| Game settings that follow the player | Controls, video, sound, language, accessibility and chat settings can be copied from another instance when one is created, and later kept in step across instances. | E14 E21 | M3 M5 |
| Mod set history | Every change to an instance's mods and packs is a point the instance can go back to. | E20 | M5 |
| Find the broken mod | After a crash, the launcher turns halves of the mod list off, round by round, until it names the mod that causes it. | E20 | M5 |
| Screenshots | One gallery for the screenshots of every instance. The files stay where the game put them. | E21 | M5 |
| Import on first run | Right after the first sign-in, the launcher offers to copy worlds, settings, servers and instances from the official launcher, Prism Launcher, MultiMC and the Modrinth App. The offer is made once. | E22 | M5 |
| Data packs | Data packs are entries in the same presets as mods. Each instance keeps them on a shelf and the player picks the worlds that use them. On Fabric, a pack that also ships as a mod is installed as a mod and then works in every world. | E23 | M5 |

## Simple by default

Every screen shows what most players need, with the choices already made. Less common controls sit one step deeper, behind a More options section, a More menu or a details switch. Every option stays reachable. The table in `screens.md` lists what sits where.

| Part | What it does | Epic | Milestone |
|---|---|---|---|
| Ready to play after sign-in | After the first sign-in the Instances screen already holds the latest release. Play is the only button to press. | E6 | M1 |
| New instance with the answers filled in | Latest release, vanilla or with mods, and a name. Loader version, game settings, memory and folder name sit under More options. | E2 E5 | M1 |
| More options sections and More menus | One pattern and one label for every screen. A closed More options section says what it holds and shows a Changed tag when a value inside differs from its default. | E2 | M1 |
| Plain words first | Labels say what a choice does. Folder paths, build names, player IDs and hashes sit in details. | E2 | M1 |
| One row for mods and packs | Every list shows a mod or a pack the same way: its own icon, its name, one line of plain words. A server shows the icon it sends. | E8 E16 | M2 M4 |
| Always show more options | One switch in Settings opens every More options section and every details column, for players who want it all in view. | E19 | M4 |
| First-use test | Five new players try four common tasks. At least four of the five must finish each one without help. | E19 | M4 |

## Decisions the user has made

These are settled. Do not reopen them unless the user does.

- **Name.** "MC Launcher" / `mc-launcher` stays for now; a final name comes later and should contain the word "launcher". Tagline, fixed: "The last and only launcher you will ever need for Minecraft: Java Edition".
- **Import from other launchers** happens on the first run only, not as a permanent feature.
- **Data packs** are a second kind of entry in the same presets as mods, not their own kind of preset.
- **Simple by default.** The user's words: "Default options should be enough for most players, but allow further customization for advanced users. Show high level / common features by default, hide more advanced features into deeper screens or menus."
- **Features added after a comparison with the Modrinth App:** move up to a new game version, game settings carried across instances, find the broken mod, screenshots gallery, mod set history. Not chosen: scheduled world backups, an invite file, sandboxing.
- **Wording and colours:** see `ui-conventions.md`.
- **The backlog lives in Trello** and nowhere else, see `roadmap.md`.

## Decisions still to confirm

1. **Stack.** Recommended: Tauri 2 with a Rust core and a React and TypeScript UI. Electron with TypeScript, or Kotlin with Compose Multiplatform, would also fit. The module boundaries below hold for all three. Only E1 and the release stories change.
2. **Isolation.** Mods, packs, options and worlds are per instance. Identical game files are shared read-only. Fully separate copies are possible and would cost roughly half a gigabyte or more per instance (26.4.1 alone has 485 MB of assets).
3. **Where mods come from.** Fabric publishes the loader and hosts no mods. Mods, modpacks, resource packs, shader packs and data packs come from Modrinth, behind an interface that a second source can implement later.
4. **World upgrade.** The brief's "upgraded to another world" is read as "upgraded to another version". It always works on a copy.
5. **Platforms and name.** Windows first, macOS and Linux in the last milestone. "MC Launcher" stays as the working title for now and a final name is still to be found, because Mojang's brand rules do not allow Minecraft as the main name of a third-party tool. The tagline is set: "The last and only launcher you will ever need for Minecraft: Java Edition". It names the game only in a secondary line, which those rules allow.
6. **Modpacks.** A modpack becomes its own instance and is never merged into an existing one. Only Fabric packs are offered until another loader is supported.
7. **Servers.** A server added in the launcher starts in the instances it fits, chosen from the version it reports, and the player can change that. A server added inside the game stays with that instance until it is shared. The alternative is to share every server everywhere by default.
8. **Java settings.** An instance follows its preset's values live until it sets its own. Java options that arrive in an imported preset stay off until they are reviewed.
9. **Import on first run.** "When installing" is read as the first start after the installer, right after sign-in, because the installer itself cannot show worlds and instances. Skipped, the offer does not come back. Single worlds and pack files can still be imported later.
10. **Data packs.** On a Fabric instance, a data pack that also ships as a Fabric file is installed in that form by default, because it then works in new worlds too. The player can switch a pack to the per-world form.
11. **First start.** After the first sign-in the launcher holds a ready-made vanilla instance of the latest release, so Play works at once. The alternative is to open the New instance screen first.
12. **More options.** There is one interface, with the less common controls one step deeper, and one switch that shows them everywhere. The alternative is a separate expert mode.

**Start on day one:** a newly registered Microsoft app ID has to be approved through the Minecraft API review form before the Minecraft sign-in step accepts it. Story E1-9 requests that while the rest of M0 is built.

These twelve are recommendations waiting for the user's confirmation. Build to them, and say so when a story depends on one that is still open.

