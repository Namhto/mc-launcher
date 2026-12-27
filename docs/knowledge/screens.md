# Screens

Taken on 24 Dec 2026 from the original plan page, which no longer exists. Look and wording rules are in `ui-conventions.md`.

The mockups are on a design canvas, one artboard per screen: [Minecraft launcher mockups](https://claude.ai/artifact/W3kZBFa1xtfV9jHRxhYFLJ). On the artboards, the More options sections and the More menus can be clicked open; everything else is static. The data on them (instances, mods, servers, versions) is example data.

## The first five minutes

1. **Sign in.** One button opens the Microsoft page in the browser. The launcher shows one line of progress.
2. **Bring things over, if there is something to bring.** When another launcher is found, everything that can come over is already ticked. One button copies it, another skips it.
3. **Instances.** The latest release is there, ready. No version, loader or Java has to be chosen.
4. **Play.** The game and the Java it needs are downloaded, then the game starts. The log stays out of the way unless the start fails.
5. **Later.** Mods, modpacks and servers are each one click from the Instances screen, and each new instance starts from filled-in answers.

## What each screen shows first

| Screen | Shown first | One step deeper |
|---|---|---|
| Sign in | One button and one line of progress, in the whole window without the sidebar. The account item of the sidebar leads there while nobody is signed in, and Not now leads back; a sign-in that is going on goes on, and Cancel stops it. "Use a code on another device" is a link beside the button, also while the launcher waits for the browser; the card then shows the code and the address, with Cancel and Copy the code. While a sign-in goes on, the closed section "What is MC Launcher doing?" names its step and lists the four of them. It opens by itself when a step fails, and marks that step. At the end the card welcomes the player by name. The player stays signed in, also after a restart. When the sign-in could not be kept, a message says so. | Where the sign-in is kept, as a line below the steps. |
| Instances | Each instance with its name, version, Play and Manage. Vanilla or Fabric, how many mods and worlds, and how it stands: not installed yet, on its way, a download that did not finish, a game that did not start or that ended with an error (the logs say why), for how long its game has run (then Logs is in the place of Play), or when it was played last. Search by name, and a filter by Vanilla or Fabric. A folder that cannot be used is a card with the reason and Delete. While nobody is signed in, Play cannot be pressed, and one line above the cards says why and leads to the sign-in. The hours in total come with E18-5, and what is new for its mods with E8-5. | Duplicate, move up, open folder and delete, in the instance's More menu. |
| New instance | Latest release, vanilla or with mods, the preset to start from, the name. | Other versions and snapshots under Another version: a list with a search and a filter by kind, which begins with the releases; a search that finds nothing there says how many of another kind there are. Without a network the list from before is shown, with a quiet line that says when it was last updated, and Try again. The name goes with the version until the player types one. Under More options: the loader version (with mods, E7-3), the game settings (E14-2), the memory (E6-7) and the folder name. Create begins the download at once and leads back to Instances. |
| Instance tabs | Mods, Resource packs, Shader packs, Worlds, Settings. Each tab appears with its story; so far there is Settings. | History, Logs, Find the broken mod, Move up, Duplicate, Open folder and Delete under More. So far there are Logs, Duplicate, which asks for a name and whether the worlds come along, and Delete, which asks once and wants the name typed when there are worlds. |
| Instance: logs | The steps of the last launch, how each stands, and for one that failed the reason and what helps: Sign in while nobody is signed in, else Try again. It opens by itself when a launch fails. The log of the game comes beside the steps with E6-4. | The launch command, below or beside the steps, without the token and the class path. |
| Instance: mods | Each mod with what it does, its status and a switch. Update all. | Presets, the update check, versions and sources, and the mods folder in More. Details, another version and Remove in each row's menu. |
| Add mods | Search, categories, Install. | Client or server and beta builds under More options. |
| Presets | A tick for each game version an entry is ready for. | Version numbers, export and copy as text in More. Builds, Java settings and where the preset is used under More options. |
| Apply preset | Four lines that say what will happen, and the one decision to take. | The full list with versions, sizes and results. |
| Modpacks | What is inside, the name, Install. | Pack version, loader, settings files and Save as a preset under More options. |
| Resource packs | Order, name, status and a switch. | Versions, Add a file and Copy from another instance in More. |
| Worlds | Play and Back up for each world. | Upgrade a copy, copy to another instance, data packs, export, show in folder, details and delete in each row's menu. Restore on each backup. |
| Instance: settings | Memory, game window, name. The first version (E5-4) has the window, the name and the game version, and the memory comes with E6-7. | Java options, loader version, change of game version, copy of game settings and the file check ("Check game files") under More options. The file check is there; the others come with E10-1, E7-3, E14-5 and E14-2. |
| Servers | The list with each server's own icon and Join. A new server is shown in the instances it fits. | Every instance, or Choose instances myself. A filter shows the servers of one instance. |
| Settings | Language, theme, what happens when a game starts, memory, window size, storage, and Copy diagnostics under "When something goes wrong" until E19-1 finds its final place. The first version (E2-3) has what happens when a game starts, Copy diagnostics, and the data folder under More options. E3-5 adds the section Account, with who is signed in, whether their session was not renewed (E3-6: in the line of the section when nobody has to do anything, and as the Problem of the screen when the player has to or when the sign-in is over), and Sign out, until the Account screen comes (E15-1). | Java runtimes (E4-5: version, versions of the game, and Installed or Not needed yet; how many instances use each comes with the instances), default Java options, backups and history, game settings kept in step, the data folder, safety switches and Always show more options, all under More options. |
| First-run import | Everything that can come over, already ticked. | The choice per instance, and Look in another folder. |
| Help after a crash | The likely cause in one sentence and one action. | Going back, Find the broken mod, the file check and memory under More options. The log lines and the crash report sit beside it. |
| Task tray | What is running, with progress and Cancel. What failed, with Retry. The button that opens it is in the sidebar only while there is a task to show. | Finished tasks further down the same list. |
| Instance from a modpack | The player's own changes first, then the mods of the pack. One banner when the pack has an update. | Update the modpack and Detach from the modpack in More. |
| Update a modpack | Five lines that say what changes and what is kept, and one button. | The pack version and the choice per changed settings file under More options. |
| World details | Name, game mode, difficulty, cheats, seed, data packs, backups. | Upgrade, copy, export, show in folder and delete in More. |
| Empty lists | One sentence that says what the list is for, and one button. | Nothing. There is no tour. |

## All screens

The key is the artboard name: the mockup of `Main` is at `<canvas link>#artboard-Main`, and its source in the canvas is `project/Main.dc.html`. The stories are those whose card links to the mockup, as read from the board on 24 Dec 2026; a story's own card is the place to check.

| Screen | Key | What it shows | Stories | Mockup |
|---|---|---|---|---|
| Sign in | `SignIn` | Browser sign-in with one line of progress. The four steps and the code fallback sit one step deeper. No note says that a failed step is shown, because the steps open by themselves then (user decision, 26 Dec 2026). | E3-1 E3-2 E3-3 E3-4 E3-5 E3-6 | [open](https://claude.ai/artifact/W3kZBFa1xtfV9jHRxhYFLJ#artboard-SignIn) |
| Instances on first start | `FirstStart` | Right after sign-in: the latest release with one Play button, and where to go next. | E6-9 | [open](https://claude.ai/artifact/W3kZBFa1xtfV9jHRxhYFLJ#artboard-FirstStart) |
| Instances | `Main` | All instances as cards with version, loader, counts and state. | E5-3 | [open](https://claude.ai/artifact/W3kZBFa1xtfV9jHRxhYFLJ#artboard-Main) |
| New instance | `NewInstance` | Three choices, already filled in. The rest sits under More options. | E4-1 E5-2 E7-2 E9-7 E14-2 | [open](https://claude.ai/artifact/W3kZBFa1xtfV9jHRxhYFLJ#artboard-NewInstance) |
| Logs | `Console` | Pre-launch steps, the live log and the launch command with the token hidden. | E6-2 E6-4 | [open](https://claude.ai/artifact/W3kZBFa1xtfV9jHRxhYFLJ#artboard-Console) |
| Help after a crash | `CrashHelp` | The likely cause with one suggested action, the last log lines and the crash report. | E18-4 | [open](https://claude.ai/artifact/W3kZBFa1xtfV9jHRxhYFLJ#artboard-CrashHelp) |
| Task tray | `Tasks` | Running, failed and finished tasks, with progress, Cancel and Retry. | E1-5 | [open](https://claude.ai/artifact/W3kZBFa1xtfV9jHRxhYFLJ#artboard-Tasks) |
| Instance: settings | `InstanceSettings` | Memory, game window and name first. Java options and the rest under More options. | E5-4 E6-7 | [open](https://claude.ai/artifact/W3kZBFa1xtfV9jHRxhYFLJ#artboard-InstanceSettings) |
| Instance: Java options | `InstanceJava` | The deeper screen behind Settings: garbage collector, Java choice, extra Java options with their source, and what will run. | E10-1 E10-2 E10-3 E18-1 | [open](https://claude.ai/artifact/W3kZBFa1xtfV9jHRxhYFLJ#artboard-InstanceJava) |
| Instance: mods | `InstanceMods` | Installed mods with what each does, updates, on and off. The rest is in More. | E8-5 E8-6 E8-8 E9-3 | [open](https://claude.ai/artifact/W3kZBFa1xtfV9jHRxhYFLJ#artboard-InstanceMods) |
| Instance: mods, from a modpack | `PackInstanceMods` | What belongs to the pack, what the player added or turned off, and the pack update. | E13-5 | [open](https://claude.ai/artifact/W3kZBFa1xtfV9jHRxhYFLJ#artboard-PackInstanceMods) |
| Add mods | `BrowseMods` | Modrinth search limited to builds for this instance. | E8-2 E8-3 | [open](https://claude.ai/artifact/W3kZBFa1xtfV9jHRxhYFLJ#artboard-BrowseMods) |
| Presets | `Presets` | Preset list and the compatibility matrix per game version. | E9-2 E9-6 E10-4 E17-2 E23-1 | [open](https://claude.ai/artifact/W3kZBFa1xtfV9jHRxhYFLJ#artboard-Presets) |
| Apply preset | `ApplyPreset` | The install plan: ready, beta only, added, skipped, with the total size. | E9-4 E9-5 | [open](https://claude.ai/artifact/W3kZBFa1xtfV9jHRxhYFLJ#artboard-ApplyPreset) |
| Modpacks | `Modpacks` | Modrinth modpacks for Fabric, and the review before one is installed as a new instance. | E13-2 E13-3 E13-4 E17-4 | [open](https://claude.ai/artifact/W3kZBFa1xtfV9jHRxhYFLJ#artboard-Modpacks) |
| Update a modpack | `ModpackUpdate` | The plan for a newer pack version: what changes, what is kept, what will happen. | E17-3 | [open](https://claude.ai/artifact/W3kZBFa1xtfV9jHRxhYFLJ#artboard-ModpackUpdate) |
| Instance: resource packs | `ResourcePacks` | Packs of one instance with priority order and compatibility hints. | E11-1 E11-3 E11-4 E11-8 | [open](https://claude.ai/artifact/W3kZBFa1xtfV9jHRxhYFLJ#artboard-ResourcePacks) |
| Instance: shader packs | `ShaderPacks` | A vanilla instance: why Iris is needed and the one-step set-up. | E11-5 E11-6 E11-7 | [open](https://claude.ai/artifact/W3kZBFa1xtfV9jHRxhYFLJ#artboard-ShaderPacks) |
| Empty lists | `EmptyStates` | What an empty list says: one sentence and one button, on every list. | E8-11 | [open](https://claude.ai/artifact/W3kZBFa1xtfV9jHRxhYFLJ#artboard-EmptyStates) |
| Instance: worlds | `Worlds` | Worlds of one instance with saved-in version, backups and actions. | E12-1 E12-2 E12-4 E12-7 E12-8 | [open](https://claude.ai/artifact/W3kZBFa1xtfV9jHRxhYFLJ#artboard-Worlds) |
| World details | `WorldDetails` | Name, game mode, difficulty, seed, data packs and backups of one world. | E18-6 | [open](https://claude.ai/artifact/W3kZBFa1xtfV9jHRxhYFLJ#artboard-WorldDetails) |
| Upgrade world | `UpgradeWorld` | Choose a target instance, see what will happen and what cannot be undone. | E12-5 E12-6 E23-6 | [open](https://claude.ai/artifact/W3kZBFa1xtfV9jHRxhYFLJ#artboard-UpgradeWorld) |
| Instance: data packs | `DataPacks` | The data pack shelf of an instance and the worlds each pack is used in. | E23-2 E23-3 E23-4 E23-5 | [open](https://claude.ai/artifact/W3kZBFa1xtfV9jHRxhYFLJ#artboard-DataPacks) |
| Account and skin | `Account` | Profile, accounts on this computer, skin preview, saved skins, cape. | E15-1 E15-2 E15-3 E15-4 E15-5 E15-7 | [open](https://claude.ai/artifact/W3kZBFa1xtfV9jHRxhYFLJ#artboard-Account) |
| Servers | `Servers` | One server list, with the instances each server is shown in and a version hint. | E16-3 E16-4 E16-5 | [open](https://claude.ai/artifact/W3kZBFa1xtfV9jHRxhYFLJ#artboard-Servers) |
| Settings | `Settings` | General, game defaults and storage. Java runtimes and the rarer switches under More options. | E2-3 E3-5 E4-5 E18-2 E18-3 E19-1 E19-2 E19-6 E21-4 | [open](https://claude.ai/artifact/W3kZBFa1xtfV9jHRxhYFLJ#artboard-Settings) |
| Move up to a new game version | `MoveUp` | What is ready for the new version, what comes along, and what will happen. | E14-3 E14-4 E17-5 | [open](https://claude.ai/artifact/W3kZBFa1xtfV9jHRxhYFLJ#artboard-MoveUp) |
| Instance: history | `History` | Every change to an instance's mods and packs, and going back to an earlier point. | E20-2 | [open](https://claude.ai/artifact/W3kZBFa1xtfV9jHRxhYFLJ#artboard-History) |
| Find the broken mod | `FindBrokenMod` | Guided rounds that narrow a crash down to one mod. | E20-4 | [open](https://claude.ai/artifact/W3kZBFa1xtfV9jHRxhYFLJ#artboard-FindBrokenMod) |
| Screenshots | `Screenshots` | One gallery for the screenshots of every instance. | E21-2 | [open](https://claude.ai/artifact/W3kZBFa1xtfV9jHRxhYFLJ#artboard-Screenshots) |
| First-run import | `Import` | What was found in other launchers and what would be created from it. | E22-4 | [open](https://claude.ai/artifact/W3kZBFa1xtfV9jHRxhYFLJ#artboard-Import) |
