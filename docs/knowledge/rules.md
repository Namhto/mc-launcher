# Rules

Taken on 24 Dec 2026 from the original plan page, which no longer exists. These tables say how the launcher behaves case by case. The acceptance criteria on the Trello cards are written against them.

## Java settings

| Setting | How the player sets it | Where the value comes from | Guard |
|---|---|---|---|
| Memory | A slider in gigabytes, next to how much memory the computer has. It becomes -Xmx. It goes from 0.5 GB to half of the memory of the computer, or to 16 GB when that is more and there are so many. | The instance, else its preset, else the launcher default. With several presets the highest value wins. While the player has set no default, it is a quarter of the memory of the computer, at least 2 GB and at most 4, as Mojang suggests. | Warns when less than 4 GB, or less than half on a small computer, are left for everything else, and below 1 GB, with which the game may not start. |
| Garbage collector | A short list: Automatic, G1, ZGC. Automatic is what Mojang suggests for the version, or else what Java decides. | Same three layers. Of several presets the first one that sets it. | A choice the instance's Java version does not offer is disabled, with the reason: ZGC needs Java 15. One that is set all the same, because the version of the game was not installed yet or because it comes from a preset or the launcher, gives way to the next place that says something, so that the game starts, and the screen names it. |
| Extra options | One option per row, any option allowed. Known ones get a one-line explanation. | Joined from all three: the launcher default's options, then the preset's, then the instance's. An instance can drop an inherited option for itself. One of a preset holds only when it is known to do nothing but tune Java (`only_tunes` in `crates/core/src/java/known.rs`). Any other stays off, and the player who trusts it adds it to the instance itself. | Options the slider or the launcher already sets are marked as ignored, with a link to the slider where that is the right control. So is one that asks for more memory than the slider allows, at the start or as a goal, because Java would not start with it, and one with which Java starts no game, such as `-version`. Another collector can be named here while the list says Automatic; of two places that name one, the more specific one holds, and of two presets the one applied last. Test runs the instance's Java with the options and reports its answer. |
| Owned by the launcher | Not editable. | Class path, native library folder, game directory, and the options from the game's own version description. | Cannot be overridden from a preset or an instance. |
| Options that arrive from outside | In an imported preset, with an instance imported from another launcher, or in the `instance.json` of a folder that somebody copied into the instances by hand (user decision, 29 Dec 2026). | Checked by the launcher: on import, and for a copied folder before a game starts with an option that was not accepted before. Not built yet: until E17-2 the options of a copied folder are used as they stand, and those of any preset that may do more than tune Java stay off. | Options that only tune Java are on at once. One that can load or run other code is named with a warning and stays off until the player turns it on. In a preset, every option that is not known to only tune Java stays off until the player accepts it, also one that runs no code but writes a file, such as `-XX:StartFlightRecording` (user decision, 30 Dec 2026). |

A preset is used on game versions that run on different Java versions, from 8 to 25. That is why options are checked per instance and never rejected in the preset itself. When the Java of an instance does not take one, that is said for this instance, and the player can leave it out there.

### A line of Java options

What a player types or pastes goes into rows like this (`crates/core/src/java/line.rs`, E10-1):

- Each word that begins with a hyphen or `@` begins a row. Words without one belong to the option before them, with the space between them as it was typed: `-Dmy.path=C:/My Folder` is one option.
- Quotes hold a value together and are no part of it, as on a command line: double ones anywhere, single ones around a whole word or value. Before a double quote, backslashes count as they do in Windows, so `"C:\my folder\\"` ends with one backslash. A quote that nothing closes is a sign like any other. Several lines are one, with or without the `\` that ends a line for a console.
- An option whose value stands in a word of its own is joined to it, because Java gets each row as one word: `--add-opens a=b` becomes `--add-opens=a=b`, and `-p x` becomes `--module-path=x`.
- Of a whole launch command only the options of Java are taken. The program before the first option is left out, and so is everything from the class of the game on. In such a command, which has a program or a class path in front, any word without a hyphen that belongs to no option is the class, so a folder with a space needs its quotes there.
- **The sign-in is cut off first.** Before anything is taken apart, the line ends before the first word with `accessToken`, `access_token`, `token:` or `--session` in it, whatever quotes there are. So the token of a pasted command gets into no row and no file.
- An option that was there already moves to the end, because Java listens to the last one. A line without any option is refused with a sentence.

Everything else stays exactly as typed, also what the launcher does not know. The explanations are in `crates/core/src/java/known.rs`. Those of the options that write the sign-in into a file, such as a flight recording or a heap dump, say not to share it, and those that run other code say to use only what one trusts, also where they name a file with more options or another place for classes.

### Trying the options

Java itself says whether it takes the options, not a list in the launcher (`crates/core/src/launch/try_java.rs`, E10-2). It is started with all that the game would get and `-version`, in the folder of the game, and ends at once.

| When | What is tried | What comes of it |
|---|---|---|
| Test on the screen Java options | The options as they are now, each time. It ends when the player leaves the screen or changes the options, or when the instance is deleted. | "Java 25 accepts them.", an option of an older Java that this one makes no use of, or which option is wrong and what helps. |
| Before a launch | The options, when Java has not started with the same ones for this instance since the launcher was opened. Else only whether Java starts. | A launch with options that Java refuses stops at the step "Checking Java", with the same words. |

- **Start once without the extra options** is offered when Java starts as soon as all extra options are left out, also those from a preset or for every instance. Memory and garbage collector stay. Nothing that is set changes, so the next start has them again. When Java refuses these two as well, nothing is offered but the reason.
- What Java says is turned into plain words in `crates/core/src/java/answer.rs`, from answers that were taken from Mojang's Java 8 and 25. A sentence that is not known there is shown as Java wrote it. The log has the beginning of the answer, up to 1000 characters.
- Not tried are the options for a debugger, because Java would wait for it, and `-XX:+AlwaysPreTouch`, which would fill all the memory. Options with a place that only a launch knows are left out as well.
- A test runs the code that an option such as `-javaagent` brings, as the game would. So an option from outside that was not accepted yet (E17-2) stays out of the test too.

## Preset or modpack

|  | Preset | Modpack |
|---|---|---|
| What it holds | A list of projects, with no versions and no files: mods, data packs, resource packs and shader packs. Optional Java settings. | Exact files with hashes, one game version, one loader version, and settings files (`overrides`). |
| Game version | Any. Builds are looked up when it is applied. | The one it was built for. |
| Where it lands | Applied to an existing or new instance, next to the player's own mods and packs. | Always a new instance, linked to the pack. |
| Updates | Each mod and pack updates on its own, within the game version. | The pack author publishes a new version. The launcher shows the difference and keeps settings the player changed. |
| File format | One small JSON file of the launcher's own. | Modrinth's `.mrpack`, an open and documented format. |
| Use it to | Carry favourite mods across game versions. | Play a finished, tuned set, or hand an exact setup to a friend. |

Read on 24 Dec 2026: Modrinth lists 122 Fabric modpacks for 26.4.1. The most downloaded one, Fabulously Optimized 16.1.0-alpha.2, holds 43 files (41 mods, 2 resource packs, 43.3 MB), all from `cdn.modrinth.com`, plus 50 settings files, and asks for Fabric Loader 0.20.1.

## Which instances show a server

| Server | Scope | What the launcher does |
|---|---|---|
| A large network that accepts many versions | Every instance | Writes it into the server list of each instance when that instance starts. |
| A community server on one version | The instances on that version | Chooses them from the version the server reports. Until the launcher can ask (E16-4), a new server starts on every instance. The player can change the choice. |
| A modded server | The instance with the matching mods | Same as above. The hint only knows the game version, so the player picks the instance. |
| A server added inside the game | That instance only | Reads it back when the game exits and offers Share to show it in more instances. |

Minecraft keeps its server list in `servers.dat` in the game directory, so without this feature every instance would have its own list. The file stays in each instance folder and is rewritten only while the game is closed. A copied instance keeps working on its own.

## Moving up to a new game version

| What comes along | How | When it is not ready |
|---|---|---|
| Mods | Looked up again by project for the new version, from the instance's presets and its own additions. | Listed and left out. The launcher tells the player when a build appears (E17-1). |
| Resource and shader packs | Copied, with the compatibility hint for the new version. | Copied anyway and marked. The game decides whether it loads them. |
| Game settings | Copied by group: controls, video, sound, language, accessibility, chat. The game updates older values on first start. | To an older version, only the keys that version knows are written. |
| Worlds | Each chosen world is upgraded as a copy, after a backup. | The warnings of the world rules below apply, for example that a copy cannot go back across 26.1. |
| Servers | Servers shown in every instance follow by themselves. Others are offered one by one, with the version the server reports. | A server that reports the old version stays with the old instance. |
| The old instance | Not changed. It shows a link to the new one. | It stays playable for as long as the player keeps it. |

Minecraft writes a version number into `options.txt` and uses it to update old settings. A file from a newer version can make an older game reset its settings, which is why settings are copied key by key and never as a whole file.

## Import on first run

| Found | What is read | What it becomes |
|---|---|---|
| Official launcher | One game folder shared by all versions: worlds, settings, server list, packs, screenshots, mods. | One instance per game version that has worlds. Each world goes to the version it was last saved in. |
| Prism Launcher, MultiMC | Instance folders with their game version, loader and game directory. | One instance each, for vanilla and Fabric. Other loaders are listed as not importable. |
| Modrinth App | Its instance folders. | One instance each, same limits. Mods are matched by hash, so they keep their update checks. |
| Accounts and sign-in data | Never read. | The player signs in to this launcher once, with Microsoft. |

Everything is copied and the other launcher's folder is never changed. Default locations of the official game folder: `%APPDATA%\.minecraft` on Windows, `~/Library/Application Support/minecraft` on macOS, `~/.minecraft` on Linux.

## Where a data pack goes

| Situation | Where the launcher puts it | Which worlds get it |
|---|---|---|
| Fabric instance, and the project also ships as a Fabric file | In the mods folder, as a mod. The Data packs tab still lists it. | Every world of the instance, new ones included. |
| Fabric instance, data pack form only | In the instance's folder for data packs. | The worlds the player picks. The pack is copied into each one. |
| Vanilla instance | In the instance's folder for data packs. | The worlds the player picks. |
| A new world made in the game | The launcher cannot reach the game's own screen. The Data packs tab says so and opens the folder, so that packs can be dragged in. | After the game exits, the launcher offers the instance's other packs for the new world. |
| A world generation pack and an existing world | Added or removed only after a warning and a backup. | Best added when the world is created. |
| World upgrade and move up | In the copy, a pack with a build for the new version is replaced by it. | A pack without one is left out or kept, as the player chooses. |

Minecraft reads data packs from `saves/<world>/datapacks` and has no folder shared by all worlds. A broken pack makes the game offer Safe Mode, which turns every data pack off. Read on 24 Dec 2026: Modrinth lists 1,162 data pack projects for 26.4.1, and Terralith 3.0.0 ships there both as a data pack and as a Fabric file.

## Packs for another version

A resource pack is made for one or more pack formats, and each version of the game takes one (E11-4, `packs/made_for.rs`). The launcher compares the two and says what it means. It never turns a pack off for that, and its switch works like any other.

| The pack | Status | What the row says |
|---|---|---|
| Has the format of the game, or does not say its formats | As usual | What the pack says about itself |
| Is for older versions | May miss textures | The newest release that it is made for |
| Is for versions that are far behind | Too old | The same, and that it can be turned on all the same |
| Is for newer versions | May miss textures | The oldest release that it is made for |

- **The format of the game** stands in the `version.json` of its client since 1.14. For a version that is not installed yet, and for those before, the launcher has a table of all releases, which also says for which release a pack is. A snapshot that is not installed has no format, and nothing is said then.
- **Far behind** is more than two years between the release of the pack and the version of the instance, by the days in Mojang's list of versions, or 1.13 between them, because that version gave the textures of blocks and items other names. Browse packs marks a pack for another version by the same rule, by the version that its newest build is for.
- An update comes before the hint: the newer build may be for this version.
- The versions 1.6.1 to 1.6.4 use one pack at a time and write that down in another way. The tab has no switch and no order there, and says that the pack is chosen in the game, as Browse packs does. A new pack is only put into the folder.

## Mods that do not fit

Checked before each launch of an instance with Fabric (E8-9), for the mods that are on. The Logs screen names each finding in a sentence with buttons, the best help first. Of all mods with the same ID the loader takes one that fits, whether it is a file in the folder or packed into another mod, so something is wrong only when none of them will do. Each ID of a file in the folder, its own or one that it stands for (`provides`), has to come from exactly one mod that is taken, and one that is packed is there only with its host. So a file with an ID that nothing else has is always taken, the others with one of its IDs go, and what is wrong with it stops the game. The check tries the choices until nothing is wrong with one, 500 steps and three seconds at most. When it ends before it has tried them all, only what is wrong in every choice is a finding. When no choice will do and nothing is wrong with the mods of the one it took, the two mods that are in each other's way are named. There are 100 findings at most, and those that stop the game come first.

| What is wrong | How it is known | What the launcher offers |
|---|---|---|
| A needed mod is missing | An ID in `depends` that no mod has, provides or has packed into it. All mods that need the same one are one finding. | Install, when its project is known. Turn off the mods that need it. |
| A needed mod is turned off | The same, and a file that is off has the ID | Turn it on. Turn off the mods that need it. |
| A needed mod has another version, or Fabric API has no such part | `depends` allows none of the versions that are there | Choose another version of the needed mod, when the lockfile knows it (E8-12), or turn off or remove the mod that asks |
| Two mods do not run together | `breaks` of one names the other, in every version that is there. One that is only packed into another does not count, because the loader leaves it out. Or both have the same ID, and neither can be left out. | Turn off either |
| The mod is for another version of Minecraft | `minecraft` in `depends` or `breaks`. For a release only: the versions of snapshots have an order that only the loader knows. | Turn off or remove it |
| The mod is for another version of Fabric Loader | `fabricloader` in the same two | Turn off or remove it, or choose another version in the settings |
| A mod is there twice, or one stands for another | Two files have the same ID, or one provides that of the other | Remove the one that does not fit the game or the other mods, else the older one. When nothing tells them apart, either. |

The last row does not stop the game as a rule: the loader takes one of the two. It does when each of two files of a mod has an ID that the other does not have. So the launch goes on, and the step and the finding below it say it. Every other one stops the launch, with Start anyway beside Try again, because what a mod says of itself can be wrong. A mod for servers only is not checked itself, and counts as there for the others. What Fabric Loader 0.20.1 did with 45 sets of mods is a table in the tests of `content/faults.rs`, and with 420 random ones the check agreed in all but three. Two cases that stop the game are not found: two mods that need versions of one library that rule each other out, and a packed library that is needed and has something wrong with it other than the version of the game or the loader.

## Importing a world

User decision, 28 Dec 2026. Built in E12-9, unless a row names another story.

| Situation | What is filled in | What else the player can choose |
|---|---|---|
| There is a vanilla instance with the version of the world | That one. The one played last, when there are several. | A new one, or under More options another instance. |
| There is none, or only one with mods | A new instance with that version. | The one with mods, whose mods then act on the world. |
| The import began on the Worlds tab of an instance | That instance, when it has the same version and no mods. Otherwise the rows above. | The newer instance: its choice says that Minecraft converts the world for good. |
| The world has blocks or items of Fabric mods (E12-10) | A new instance with Fabric, and these mods from Modrinth. | Without the mods, or an instance with that version. |
| The world needs Forge or NeoForge (E12-10) | A new instance without mods, and a warning that what the mods added is lost. | An instance with that version. With M7 this is the same as for Fabric. |
| The player imported an older version of the world before (E12-11) | Beside the old one, with (1) after its name. In its place, when the old one was never played: the old one is then a backup. | The other of the two. |
| The new version of that world needs a newer game (E12-11) | Another instance, by the rows above. The old world stays where it is. | |
| It is the same file again (E12-11) | As for an older version, and the launcher says that it is the same file. | |
| The world is from before 1.9 and does not name its version | 1.8.9, then the rows above. | Another version, under More options. |
| The name of the new instance is taken | The name with (1), and a problem below it that says so. | Replace it instead. That asks first, with the name to type when the old instance has a world in it. The old instance goes to the recycle bin when the new one is complete. When the recycle bin cannot take it, both stay and the new one keeps (1). |
| The instance has a world of that name (E12-4) | Both stay, and the new one gets (1). | |

A newer game version is under More options, with the sentence that Minecraft converts the world for good, and the table then counts for that version. An older version is never offered.

Two worlds are versions of one another when they share the seed and at least one map file, or the seed and the name. The same seed alone is not enough.

When a world was opened with Fabric and has nothing of a mod in it, nothing is said about mods.

A world is refused, with what to do, when it is packed as `.rar`, damaged, too large for the disk, or for Bedrock Edition, when the file has no world in it, and when a path in the file leads out of its folder. Bedrock worlds come later, after a trial with the converter Chunker (E22-5). Until then the refusal points to it.

## Moving a world to another instance

| Target instance is on | Result | What the launcher does |
|---|---|---|
| The same game version | Plain copy | Copies the world. Warns when content mods of the source instance are missing in the target. |
| A newer version | Upgrade by copy | Backs up, copies, and lets Minecraft convert on first load. The source world stays as it was. |
| A newer version across 26.1 | Upgrade by copy, one-way | Same steps, with a warning that the copy cannot be opened in the old version again, because 26.1 changed the save layout on disk. |
| An older version | Refused | Explains that Minecraft cannot open a world saved by a newer version. |
| A vanilla instance, from a modded one | Allowed with a strong warning | Lists the content mods whose blocks and items would be lost. Offers a Fabric target instead. |

Versions are compared by the world's `DataVersion` from `level.dat` and the data version of the target game version, with the release date from Mojang's manifest as a fallback.

