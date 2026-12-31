# Product: what MC Launcher is and what it must do

MC Launcher is a desktop launcher for Minecraft: Java Edition. Every configured game version is its own folder (an *instance*), mods come as presets that are resolved for the version the player picks, and worlds stay with the version they were played on until the player upgrades a copy.

Everything in this file is decided. It comes from the user's brief, their later requests and the answers they gave on 24 Dec 2026 to every open design question. Where their own words fix a rule, they are quoted. Do not reopen a point unless the user does.

Epic numbers (E4) and story numbers (E6-3) point at the Trello board, see `roadmap.md`.

## Identity

- **Name.** "MC Launcher" (`mc-launcher`) is the working title. A final name comes later and should contain the word "launcher". Mojang's brand rules do not allow Minecraft as the main name of a third-party tool.
- **Tagline.** Fixed: "The last and only launcher you will ever need for Minecraft: Java Edition". It names the game only in a secondary line, which those rules allow. It is shown on no screen of the launcher (user decision, 27 Dec 2026).
- **Platforms.** Windows first. macOS and Linux follow in M6, with the release.
- **Stack.** Tauri 2 with a Rust core and a React and TypeScript UI. Electron with TypeScript and Kotlin with Compose Multiplatform were considered and not chosen.
- **Notice.** "Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft." stands at the lower edge of the window on every screen, with the same words everywhere (user decision, 27 Dec 2026).
- **Data folder.** Decided by the user on 25 Dec 2026: it sits outside the folder that the uninstaller can remove, so worlds survive an uninstall. `data-model.md` says where. The message that it cannot be used may show its path.
- **Licence and contact.** All rights reserved, decided by the user on 24 Dec 2026. The repository is public to read. The README names the user's email address as the contact. It also says that most of the code is written by an AI coding assistant and that the reviews are done by AI too; the app itself does not say it (user decision, 27 Dec 2026).

## How it is built, in one paragraph

The app has two layers. A core library owns every rule about files, downloads, accounts and launching. A thin UI sends it commands and draws its state. On disk, everything a player can change sits in one folder per instance. Everything that is identical for everyone (game jars, libraries, assets, Java runtimes) is stored once, read-only and checked by hash. The details are in `architecture.md`.

## Principles

Four rules shape every feature below.

**Instances are independent, and what can be shared is shared.** Mods, packs, options and worlds belong to one instance, and a running game writes only into its own instance folder. Files that are the same for everyone are stored once. The user's rule: "Share what can be shared between instances."

**Simple by default.** The user's rule: "Default options should be enough for most players, but allow further customization for advanced users. Show high level / common features by default, hide more advanced features into deeper screens or menus." There is one interface for everyone and no separate expert mode. Each screen shows the common controls with the choices already made. The rest sits one step deeper, behind a closed More options section, a More menu or a details switch, and one switch in Settings opens all of it. The parts are listed further down, and `ui-conventions.md` has the wording and the look.

**Changes that cannot be undone happen on a copy.** A world goes to a newer game version as an upgraded copy. Moving up to a new game version creates a new instance. An import from another launcher copies and never changes the other launcher's files.

**Content comes from Modrinth.** Mods, modpacks, resource packs, shader packs and data packs are found and downloaded there, behind an interface that a second source can implement later. Fabric publishes the loader and hosts no mods.

## What the launcher does

### Play

| Area | What the launcher does | Epics |
|---|---|---|
| Game versions | An instance is a named pair of game version and loader with its own settings. Versions come from Mojang's manifest, and the matching Java runtime is fetched automatically. | E4 E5 E6 |
| Independent folders | `instances/<id>/` holds all changeable state and is the game directory. The shared store holds only files that are the same for everyone and can never be altered by a game. | E5 |
| First start | After the first sign-in the Instances screen already holds a vanilla instance of the latest release, so Play is the only button to press. It is created only when the first-run import brings no instance. It is an ordinary instance: the launcher never removes or replaces it, and does not create it again. The user's rule: "it goes away only if the user deletes it." | E6 |
| Cards or a list | The Instances screen shows the instances as cards, and as a list when the player chooses that. The choice is kept over restarts. Only the instance played last has a filled Play, and the search finds an instance by its worlds too, which a switch in Settings turns off (user decision, 27 Dec 2026). | E5 E26 |
| Colour of an instance | A new instance, a copy too, gets the one of seven colours that the fewest instances have, and keeps it. An instance from before keeps the colour it has. The player can choose another one in the settings of the instance (user decision, 27 Dec 2026). The colour means nothing else. | E18 E26 |
| Java settings | Memory is a slider in gigabytes. Each Java setting is taken from the instance, else from its preset, else from the launcher default, and the screen says which. An instance follows its preset's values live until it sets its own. Extra options are edited one per row, explained where known, and can be tested before playing. | E6 E10 |
| One order in every window | Every screen is drawn for four windows, from 960 x 600 to a 4K display, by the same eighteen rules: one left edge, a width that goes with the content, one column for settings, one thing first, one home for each thing ("Window sizes and hierarchy" in `ui-conventions.md`; user decisions, 27 Dec 2026). | E26 |
| Account, profile and skin | Sign-in happens in the system browser, then runs the Xbox Live and Minecraft token chain. Tokens stay in the OS credential store. Profile, skin and cape use Minecraft services. The account has a screen of its own, which the button at the foot of the sidebar opens. A new skin comes from a file, also one that is dropped onto that screen, from a player whose name is typed, or from a link that the player copied on mcprofiles.me, which the screen leads to. The figure shows it first, and nothing is sent before "Use this skin". The capes that the account owns are shown as small pictures (user decisions, 27 Dec 2026). | E3 E15 E26 |
| Servers | One server list for the launcher, with a scope on each server: the instances it fits, every instance, or instances the player chooses. A server added on the Servers screen starts in the instances it fits, chosen from the version it reports, and the player can change that. A server added inside the game stays with that instance until the player shares it. The launcher writes each instance's own list before the game starts. | E16 |

### Mods, presets and packs

| Area | What the launcher does | Epics |
|---|---|---|
| Fabric and mods | Fabric Loader is installed from Fabric Meta as a profile layered over the vanilla version. Mods come from Modrinth, filtered to the instance's game version and loader. | E7 E8 |
| Presets | A preset is a list of projects with no files in it. A resolver picks the right build of each mod for a game version, adds dependencies, reports gaps and writes a lockfile. A preset can carry memory and Java options. It has a screen like the one of an instance, with tabs and settings, and names the instances that use it where a description would stand, which it does not have (user decision, 31 Dec 2026). Resource packs and shader packs can be in it too (user decisions, 30 Dec 2026). A pack without a build for the game version comes in its newest one, and the player hears which version that is for and can leave it out. A preset and a new instance are one way: a new instance can begin with a preset, a preset can begin a new instance, every instance can get one, and a Vanilla one gets Fabric with it. What needs no decision is installed without a question (user decisions, 30 and 31 Dec 2026). | E9 E10 E11 |
| Sharing presets | Export and import share a preset as a file and move it to another computer. A preset file shares the list; a pack file shares an exact setup. Importing is one step: "Enable whatever comes with a preset by default." | E17 E24 |
| Java options from outside | The launcher checks the Java options of an imported preset, of an instance imported from another launcher, and of an instance folder that was copied in by hand (all three come with E17 and E22), so that "no harmful options are passed silently". Options that only tune Java are on at once. An option that can load or run other code is flagged with a warning and stays off until the player turns it on. In a preset, every option that is not known to only tune Java stays off until the player accepts it (user decision, 30 Dec 2026). None is ever refused outright. | E17 E22 |
| Modpacks | A modpack is exact files and settings for one game version, so it always installs as its own instance and is never merged into an existing one. Only Fabric packs are offered until another loader is supported. A pack's mod list can be saved as a preset. | E13 E17 |
| Resource and shader packs | Each instance has its own `resourcepacks` and `shaderpacks` folders and its own order. Shader packs need Iris, so the launcher offers to add Fabric, Iris and Sodium in one step. | E11 |
| Data packs | Data packs are a second kind of entry in the same presets as mods, not their own kind of preset. Each instance keeps them in a tab of their own, and the player picks there the worlds that use them (user decision, 27 Dec 2026). On a Fabric instance, a pack that also ships as a Fabric file is installed in that form by default, because it then works in new worlds too. The player can switch a pack to the per-world form. | E23 |

### Worlds

| Area | What the launcher does | Epics |
|---|---|---|
| Worlds belong to an instance | Saves live inside the instance. No screen lists or opens a world from another instance. The launcher reads each world's saved-in version from `level.dat`. | E12 |
| Upgrading a world | The brief's "upgraded to another world" means taking a world to a newer game version. It always happens on a copy: the launcher backs the world up, copies it into an instance on the newer version, and lets Minecraft convert the copy on first load. The original stays untouched, a world is never converted in place, and a move to an older version is refused. | E12 |
| Importing a world | A downloaded world, a zip file or a folder, is given to the launcher with a button or by a drop on any screen but those that take files of their own, such as a skin. It finds the version of the world and fills in where the world goes: a vanilla instance with that version, or a new one. Several worlds at once, the mods that a world needs and a newer version of a world imported before are part of it (user decision, 28 Dec 2026). "Importing a world" in `rules.md` has every case. | E12 |

### Across instances and over time

| Area | What the launcher does | Epics |
|---|---|---|
| Move up to a new game version | One flow creates a new instance on the new version, resolves the mods again, copies packs and game settings, and upgrades chosen worlds as copies. The old instance stays as it is. | E14 E17 |
| Game settings that follow the player | Controls, video, sound, language, accessibility and chat settings can be copied from another instance when one is created, and later kept in step across instances. | E14 E21 |
| Mod set history | Every change to an instance's mods and packs is a point the instance can go back to. | E20 |
| Find the broken mod | The launcher first checks what the mods say they need and reads what the log and the crash report say. Only when nothing there names the mod does it turn halves of the mod list off, round by round, until it finds the one that causes the problem (user decision, 27 Dec 2026). | E20 |
| Screenshots | One gallery for the screenshots of every instance. The files stay where the game put them. | E21 |
| Import on first run | On the first run after the launcher is installed, right after sign-in, it offers to copy worlds, settings, servers and instances from the official launcher, Prism Launcher, MultiMC and the Modrinth App. The player picks the launchers, not single instances. The offer is made once: "Skipping would not offer again the import." Worlds and pack files can still be imported later ("Importing a world" in `rules.md`, E13-4). | E22 |

## Simple by default, part by part

The table in `screens.md` lists what each screen shows first and what sits one step deeper.

| Part | What it does | Epic | Milestone |
|---|---|---|---|
| Ready to play after sign-in | After the first sign-in the Instances screen already holds the latest release. Play is the only button to press. | E6 | M1 |
| New instance with the answers filled in | Latest release, vanilla or modded, and a name. Loader version, game settings, memory and folder name sit under More options. | E2 E5 | M1 |
| More options sections and More menus | One pattern and one label for every screen. A closed More options section says what it holds and shows a Changed tag when a value inside differs from its default. | E2 | M1 |
| Plain words first | Labels say what a choice does. Folder paths, build names, player IDs and hashes sit in details. | E2 | M1 |
| One row for mods and packs | Every list shows a mod or a pack the same way: its own icon, its name, one line of plain words. A server shows the icon it sends. | E8 E16 | M2 M4 |
| Always show more options | One switch in Settings opens every More options section and every details column, for players who want it all in view. | E19 | M4 |
| First-use test | Five new players try four common tasks. At least four of the five must finish each one without help. | E19 | M4 |

## Left out on purpose

These were considered and decided against. Do not add them unasked.

- A separate expert mode, or a simple mode and an expert mode side by side.
- Converting a world in place, or changing an instance's game version as the main way to move up. Changing the version in place stays possible as a secondary path (E14-5).
- Merging a modpack into an existing instance.
- A permanent screen for importing from other launchers.
- A review step that the player must pass before an imported preset works.
- Data packs as their own kind of preset.
- A second content source or a second loader in the first release. A second loader is prepared for (E24), and M7 brings Forge and NeoForge after the release (user decision, 28 Dec 2026).
- CurseForge, as long as it needs an API key (user decision, 28 Dec 2026). A key belongs to one developer and may not be given to others, and a program that everybody downloads cannot keep one secret. E24-4 makes the last check.
- From the comparison with the Modrinth App: scheduled world backups, an invite file, and sandboxing of the game.
- A search for new skins inside the launcher (27 Dec 2026). No service fits. Mojang has no search. The rules of MineSkin want a key, which a program that everybody downloads cannot keep secret, and those of laby.net could not be read. Players search on mcprofiles.me in their browser and paste the link (E15-10).
- Worlds packed as `.rar`, and carrying the inventory of the player into a newer version of an imported world (28 Dec 2026). The player is asked to unpack the file. In a new version of a map their place can be inside a wall, and their things can break its tasks.
- Realms (28 Dec 2026), neither a list of them nor a Join for one that the player has joined before. The service behind them has no public documentation, and they are in the menu of the game.
- Finding new servers in the launcher (28 Dec 2026). findmcserver.com, the official list, has no documented public API, and anyserver.pro has servers that are not for children and closes its API to programs in its robots.txt. A player adds a server by its address.
- A service that tells the status of servers (27 Dec 2026). The launcher asks each server itself: that works for private servers too, and nobody else learns which servers a player has.
- Capes of one's own (27 Dec 2026). Mojang has no such thing, and the capes of OptiFine and other mods are seen only by players with the same mod.
- Keeping a player who is not signed in from deleting or changing an instance (27 Dec 2026). The folders are open to everyone at the computer, a session that Microsoft ends would lock players out of their own instances, and Delete asks first and uses the recycle bin. Instances, worlds and presets belong to the Windows user and are shared by all accounts; an account only decides who plays.

## Needs the user

The app ID is registered, and Mojang has approved it for the Minecraft API (E1-9; the user got the answer on 29 Dec 2026, five days after the form was sent). The sign-in with their real account goes through to the end. How it was done is in `docs/microsoft-app-registration.md`.

Some stories wait on the user or on something from outside. Raise each one in good time:

| Stories | What is needed |
|---|---|
| E3-1 to E3-6, E6-9 | Real sign-in needs the user's own Microsoft account. They are built and tested against a local stand-in. The user signed in and played for real on 29 Dec 2026 (G1-7 of the gold set). A first sign-in on an empty data folder and an account with Game Pass have not been tried (G1-1). |
| E26-5, E15-2 to E15-7, E15-9, E15-10 | Profile, skin, cape and a second account: a real account again. |
| E19-7 | Five people who have never used the launcher, found by the user. |
| E22-3 | A sample instance of Prism Launcher, MultiMC and the Modrinth App, recorded as test fixtures before the work starts. |
| E22-5 | Two or three real Bedrock worlds for the trial, and the user's decision after it. |
| E25-1 | A code signing certificate, which costs money. |
| E25-3 | A Mac and a Linux machine. Its last criterion still names CI; the user left that for M6. |
| E25-4 | The final name. "MC Launcher" is a working name. |
