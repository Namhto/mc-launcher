# MC Launcher (working title)

A desktop launcher for Minecraft: Java Edition that keeps every game version, its mods and its worlds in a folder of its own.

> [!IMPORTANT]
> **This project is under development.** There is no release to download, and most of what this page describes is not built yet. The pictures below are design mockups, not screenshots of a working app.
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

These show the intended design. The instances, versions and numbers on them are example data, and the app may look different when it is finished.

| Instances | New instance |
|---|---|
| ![Mockup of the Instances screen: a card for each instance with its game version, its mods and worlds, and a Play button](docs/images/instances.png) | ![Mockup of the New instance screen: the latest release and a preset are already chosen](docs/images/new-instance.png) |
| **Presets** | **Moving up to a new game version** |
| ![Mockup of the Presets screen: a table that shows for which game versions each mod is available](docs/images/presets.png) | ![Mockup of the Move up screen: what comes along to the new version, and what will happen](docs/images/move-up.png) |
| **Instance settings** | **Sign in** |
| ![Mockup of the settings of an instance: a memory slider, the window size, and rarer options one step deeper](docs/images/instance-settings.png) | ![Mockup of the sign-in screen: one button that opens Microsoft's page in the browser](docs/images/sign-in.png) |

## Sign-in, game files and privacy

This is how the launcher is designed to work with Microsoft's and Mojang's services. Sign-in is not built yet.

- **Players sign in with their own Microsoft account, on Microsoft's own page in their browser.** The launcher uses the authorization code flow with PKCE as a public client. It never sees the password, and there is no client secret. Signing in with a code on another device is the fallback.
- **It asks for as little as possible:** the `XboxLive.signin` scope, and `offline_access` so that a player stays signed in.
- **Tokens stay on the player's computer,** in memory and in the credential store of the operating system. They are never written to a file or a log, and never sent anywhere except to the Microsoft, Xbox and Minecraft services they belong to. The game itself receives its access token when it starts.
- **The game has to be owned.** The launcher checks the licence of the account, and a released launcher has no way to play without one. Development builds will be able to start the demo mode of the game for automated tests; released builds will not contain that switch.
- **No game files are redistributed.** Everything is downloaded from Mojang's servers to the player's computer and checked against Mojang's hashes.
- **The Minecraft API is used for** the game session, the licence check, the player's profile, and changing the player's own skin and cape. Requests are throttled, and skin changes are never retried automatically.
- **No telemetry by default.** Logs and crash reports stay on the player's computer.

The full rules are in [Security and compliance](docs/knowledge/architecture.md#security-and-compliance).

## Where the project stands

The design is finished and written down, and the foundations are built: the app opens its window with the screens still empty, keeps its data folder in order, downloads and verifies files, and writes a log that holds no secrets. Next come sign-in and playing vanilla Minecraft.

| Milestone | What it brings |
|---|---|
| M0 Foundations (done) | The app shell, verified downloads, safe file storage |
| **M1 Play vanilla** (in progress) | Sign-in, installing and starting any release |
| M2 Fabric, mods and presets | Mods from Modrinth, presets for every game version |
| M3 Packs, modpacks and worlds | Resource packs, shader packs, modpacks, backups, world upgrades |
| M4 Profile, servers and polish | Skins, several accounts, a shared server list |
| M5 Safety net and extras | Going back to an earlier set of mods, finding a broken mod, a screenshot gallery, import from other launchers |
| M6 Ship | Signed installer, updates, macOS and Linux, the final name |

## Building it

You need Windows 11, [Rust](https://rustup.rs) (stable, MSVC), [Node.js](https://nodejs.org) LTS, and the Visual Studio 2022 Build Tools with the C++ tools and a Windows SDK.

```
npm ci
npm run tauri dev
```

The launcher is built with [Tauri 2](https://tauri.app): a core library in Rust that does all the work, and a user interface in React and TypeScript. `bash tools/check.sh`, run in Git Bash, does the format check, the linting and every unit test.

## Documentation

- [Product](docs/knowledge/product.md): what the launcher does, and what was left out on purpose
- [Architecture](docs/knowledge/architecture.md): how it is built, which services it uses, and the security rules
- [Roadmap](docs/knowledge/roadmap.md): the milestones in full
- [All design documents](docs/knowledge/README.md)

## Contact

The launcher is made and published by [Namhto](https://github.com/Namhto). Write to [otenich@gmail.com](mailto:otenich@gmail.com), or [open an issue](https://github.com/Namhto/mc-launcher/issues) for a question or a problem.

## Licence and trademarks

All rights reserved. The source is public to read. Beyond what the terms of GitHub allow, it may not be copied, changed or redistributed without permission.

The name Minecraft and the game itself belong to Mojang and Microsoft. Mods and packs belong to their authors.
