# MC Launcher (working title)

A desktop launcher for Minecraft: Java Edition that keeps every game version, its mods and its worlds in a folder of its own.

<!-- pills: tools/scan-pills.pl writes the lines up to the end mark -->
![Rust line coverage: 95.6%](docs/images/pills/coverage-rust.svg)
![UI line coverage: 99.1%](docs/images/pills/coverage-ui.svg)
![cargo audit: 0 known vulnerabilities](docs/images/pills/cargo-audit.svg)
![npm audit: 0 known vulnerabilities](docs/images/pills/npm-audit.svg)
![Sonar coverage: 96.4%](docs/images/pills/sonar-coverage.svg)
![Sonar: 1 bug, 0 vulnerabilities, 20 code smells](docs/images/pills/sonar-findings.svg)

Measured by hand on 30 Dec 2026, for the code of commit `a12c8f1`. Lines of tests are not counted.
<!-- end of pills -->

> [!IMPORTANT]
> **This project is under development.** There is no release to download. The launcher signs a player in with their Microsoft account, installs Minecraft and starts it, with or without Fabric, and adds mods from Modrinth. A list of mods can be kept as a preset and applied to an instance. Packs and the care for worlds are designed and not built yet. [Where the project stands](#where-the-project-stands) says what works.
>
> **"MC Launcher" is not the final name.** It is a working title and will be replaced before the first public release.

NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT.

## What it is for

Playing more than one version of the game, with different mods in each, usually means moving files around by hand and hoping that no world gets damaged. The launcher is designed to take that over:

- **Instances.** Each combination of game version and mod loader has its own folder with its own mods, packs, settings and worlds. Changing one instance never touches another. Files that are the same for everyone are stored once.
- **Presets.** A preset is a list of mods without any files. When it is applied, the launcher finds the build of each mod for the chosen game version, adds what those mods need, and says which ones are not available yet.
- **Worlds stay safe.** A world goes to a newer game version only as a copy, after a backup. The original stays playable where it was.
- **Mods and packs from Modrinth.** Mods, modpacks, resource packs, shader packs and data packs are found and installed from inside the launcher. Fabric is the first supported mod loader.
- **Simple by default.** Sign in, press Play. Everything else is there for those who look for it, one step deeper.

Windows comes first. macOS and Linux are planned for later.

## Mockups

These are pictures of the design, not of the app. The sign-in is built as it is drawn. Instances, New instance and the settings of an instance are built without what the pictures show of packs, the preset that an instance has, the list and the import of worlds, game settings, the choice of a colour and the hint on a card that its mods have updates. Presets are built with mods alone. Moving up is not built. The instances, versions and numbers on the pictures are example data, and the app may look different when it is finished.

| Instances | New instance |
|---|---|
| ![Mockup of the Instances screen: a card for each instance with its game version, its mods and worlds, and a Play button](docs/images/instances.png) | ![Mockup of the New instance screen: the latest release and a preset are already chosen](docs/images/new-instance.png) |
| **Presets** | **Moving up to a new game version** |
| ![Mockup of a preset: a table that shows for which game versions each mod is available](docs/images/presets.png) | ![Mockup of the Move up screen: what comes along to the new version, and what will happen](docs/images/move-up.png) |
| **Instance settings** | **Sign in** |
| ![Mockup of the settings of an instance: a memory slider, the name, the colour, the game window, and rarer options one step deeper](docs/images/instance-settings.png) | ![Mockup of the sign-in screen: one button that opens Microsoft's page in the browser, and a link for a code on another device](docs/images/sign-in.png) |

## Sign-in, game files and privacy

This is how the launcher works with Microsoft's and Mojang's services. All of it is built except changing the skin and the cape, which comes with M4.

- **Players sign in with their own Microsoft account, on Microsoft's own page in their browser.** The launcher uses the authorization code flow with PKCE as a public client. It never sees the password, and there is no client secret. Signing in with a code on another device is the fallback.
- **It asks for as little as possible:** the `XboxLive.signin` scope, and `offline_access` so that a player stays signed in.
- **Tokens stay on the player's computer,** in memory and in the credential store of the operating system. They are never written to a file or a log, and never sent anywhere except to the Microsoft, Xbox and Minecraft services they belong to. The game itself receives its access token when it starts.
- **The game has to be owned.** The launcher checks the licence of the account, and a released launcher has no way to play without one. Development builds can start the demo mode of the game for automated tests; released builds do not contain that switch.
- **No game files are redistributed.** Everything is downloaded from Mojang's servers to the player's computer and checked against Mojang's hashes.
- **The Minecraft API is used for** the game session, the licence check, the player's profile, and changing the player's own skin and cape. Requests are throttled, and skin changes are never retried automatically.
- **Modrinth is asked about mods and packs.** To find updates the launcher sends the hashes of the files of mods, resource packs and shader packs, with the version of the game and the name of the mod loader, when the player opens Instances or one of these lists. It sends no names of files, nothing about the account and nothing about the computer.
- **No telemetry by default.** Logs and crash reports stay on the player's computer.

The full rules are in [Security and compliance](docs/knowledge/architecture.md#security-and-compliance).

## How it is built

![The parts of the launcher: a window that sends commands to a core library and gets events back, the modules of the core with the milestone each arrives in, and below them the internet services, the credential store, the data folder and the running game](docs/images/architecture.svg)

The window talks only to the core. The core is the only part that reaches the internet, the credential store and the disk. A running game reads the shared files and writes only into the folder of its own instance, which is what keeps instances independent. M0 to M5 say in which milestone a part arrives; those of M0 to M2 are built, except changing skins and capes, and packs.

The app is made with [Tauri 2](https://tauri.app), the core in Rust, the window in React and TypeScript. [Architecture](docs/knowledge/architecture.md) describes every part and the reasons for the choices.

Most of the code of MC Launcher is written by an AI coding assistant. I decide what the launcher does and how it looks, and I test each milestone. Every change has to pass automated tests and a review, which is also done by AI, before it goes in.

## Where the project stands

The third milestone is done: the launcher installs Minecraft with or without Fabric, starts it, and brings mods and presets. This works:

- any version of the game that Mojang lists can be chosen and installed, with the Java that it needs. Ten releases from 1.5.2 to the latest are installed in the tests, and 1.8.9 and the latest are started. Each instance has a folder of its own
- instances as cards or as a list, with a search that also finds worlds, and with rename, duplicate and delete, which puts the folder into the recycle bin
- the sign-in, on Microsoft's page in the browser or with a code on another device, with the licence check, the player's name and the face of their skin. The player stays signed in, with the sign-in kept in the credential store of Windows
- Fabric for an instance, chosen when it is made or added later, and mods from Modrinth: a search that shows only what has a build for the instance, and an install that brings the libraries a mod needs. Each mod has its own icon and a link to its page on Modrinth
- updates for one mod or for all of them, with a way back to the files from before, and any other version of a mod by choice
- mod files that the player puts into the folder by hand: those that Modrinth knows are updated like the others
- a switch that turns a mod off and on, and Remove, which says which other mods need that one and offers the libraries that nothing else needs
- presets: lists of mods to put together on the Presets screen, or to save from an instance. A table shows for which game versions of your instances each mod has a build. One is applied to an instance after a look at what will happen: which mods are ready, which have only a beta or no build yet, and what comes along. All of it comes, or nothing. A new instance can begin with one. A preset can also bring the memory, the garbage collector and Java options, which an instance follows until it sets its own
- a check of the mods before a game with Fabric starts. It names a mod that is missing, too old, made for another version or in the way of another one, with a button that helps, before the game would stop because of it
- a slider for the memory of the game, for all instances or for one of them, and the size of the game's window
- how Java frees memory, for an instance: Automatic, G1 or ZGC, as far as its Java has it
- extra Java options for an instance, one per row, typed or pasted as a whole line. Each says what it does or why it is ignored, and a list shows what Java gets in the end. A test says in plain words which one Java does not take, before the game would fail to start
- the log of a game while it runs, and a sentence in plain words when a game did not start or ended with an error, with its log one step away. While a game runs, the launcher stays, is minimised or closes, as the player likes, and a minimised one comes back when the game crashes
- downloads that are checked by size and hash, go on where they were cut off, and try again by themselves
- long work as tasks, with progress, cancel and retry
- a window that fits from 960 by 600 pixels up, and can be used with the keyboard alone
- a launcher log behind a filter that takes out passwords, tokens and the name of the user, with a button in Settings that opens its folder

The screens Modpacks, Servers and Screenshots are still empty.

The sign-in works with a real account, and the game has been played with one, with Fabric and mods. Mojang reviewed the app ID of the launcher and lets it use the sign-in of the game since 29 Dec 2026. That is a permission for the service and no endorsement of the launcher. The automated tests use a stand-in for the services, so that no test needs an account.

The whole project was audited on 29 Dec 2026, by AI like the reviews: architecture, code, security and interface. The audit found nothing that has to be fixed at once, and 15 small things to improve. Most of them are corrected since, and the rest are planned. [The report](docs/audits/audit-2026-12-29.md) shows the state of the app on that day and is not changed afterwards. From M3 on, every milestone is audited like this before its build.

One press brings all that shader packs need: Fabric, Iris and Sodium. The pack is chosen in the launcher, for each instance on its own. Next come packs copied from another instance.

| Milestone | What it brings |
|---|---|
| M0 Foundations (done) | The app shell, verified downloads, tasks, safe file storage, the launcher log |
| M1 Play vanilla (done) | Sign-in, installing and starting any release |
| M2 Fabric, mods and presets (done) | Mods from Modrinth, presets for every game version |
| **M3 Packs, modpacks and worlds** (in progress) | Resource packs, shader packs, modpacks, backups, world upgrades |
| M4 Profile, servers and polish | Skins, several accounts, a shared server list |
| M5 Safety net and extras | Going back to an earlier set of mods, finding a broken mod, a screenshot gallery, import from other launchers |
| M6 Ship | Signed installer, updates, macOS and Linux, the final name |
| M7 More loaders | Forge, NeoForge and their mods |

## Building it

You need Windows 11, [Rust](https://rustup.rs) (stable, MSVC), [Node.js](https://nodejs.org) LTS, and the Visual Studio 2022 Build Tools with the C++ tools and a Windows SDK.

```
npm ci
npm run tauri dev
```

`bash tools/check.sh`, run in Git Bash, does the format check, the linting and every unit test. With `--e2e` it also builds the app and drives it through the [end-to-end scenarios](docs/process/e2e-gold-set.md), and with `--live` it runs the scenarios that ask the real services.

## Documentation

- [Product](docs/knowledge/product.md): what the launcher does, and what was left out on purpose
- [Architecture](docs/knowledge/architecture.md): how it is built, which services it uses, and the security rules
- [Roadmap](docs/knowledge/roadmap.md): the milestones in full
- [Audit of 29 Dec 2026](docs/audits/audit-2026-12-29.md): the health of the whole app on that day
- [All design documents](docs/knowledge/README.md)

## Contact

The launcher is made and published by [Namhto](https://github.com/Namhto). Write to [otenich@gmail.com](mailto:otenich@gmail.com), or [open an issue](https://github.com/Namhto/mc-launcher/issues) for a question or a problem.

## Licence and trademarks

All rights reserved. The source is public to read. Beyond what the terms of GitHub allow, it may not be copied, changed or redistributed without permission.

The name Minecraft and the game itself belong to Mojang and Microsoft. Mods and packs belong to their authors.
