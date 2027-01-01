# Data model: files on disk

Taken on 24 Dec 2026 from the original plan page, which no longer exists. The examples show the intended shape; the schema is fixed by the stories that implement each file.

Rules that hold for every file: JSON files sit beside the data they describe, carry a `schema` number, and are written atomically. Anything under `shared/` and `cache/` can be deleted and is downloaded again. Tokens never appear in any file that the launcher writes. What Java writes when it crashes itself can hold one until the launcher has seen to it: `java-crash.raw`, or `hs_err_pid<number>.log` where Java cannot write that one ("When Java itself crashes" in `architecture.md`).

## Data folder

On Windows it is `%LOCALAPPDATA%\io.github.namhto.mc-launcher-data`: on this computer only, outside the parts of the profile that Windows or OneDrive copies elsewhere. The web view keeps its own files in the folder `io.github.namhto.mc-launcher` beside it. The uninstaller removes that one when the player ticks "Delete the application data", so the data folder is not in it and worlds survive an uninstall (user decision, 25 Dec 2026). macOS and Linux use the same place in the local data folder of the user (E25-3 looks at that again). `MC_LAUNCHER_DATA` in the environment names another folder, with its full path; the end-to-end tests use it. Moving the folder from the settings is story E19-2.

```
<data folder>/
├─ launcher.lock          locked while a launcher runs
├─ launcher.pid           the process that holds the lock
├─ launcher.json          settings
├─ accounts.json          IDs and names, no tokens
├─ servers.json           server book with scopes
├─ shared/                read-only, verified by hash
│  ├─ versions/26.4.1/    26.4.1.json, 26.4.1.jar; installed.json once every file is there
│  ├─ versions/fabric-loader-0.20.1-26.4.1/
│  ├─ libraries/          Maven layout
│  ├─ assets/             indexes/, objects/ by hash, log_configs/, virtual/ for old versions
│  └─ java/java-runtime-epsilon/windows-x64/
│                          25.0.5.1-1/ and 25.0.5.1-1.json, its list of files; installed.json
├─ cache/                 HTTP answers, icons, downloads
│  ├─ versions.json       Mojang's list of game versions
│  ├─ java-runtimes.json  Mojang's list of Java runtimes, asked for again after a day
│  ├─ fabric-games.json   the game versions that Fabric supports, asked for again after half an hour
│  ├─ fabric-loaders.json the versions of Fabric's loader, likewise
│  ├─ fabric/             launch profiles of Fabric, fabric-loader-0.20.1-26.4.1.json
│  ├─ preset-builds.json  what Modrinth has for the mods of the presets, asked for again after an hour
│  ├─ downloads/          unfinished downloads, <hash>.part
│  ├─ icons/              small pictures of mods, one for each project
│  ├─ mods/               the files of a change to the mods until all of them are there
│  ├─ packs/              packs that are being added, until all of them are there
│  ├─ worlds/             a backup or a world until all of it is there
│  └─ copies/             a copy of an instance while it is made
├─ logs/                  launcher.log, and the full ones launcher.1.log to launcher.3.log
├─ presets/vanilla-essentials.json
└─ instances/
   └─ fabric-performance/
      ├─ instance.json
      ├─ content.lock.json
      ├─ history/         earlier mod sets; so far the files that the last update replaced
      ├─ datapacks/       data packs, before they go into worlds
      ├─ backups/         world backups, "Oakridge, 2026-12-31 18.05.09.zip"
      ├─ natives/         native code of the launch
      ├─ running.json     the process of the game that runs
      ├─ java-crash.log   what Java wrote when it crashed last, without secrets
      ├─ java-crash.raw   the same with the token, until the launcher has filtered and deleted it
      └─ .minecraft/      the game directory
         ├─ mods/  resourcepacks/  shaderpacks/
         ├─ saves/  config/  options.txt
         ├─ servers.dat   written before each start
         └─ logs/  crash-reports/  screenshots/
```

The first run creates the folders down to `versions/`, `libraries/`, `indexes/`, `objects/`, `java/`, `cache/`, `logs/`, `presets/` and `instances/`. A file appears when something is first saved in it.

Deleting `shared/` or `cache/` loses nothing: both are downloaded again. `logs/` holds the launcher's own log and can be deleted too; the log of a game is in its instance. Deleting an instance folder removes that instance and nothing else.

`cache/downloads/` appears with the first download. A file in it is a download that is not complete, named after the first 40 digits of the hash that is expected of it (of the SHA-512 when there is one). It becomes a file elsewhere in the data folder by a rename, once it is complete and has been checked, so nothing that is half there or unchecked is ever in `shared/` or in an instance. A file left there by a download that failed, or by a launcher that was ended, is taken up by the next try for the same content. A cancelled download removes its file, also the one an earlier try left when it is cancelled before it begins; only a file that another download is writing at that moment is left to that download. A failed task that the player dismisses leaves its file here, and so does a download that failed while it was being cancelled: nothing points at such a file until the same content is asked for again. Cleaning up the shared store (story E18-2) removes the ones that nobody took up.

`cache/mods/` has a folder for each mod that is being added, with its file and those of the mods it needs (`crates/core/src/store/aside.rs`). They move into the instance when all of them are there and checked. The folder goes with the end of the task, and the next start removes what a launcher left that was ended meanwhile, here, in `cache/worlds/` and in `cache/copies/`.

`cache/icons/` has the icon of each project that was in a list, as its source sent it (`crates/core/src/content/icons.rs`). The name of the file is the SHA-1 of the ID of the project, because two IDs can differ in small and capital letters alone. An empty file says that the project has no icon that can be used. The time of the file is when the source was last asked; after a week it is asked again.

`shared/assets/` has the index of the assets under its name (`indexes/36.json`), each asset once under its SHA-1 (`objects/0c/0ce67b…`), and the files that tell the game how to write its log (`log_configs/client-1.21.2.xml`). Versions from 13w24a to 13w48b, such as 1.6.4 and 1.7.2, look for the assets under their names, so a launch copies them into `virtual/legacy/`. Earlier ones, such as 1.5.2, look for them in the folder of the game: there a launch copies them into `.minecraft/resources/`, and leaves a file alone that is there already, because in an instance it is the player's.

`shared/java/<runtime>/<platform>/` has a folder for each build of a Java, and beside it the list of its files as Mojang published it. `installed.json` names the build in use, with the address, size and SHA-1 of its list. A newer build gets a folder of its own, because a running game keeps the files of its Java open; the older folder stays until the shared store is cleaned up (E18-2).

`instances/<id>/running.json` has the number of the process of the running game and the time of its start in seconds since 1970 (`crates/core/src/launch/running.rs`). When there is no such process any more, or another one has the number, the game does not run. A copy of the instance leaves the file out.

`instances/<id>/natives/` has the native code of the launch. For a version before 1.19 the launcher unpacks it from the archives in `shared/libraries/`; a later version unpacks its own there. Each launch empties the folder first, a copy of the instance leaves it out, and it can be deleted while the game does not run.

## How JSON files are read and written

The `store` module does this for every JSON file of the launcher.

- **Writing.** The content goes to a temporary file beside the target (`launcher.json.tmp`), is flushed to the disk, and is renamed over the target. After a crash or a power cut the file has its old or its new content. A leftover temporary file is overwritten by the next write.
- **Schema.** `schema` is the version of the format of that one file. The type in Rust says which one it writes and how a file of each earlier format becomes the next. Reading migrates in memory; the file changes with the next write.
- **A file from a newer launcher** is refused with a sentence that says so, and **a damaged file** is refused too. Neither is touched, so nothing is lost by opening it. Where the launcher has to go on without the content, as with `launcher.json`, the damaged file is renamed to `launcher.json.damaged` before a new one is written.
- **One launcher at a time** uses a data folder. It holds a lock on `launcher.lock`, which the system releases when the process ends, however it ends. A second launcher brings the window of the first to the front and ends.

## cache/versions.json

Mojang's list of game versions as the launcher last got it (`crates/core/src/meta/versions.rs`): `etag`, `updated` (when Mojang last said that this is the list, in seconds since 1970), `latest` (the ID of the latest release) and `versions`, the newest first, each with `id`, `kind` (`release`, `snapshot` or `old`), `released` (seconds since 1970), and the `url` and `sha1` of its description. A damaged one is fetched again, and so is one from a newer launcher, because nothing in it is the player's.

## cache/preset-builds.json

What Modrinth said about the builds of the mods in the presets (`crates/core/src/preset/matrix.rs`), for the table on the screen of a preset: `projects`, by the ID of the project, each with `updated` (seconds since 1970), the `loader` and the `games` that it was asked for, and `builds`, the newest first, or `null` when Modrinth does not have the project any more. `packs` is about resource packs and shader packs: `updated`, the build that the preset names (`named`), and in `comes` for each of the `games` the build that would come, with its version, its stage, whether it is for that version of the game, and the newest one that it is for. A build has its `id`, `version`, `stage` and those of the `games` that it is for. One that cannot be read is made anew.

## cache/fabric-games.json, cache/fabric-loaders.json and cache/fabric/

What Fabric Meta says (`crates/core/src/loader/fabric.rs`). The two lists have `updated`, the moment they were fetched, in seconds since 1970, and `games`, the IDs of the game versions that Fabric supports, or `loaders`, the newest first, each with `version` and `stable`. A profile in `cache/fabric/` is byte for byte as it was published, under its own ID and without a `schema` number. One that cannot be read is fetched again.

## shared/versions/<id>/<id>.json

The description of a version, byte for byte as it was published (`crates/core/src/meta/description/kept.rs`). The file has no `schema` number, because it is not the launcher's. Mojang's is checked against the SHA-1 in `cache/versions.json` each time it is read, and fetched again when it differs. When that list is missing, Mojang is asked for it first. Only while Mojang gives no list, or cannot be reached for a newer file, is the file used unchecked, with a line in the log. The version that a mod loader makes is in the same place under its own ID, such as `fabric-loader-0.20.1-26.4.1`, and names the version it builds on in `inheritsFrom`. It is Fabric's profile with one thing more: a `sha1` and a `size` for each library that has none there. One that is damaged is made anew from the profile. What the launcher reads in such a file is in `architecture.md` under "The description of a version".

`installed.json` beside it says that every file of the version is in the store, with its libraries, its assets and its Java. An install and a file check write it at their end, and they remove it as soon as they find that a file is missing. It is there so that the Instances screen does not have to read thousands of files to say that an instance is installed. Nobody relies on it to start a game: every launch looks at the files themselves.

## launcher.json

The settings of the launcher as a whole (`crates/core/src/settings.rs`).

```
{
  "schema": 2,
  "whenGameStarts": "keepOpen",
  "gameWindow": "maximised",
  "java": { "memoryMb": 4096 },
  "layout": "cards",
  "searchWorldNames": true,
  "keptBackups": 5,
  "collapsedSidebar": false,
  "firstSignIn": { "instance": "minecraft-26-4-1" }
}
```

- `whenGameStarts` is `keepOpen`, `minimise` or `close`. A launcher that went down for a game comes back only when that breaks; one that closed does not come back (user decision, 29 Dec 2026). The game start of story E6-3 follows it.
- `gameWindow` is the window of every game whose instance sets none of its own: `maximised`, which is the usual one (user decision, 29 Dec 2026), `fullScreen`, or a `size` such as `{ "size": { "width": 1280, "height": 720 } }`. Up to schema 1 the usual one was 1280 x 720, and every file had it without a choice of the player, so it is dropped when such a file is read. The Settings screen gets a control for it with E19-1.
- `java` is what holds for every instance that sets nothing else, with the same values as `java` in `instance.json`. The Settings screen sets `memoryMb` (E6-7).
- `layout` is `cards` or `list`: how the Instances screen shows the instances (E26-8).
- `searchWorldNames` is whether the search of that screen looks at the names of the worlds too (E26-9). It is `true` without a value.
- `keptBackups` is how many backups of each world are kept (E12-2). `null` keeps all of them. It is `5` without a value.
- `collapsedSidebar` is whether the sidebar shows signs alone (E26-12). It is `false` without a value. The size of the window never changes it.
- `firstSignIn` is there once somebody has signed in. `instance` is the ID of the instance that was made for them (E6-9), or `null` when there was one already. With it no other is made, also when that one is deleted.
- A setting that the file does not have has its usual value, so a story that adds one does not change the schema. The price is accepted: when a player goes back to an older launcher and changes a setting there, the settings that launcher does not know are lost, and a value it does not know makes the file a damaged one for it.
- The file appears with the first sign-in or the first change, whichever comes first. For whoever is signed in from before E6-9 that is the next start. It is read whenever the settings are asked for.
- When it is damaged, cannot be read or comes from a newer launcher, the usual settings hold and the Settings screen says why. A change then puts a damaged file aside and begins a new one. In the other two cases the change is refused, because the file may be in order.

## accounts.json

The accounts that are signed in on this computer (`crates/core/src/auth/kept.rs`). Their tokens are in the credential store of the system, each under the ID of its account.

```
{
  "schema": 1,
  "accounts": [
    { "id": "986dec87b7ec47ff89ff033fdb95c4b5",
      "name": "PixelMarten",
      "face": ["#c99a72", "…"] }
  ]
}
```

- `id` is the ID of the player, 32 hexadecimal digits. The screens do not show it.
- `face` has the 64 colours of the front of the head, row by row, or is null for the plain silhouette. It is here so that the face is there at a start, also without the internet.
- `signedOut` is true for an account whose token may still be in the store although it is not signed in: its token could not be deleted, or a new sign-in is just being kept. Such an entry has the ID only, with an empty name. No start signs it in, and each start tries to delete the token and then the entry. Otherwise the field is not there.
- There is one signed-in account at most until E15-7, which adds which one is in use.
- A damaged one is not put aside: the next sign-in replaces it. It holds nothing that the player would miss, and their name would stay in the copy after a sign-out.
- The file appears with the first sign-in. After a sign-out the account is no longer in it.

## instance.json

A folder below `instances/` with this file in it is an instance (`crates/core/src/instance.rs`). The name of the folder is its ID, and nothing else keeps a list of them: whatever the player does to the folders by hand, a copy, a new name or a deletion, is what the launcher shows at the next look. It looks whenever the Instances screen opens and whenever the player comes back to the window.

- **The ID** of a new instance is made from its name: the letters and digits in small and without accents (`ß` is `ss`, `ø` is `o`), with hyphens between the words, 40 signs at most before a number that follows. A name without any becomes `instance`. When something has that name already, or Windows keeps it for a device, a number follows: `survival-2`. The player can type another ID on New instance, which has to be made of the same signs and to be free. A new name for the instance changes `name` alone, and the folder keeps its ID.
- **The file is written last**, after the folder and its `.minecraft`, so whatever has one is whole.
- **What the launcher does not know is left alone**: files and folders beside the instances and inside them, and a folder without this file. An instance whose file is damaged or from a newer launcher is on the screen with the name of its folder and the reason, with Open folder and Delete, and nobody touches it unasked.
- `name` has 60 letters at most. So far the launcher writes `name`, `game` (E5-1), `loader` (E7-2) and `colour` (E26-8), and `java.memoryMb` when the player set it on New instance (E26-7), and reads `lastPlayed` as well (E5-3), and the player sets `name` and `window` (E5-4), `java.memoryMb` (E6-7), `loader` (E7-3, E7-4), `java.extraArgs` and `java.droppedArgs` (E10-1), `java.gc` (E10-3), and `presets` with a preset that is applied (E9-5), and a launch reads `java` (E6-6); the rest below comes with the stories that use it.
- `window` is as `gameWindow` in `launcher.json`. Without it the game has the window that is set there.
- **A change writes one value** and leaves every other as it is, also a member of the file that this launcher does not know. Inside `game` and `loader` only what is listed here is kept.
- **A copy** (`instance/copy.rs`) is made in `cache/copies/` and gets its place among the instances by a rename, when all of it is there. A copy that is cancelled or fails is removed, and the next start removes what a launcher left that was ended meanwhile. It has everything of its original but `lastPlayed` and `colour`, and without its worlds neither `saves/` nor `backups/`. A link to another folder is left out, and the task says so: through it the copy and its original would change the same files.
- **Deleting** puts the folder into the recycle bin of the system. What the system cannot put there, as when it is larger than the bin may hold, stays where it is: nothing is deleted for good. While there is a world in it, the core wants the name of the instance as the player typed it, or the name of the folder when `instance.json` cannot be read. While the instance is being copied it is not deleted. A download or a check of files that still ran for it is cancelled, and the folder goes only when that has come to rest.
- `lastPlayed` is when the game was started last, in seconds since 1970. E6-3 writes it.
- `worldMods` has the IDs of the mods that added something to worlds when the game was started last from here (E12-3). It is missing when there were none. A copy of the instance has it when the worlds come along.
- `colour` is the colour of its picture (`instance/colour.rs`): `violet`, `green`, `blue`, `yellow`, `copper`, `red` or `grey` (E26-8). A new instance and a copy get the one that the fewest instances have, and of several the first in this order. An instance without it, from before E26-8, keeps the colour that goes with the name of its folder, and so does one whose value this launcher does not know, which stays in the file.
- **Counted at each look**, and in no file: the worlds are the folders of `saves/` with a `level.dat` or a `level.dat_old` in them, as the game lists them, and the mods are the files of `mods/` that end in `.jar` or, switched off, in `.jar.disabled`. The packs are the zip files of `resourcepacks/` and `shaderpacks/` and their folders with a `pack.mcmeta` or a `shaders` folder in them.
- **Without a loader no mod is on.** Removing Fabric takes `loader` out of the file and touches nothing else (E7-4). The mods keep their names, because the game itself does not look into `mods/`. So with Fabric again each mod is on or off as it was before.
- **The worlds** (`crates/core/src/world.rs`) are read when somebody searches or opens the Worlds tab, because that opens the `level.dat` of each. It is the format NBT, packed with gzip, and all that matters is in the compound `Data`: `LevelName`, `GameType`, `LastPlayed` in milliseconds, `DataVersion`, `Version.Name`, and `hardcore`, which stands in `difficulty_settings` from 26.1 on. A reader of our own (`world/level.rs`) passes over everything else, unpacks 64 MB at most and goes 512 levels deep at most, and keeps nothing. Signs that colour a name are taken out. When the name cannot be read, as while the game saves the file, or there is none, the name of the folder stands in.
- **Both layouts of a world** have `level.dat` and `icon.png`, the picture that the game takes, in the same place. Version 26.1 moved the areas and the players into other folders. The size counts every file, wherever it lies, and leaves out what a link leads to.
- **A backup of a world** (`world/backup.rs`) is a zip with the folder of the world in it, so a player can also unpack it by hand. It has everything but `session.lock` and what a link leads to. The name of the file has the folder and the moment, and is for people only. What the launcher goes by is the comment of the archive, a line of JSON: `mcLauncherBackup` (1), `folder`, `name`, `seed`, `made` in milliseconds and `reason`, which is `player`, `beforeDelete`, `beforeRestore`, `beforeOtherVersion` or `beforeModsGone`. `state` is the SHA-512 of the `level.dat` in it, or of `level.dat_old` where that is missing: the game writes the file anew whenever it saves the world, so it tells one state from every other one. A backup from before E12-3 has none. A zip without it, or with another number than 1, is not listed. A reason that this launcher does not know shows as a backup without one. The backup belongs to the world with the same folder and the same seed; when there is none, its world was deleted. Where a seed is not known, the folder alone decides. The seed is `RandomSeed` or `WorldGenSettings.seed` in `level.dat`, and in worlds of newer versions it stands in `data/minecraft/world_gen_settings.dat`.

```
{
  "schema": 1,
  "name": "Fabric Performance",
  "game": { "version": "26.4.1", "type": "release" },
  "lastPlayed": 1798293600,
  "worldMods": ["create", "waystones"],
  "colour": "violet",
  "window": "fullScreen",
  "loader": { "kind": "fabric", "version": "0.20.1" },
  "java": {
    "mode": "managed",
    "memoryMb": 6144,
    "gc": null,
    "extraArgs": ["-Dfile.encoding=UTF-8"],
    "droppedArgs": ["-XX:+AlwaysPreTouch"]
  },
  "presets": ["vanilla-essentials"],
  "pack": null
}
```

In `java`, a missing or null value means "follow the preset, then the launcher default". A `memoryMb` below 512 counts as 512, where the slider begins, because Java does not start with none. `gc` is `automatic`, `g1` or `zgc`. `droppedArgs` lists the options of a preset or of the launcher that this instance does without, each as it is written there. `mode` is not read yet. `presets` has the IDs of the presets that were applied, the last one at the end; the file of one can be gone. `pack` names the modpack and version an instance was installed from. So far the launcher only reads whether it is there, for the filter Modpack; E13 writes it.

## presets/vanilla-essentials.json

```
{
  "schema": 1,
  "name": "Vanilla+ essentials",
  "loader": "fabric",
  "builds": "release",
  "java": { "memoryMb": 4096,
    "extraArgs": ["-XX:+AlwaysPreTouch"] },
  "entries": [
    { "source": "modrinth", "project": "P7dR8mSH",
      "slug": "fabric-api" },
    { "source": "modrinth", "project": "AANobbMI",
      "slug": "sodium", "version": "Q5eO2uNw" },
    { "source": "modrinth", "project": "YL57xq9U",
      "slug": "iris", "optional": true },
    { "source": "modrinth", "project": "OCf6QSF2",
      "slug": "show-player-health", "kind": "datapack" },
    { "source": "modrinth", "project": "HVnmMxH1",
      "slug": "complementary-reimagined", "kind": "shaderpack" }
  ]
}
```

A preset names projects and holds no files (`crates/core/src/preset.rs`). The name of the file without its ending is the ID of the preset. It is made of the name like the folder of an instance, and it stays when the player gives another name.

- `builds` is the least finished build that is taken without a question: `release`, `beta` or `alpha`. Without it, it is `release`.
- `project` is the ID at the source. `slug` is the name in the address of its page, for a person who reads the file; the launcher goes by the ID, and the field can be missing.
- `optional` is `true` when the player decides about the entry each time the preset is applied. Otherwise it is missing.
- `version` is the ID of one build at the source, to which the entry is pinned. Without it the newest build that fits is taken.
- An entry is a mod unless it says `"kind": "datapack"`, `"resourcepack"` or `"shaderpack"`. A preset has no modpacks. The order of the entries counts for packs: of the resource packs the first one wins, as in the list of an instance, and of the shader packs the first one is in use. Files name the kinds `mod`, `modpack`, `resourcepack`, `shaderpack` and `datapack`.
- `name` has 60 characters at most, on one line; the rest is cut off. A preset from before 31 Dec 2026 can have a `description`. The launcher shows it nowhere and keeps it in the file, like every field that it does not know.
- `java` is optional, and so is each field in it: `memoryMb`, `gc` and `extraArgs`, with the same meaning as in `instance.json`. Without one, an instance follows its next preset or the launcher default. A preset has 100 options at most. One with more, or with a `gc` that the launcher does not know, is damaged for it. What else is in the block stays as it is. An instance reads the block at every start and keeps no copy of it. So when the preset is deleted or damaged, the next one or the launcher default holds, and the log of the launcher names a damaged one. A new preset does not get the ID of a deleted one that an instance still names.
- A field that the launcher does not know stays when it writes the file. A source, a loader or a kind that it does not know, or an ID that could not be one, makes the file damaged for it. A project that is there twice as the same kind counts once, as it stands there first. A file with more than 1000 entries is damaged as well, because a screen and Modrinth would be busy with it for minutes.

## content.lock.json, one entry

The file has a `schema` number, 1 at first, and the list `content` with an entry for each file that the launcher has put into the instance, or that the player has put there and Modrinth knows (`crates/core/src/content/lock.rs`). An instance with none of these has no such file.

```
{
  "kind": "mod",
  "source": "modrinth",
  "project": "AANobbMI",
  "version": "Q5eO2uNw",
  "name": "Sodium",
  "versionName": "mc26.4-0.9.4-fabric",
  "stage": "release",
  "file": "mods/sodium-fabric-0.9.4+mc26.4.jar",
  "size": 2228088,
  "sha512": "…",
  "reason": { "type": "preset", "id": "vanilla-essentials" },
  "enabled": true
}
```

- `project` and `version` are the IDs at the source, `name` and `versionName` are for the player.
- `stage` is how finished the build is: `release`, `beta` or `alpha`. It is missing in a file from before E8-8, and then nobody says it.
- `file` is the place in `.minecraft`, for a mod the one while it is on. With `enabled` false the file has `.disabled` behind its name.
- `reason` has a `type`, and an `id` where one is needed. Written so far: `user` for a mod that the player chose or put there, `dependency` with the project of the mod that needs it, the first one when several do, and `preset` with the ID of the preset that it came with. A resource pack or a shader pack always has `user`. A file in `mods/`, `resourcepacks/` or `shaderpacks/` that Modrinth does not know has no entry (E8-7).
- **A resource pack** has the `kind` `resourcepack` and a `file` in `resourcepacks/` (E11-2). Its `enabled` is always `true`: which packs are on, and in which order, says the `options.txt` of the game alone. It has no place in `lastUpdate`. **A shader pack** is the same with the `kind` `shaderpack` and a `file` in `shaderpacks/` (E11-5); which one is in use says `config/iris.properties` alone, in `shaderPack` and `enableShaders`. Mods and packs change the file side by side, so whoever writes the one kind reads the file again and keeps the other as it is there by then.
- `pinned` is `true` when the player has chosen this version of a mod (E8-12): no update takes its place. Otherwise it is missing.
- A field that the launcher does not know stays when it writes the file. A reason, a source or a kind that it does not know makes the file damaged for it, so the story that adds one to a released launcher raises `schema`. A place outside `mods/`, outside `resourcepacks/` for a resource pack or outside `shaderpacks/` for a shader pack, or a hash that is none makes the file damaged.
- A point of the mod history (E20) takes `content`, and from `instance.json` the presets and the mod loader, because applying a preset changes those as well (user decision, 31 Dec 2026). Of the lockfile it takes nothing else. `waiting` and `lastUpdate` belong to the moment and would be out of date when the player goes back (user decision, 29 Dec 2026).
- Beside `content` stands `lastUpdate` as long as the player can go back from an update (E8-5): `at` in seconds since 1970, `folder` with the name of the folder in `history/` that has the replaced files, `mods` with the entry from before and the SHA-512 of the new file (`now`) for each updated mod, `brought` with the SHA-512 of the mods that came along, `own` with those of them that count as the player's own from the start, as Iris for the shader packs of a preset, so that going back takes them out all the same, `turnedOn` with those of the mods that were off and that an updated one needs, `gaveWay` with the files that were turned off because a build that fits took their place (`file` with its name, `sha512`, and `before` with the entry when there was one), and `chosen`, which is `true` when the player has chosen the version and missing otherwise. After a preset was applied (E9-5) it also has `removed` with the entries of the mods that went away, whose files are in the same folder, and `preset`: its `id` and `name`, `before` with the presets that the instance had until then, `adopted` with the libraries that came for another mod before and belong to the preset now, each with that mod, `held` with the mods that were there and that no update changes since then, because the preset names their version, and `addedLoader` with the version of Fabric Loader that the preset brought into a Vanilla instance (E9-9), missing otherwise. The next update, chosen version or applied preset takes its place.
- `waiting` stands there while something that the player did with the mods waits for the end of the game (E8-6): for each mod its `file`, the name in `mods/` as it is now, its `sha512`, and `change`, which is `turnOn`, `turnOff` or `remove`.
- `waitingPacks` is the same for resource packs (E11-3), in the order in which it is done: `file`, the name in `resourcepacks/`, `change`, `kind` with `shader` for a shader pack, which is missing otherwise, and `stamp` with the time and the size of the file, because a pack can be too large to be read each time. Another file with the name is left alone.

The reason is what lets the launcher remove a library when nothing needs it any more, and never remove a mod the player added.
