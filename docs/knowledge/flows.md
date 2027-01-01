# Flows

Taken on 24 Dec 2026 from the original plan page, which no longer exists. Each flow is the order of steps the core follows. The modules that own the steps are in `architecture.md`.

## Sign in

1. **Microsoft.** The system browser opens the authorize page for personal accounts with PKCE and scope `XboxLive.signin offline_access`. The launcher receives the code on a loopback port, checks the `state` value and exchanges the code together with the PKCE verifier. Cancel, a refusal on Microsoft's page and 15 minutes without an answer all lead back to the sign-in screen, which says what happened. A player whose browser does not come back asks for a code instead, before or during the wait: the launcher shows it with the address, the player types it there on any device, and the launcher asks Microsoft until it is used, refused or too old. The steps after this one are the same.
2. **Xbox Live.** The Microsoft token is exchanged at `user.auth.xboxlive.com` for an Xbox Live token and a user hash.
3. **XSTS.** That token is exchanged at `xsts.auth.xboxlive.com` for the Minecraft relying party. Its error codes become plain messages, for example a child account that an adult must add to a family.
4. **Minecraft.** `login_with_xbox` at `api.minecraftservices.com` returns the game access token, valid for 24 hours. A step that fails is named on the screen with what to do about it.
5. **Licence and profile.** `entitlements/license` says whether the account owns the game, and `/minecraft/profile` gives player name, UUID, skins and capes. Without the game, or without a profile, the sign-in ends there and says what to do. The face of the skin comes from `textures.minecraft.net`; the sign-in goes on without it when it does not come.
6. **Keep and renew.** Only the Microsoft refresh token is stored, in the OS credential store. The account is signed in again at the next start, until the player signs out, which deletes the token. At each start of the launcher, and before a game when the game token has less than 6 hours left, the refresh token gives a new Microsoft token and steps 2 to 5 run again silently. Refresh profile on the Account screen does the same at any time, however long the token is still good. Without an answer, for example with no network, the player stays signed in, can start single-player, and reads that the session was not renewed. The next launch tries it again, whatever time the game token has left. When Microsoft refuses the refresh token, or the account no longer owns the game, the player is signed out and asked to sign in again. The instances are not touched.

## Create an instance

1. **Fill in.** The screen has the latest release, Vanilla and a name made of the two. The core says which folder an instance of that name would get. There is also a preset to start from, "No preset" at first; one with mods brings Modded along. Once one is chosen, the screen says what it gives for the version, which is the plan of "Apply a preset to a game version" for an instance that is not there yet (`Core::plan_new_instance`). Create does not wait for it.
2. **Create.** The core makes `instances/<id>/` with `.minecraft` and writes `instance.json` last. A folder that is there already is never used. Then the Instances screen is open, with the new one in view and the keyboard on its name. With Modded and no preset, Add mods is open in its place. With a preset that has mods or Java settings, the plan is made for the new instance (`src/presets/applyAtOnce.ts`, E9-9). When nothing in it is to be decided or read (every mod is ready or a library, no conflict, no option that stays off), it is installed at once, also when the player has left the screen, and the mods of the instance are open. Otherwise the screen "Apply preset" is open for the new instance and this preset (E9-7): nothing of the preset is in the instance before the player presses Install there, and Cancel leaves the instance without it.
3. **Download.** The core starts the install of the version as a task, and the player is back on Instances, or looks at the preset meanwhile. The mods can be installed while the game is on its way or after it: neither waits for the other, and the game cannot be started before both are done. The instance stays when the download fails or is cancelled.

## Import a world

Decided on 28 Dec 2026, built in E12-4 and E12-9 to E12-11. "Importing a world" in `rules.md` says what is filled in.

1. **Give it the file.** The player drops a zip file or a folder on the window (a screen that takes files of its own, such as a skin, keeps them), or presses Import a world and chooses one. A file dialog of Windows takes files or folders, never both, so the first screen has a button for each.
2. **Look.** The core finds the worlds in it, however deep they lie, and reads the name, picture, mode, size, version and mods of each. Nothing is added yet. A file that cannot be imported is refused on the first screen, with what to do.
3. **Place.** One screen shows the world and where it goes, already filled in. With several worlds it comes once for each, after a list with ticks, and the player can go back.
4. **Copy.** After the last screen the core makes new instances where they are needed, unpacks each world to the side and gives it its place when it is complete. The game is downloaded meanwhile. A copy that fails or is cancelled leaves neither its world nor a new instance made for it behind, and the other worlds stay. When only the download of the game fails, world and instance stay, as in "Create an instance". The file is never changed.
5. **Play.** For one world the Worlds tab of its instance opens at once and shows how far the copy is. For several, a list does. Play is there as soon as a world is ready.

## Back up, restore and delete a world

1. **Whether it can be done now.** Not while the game of the instance starts or runs, while the instance is copied, or while the same is done to another of its worlds. From 1.16 on the game holds `session.lock` of a world that it has open, also when it was started elsewhere. The launcher then says that the world is open, and does nothing. It holds that file itself while it packs, so that no game opens the world meanwhile.
2. **Back up.** The world is packed in `cache/worlds/`, and the archive is on the disk for good before it moves into `backups/`. When the task is cancelled or fails, nothing is left of it. A world with a name in it that could not be restored, such as one with a dot at its end, is refused before anything happens.
3. **Keep the limit.** Then the oldest backups of this world that are more than the settings allow are removed for good. The new one and the one that the player has just restored stay, whatever their dates, and so do those of other worlds.
4. **Restore as a new world.** The archive is unpacked in `cache/worlds/`. When all of it is there and is a world, it moves into `saves/`, under its old folder or, when that is taken, with (1) after it, as the game does it.
5. **Restore in place.** The archive is unpacked first, and the checksum of each file compared, so that a damaged one changes nothing. Then the world that is there gets a backup with the reason `beforeRestore`, and the two change places. When that fails, the old one goes back.
6. **Delete a world.** It gets a backup with the reason `beforeDelete`, and goes when that is on the disk. The Worlds tab lists it then below the worlds, with Restore. Without a backup nothing is deleted.

## The backups that nobody has to think of

A game changes some worlds for good as soon as it opens them. Play gives those a backup first (`world/risk.rs`, E12-3). The launcher does not know which world the player will open, so it is about all that the game would change.

1. **Another version saved it.** The game turns a world of an older version into one of its own, and there is no way back. A world of a newer version is no safer. Which version saved a world is known as on the Worlds tab, and from `level.dat_old` where `level.dat` is of no use. A world from before 1.9 does not say its version, so one that somebody puts into another instance from before 1.9 has no backup. The reason of the backup is `beforeOtherVersion`.
2. **A mod is gone that had added something to it.** The game takes the blocks, items and creatures of a mod out of a world that it opens without that mod. So each start writes down which mods add something to worlds (`worldMods` in `instance.json`), and the next one compares them by their IDs with the mods that are on. When one of them is gone, every world of the instance gets a backup with the reason `beforeModsGone`. It does not matter how the mod went: turned off, removed, by a preset, by going back, with the whole loader, or by hand in the folder. Removing a mod changes no world yet, so it makes no backup, and a player who turns it on again before the next start has none. Nothing is compared before the first start that writes this down, which an instance from before E12-3 still has ahead.
3. **Once for each state.** A backup says which state of the world it has. A world whose state now is in one of its backups gets no other, whoever made that one. So a world that is never opened does not fill the disk.
4. **Just before the game.** The step stands between the check of Java and the start of the game, and only when there is a world to back up. It can be cancelled, and the limit of the settings holds.
5. **When it does not work**, the game does not start. The step names the world and the reason, and the other worlds that have no backup either: three by name, then how many more. The log has the reasons. The rest have theirs all the same. Try again is there, and "Start without a backup" for one start. The step then says that there are worlds without one, and the mods that are gone stay written down, so that the next start makes the backups.

## Install and launch

1. **Resolve.** For an instance with Fabric, make its version in the shared store when it is missing or damaged. Read the version description, layer the one of Fabric over it when there is one, and evaluate its rules for this OS and architecture.
2. **Plan.** List the client jar, libraries, assets, log configuration and Java runtime. Skip every file already present with the right hash.
3. **Download and verify.** Fetch in parallel. A file enters the shared store only after its hash matches.
4. **Check.** Instance not already running, session fresh, the mods fit each other, the game and the loader (`rules.md`, "Mods that do not fit"), game files whole (steps 1 to 3 again, which fetch what is missing), Java starts with the options of the instance (`rules.md`, "Trying the options"). A file that the player took out of the mods folder by hand is no finding by itself, only when another mod needs it. The Logs screen shows each check as a step until the game runs.
5. **Compose.** Build the class path and the Java and game options, with `--gameDir` set to the instance's `.minecraft` folder (`Launcher::command`). A version from before 13w49a (so 1.7.2 and older) gets its assets laid out under their names first (`Core::lay_out_assets`).
6. **Run and watch.** Start Java, stream the log to the Logs screen with the token removed, record the exit code and point to the crash report when there is one. The window of the game opens maximised, unless the player chose another size ("The window of the game" in `architecture.md`). The window of the launcher stays, goes down or closes, as the setting says, and the game goes on without it. One that went down comes back when the game ends with an error. Stop ends the game with all its processes after a question.

## Add a mod

1. The player presses Install on a row of Add mods. The core works out what comes along, through the whole chain, and what of it is there already.
2. The row says what comes along ("Comes with Fabric API") before anything is fetched. When two mods do not go together, or a needed mod has only a beta, no build that fits, or is gone, a question says so, with "Install anyway" and Cancel. Otherwise nothing is asked. A needed mod that has no build at all for the loader is left out without a word: one file can be for several loaders, and names what it needs with each of them (Zoomify names a library for Forge). A library that is there for another game version gives way to the build that fits: it is turned off, the row says so, and while the game runs the player is asked to close it first. So does one that lies beside a build that fits, when both are on. It stays when no build fits, and so does the mod itself when it is there already (user decision, 31 Dec 2026). On the Mods tab the row of the old file says that another version of the mod is on in its place. That goes by the ID that both files name, because the lockfile has only the one that is on.
3. All files are fetched into a folder in the cache and checked there. Then they move into the mods folder at once, and the lockfile says what came and why. A failure or Cancel leaves the instance as it was.
4. The button shows how far it is, and says Installed at the end. A failure stands in the row, and Install can be pressed again.

## Update mods

1. The Mods tab of an instance says which mods have a newer build, and above them how many there are. "Check for updates now" in its More menu asks Modrinth at once. The screen Instances asks for one instance after the other and says on each card and row how many there are (E8-16). What it was told holds for five minutes, or until a task of that instance ends or it has another number of mods, and what the tab Mods is told holds there too. When both ask the same at once, Modrinth is asked once. It asks when it opens and stops at the first one for which Modrinth cannot be reached.
2. The player chooses "Update this mod" in the menu of a row, or presses Update all. One mod brings the newer builds of what it needs along. The row or the button shows how far it is, and Cancel is in the task tray.
3. The new files are fetched and checked in the cache. Then the old ones move into `history/`, the new ones into the mods folder, and the lockfile is written. A failure or Cancel leaves the instance as it was.
4. The tab says what was updated, and which mods stayed as they were because their newer build does not fit the others. Their rows go on saying it, and they are not offered with the others again until something about the mods changes.
5. Above the mods stands what was just updated, and later when the last update was and what it changed, with Go back beside it (E8-16). One press puts the files from before back, and the answer stands in the same place. After that, or after the next update, there is nothing to go back to.

Neither begins while the game of the instance starts or runs.

## Choose another version of a mod

1. The player chooses "Choose another version" in the menu of a mod that Modrinth knows, or "Choose another version of ..." beside a finding on the Logs screen that another mod needs another one.
2. The dialog lists the versions for this game version and loader, the newest first. The installed one is chosen at first; the player can also stay on that one.
3. The launcher looks whether the version fits the other mods, for which it fetches the files into the cache. The player can leave meanwhile, which ends that. When the version may not work, or would stop something that works now, a question says why, with "Use it anyway" and the way back to the versions.
4. The version comes as an update does, with what it needs. A failure or Cancel leaves the instance as it was, and Go back takes it back.
5. The mod stays on that version, and its row says so. "Let it be updated again" in its menu ends that.

It does not begin while the game of the instance starts or runs.

## Put a file into the mods folder by hand

1. The player puts a file into the folder. The Mods tab lists it when the player comes back to the window, as "Added by hand". The ID and the version that it says it has are in its details.
2. Modrinth is asked about all files at once. A file that it knows gets its name, joins the lockfile and is offered updates like any other mod.
3. One that it does not know stays "Added by hand", and so does a second build of a mod that is there already. It can be turned off, on and removed, and no update touches it.

## Add a resource pack from Modrinth

1. The player presses Browse packs on the Resource packs tab. The list has the packs with a build for the version of the instance, and with "Packs for other versions too" also the others, each with the version that its newest build is for, and with "Too old" when that is far behind.
2. Install takes the build for this version, the most finished and then the newest, or without one the same of all builds (`best` in `crates/core/src/content/packs/find.rs`). The list has looked at the builds by the same rule, so what a row says is what comes.
3. The file is fetched into `cache/packs/`, checked, and moved into `resourcepacks` of this instance. No file is replaced: another one with its name leaves the new pack the next free name. Then the lockfile says what came. When it cannot, the file goes away again. A game that runs is no hindrance.
4. The button shows how far it is, and says Installed at the end. A failure stands in the row.

What a pack needs is not fetched: a few packs name a mod, which a Vanilla instance could not use.

The Shader packs tab does the same, with `shaderpacks` ("What is different for a shader pack").

## Update resource packs

1. The Resource packs tab says which packs have a newer build for the version of the game, as the Mods tab does. The player updates one of them, or all.
2. All new files are fetched and checked aside. Then each takes the place of the one before, and the lockfile is written. When a step fails, everything is as before.
3. The new file mostly has another name, by which the game would not know it. So the names in `options.txt` change with it, and the pack stays on and in its place, whatever version the new file is for (`packs/options.rs`). Old versions do not write that file in UTF-8, so only the names are touched, and new ones are written with plain signs alone. When the file cannot be changed, the answer says that the packs have to be turned on again. That is why no update begins while the game starts or runs: it writes that file when it ends.
4. The file from before is not kept, and there is no Go back for packs. Modrinth still has it.

A zip file that the player has put there is known as with mods: when Modrinth knows it, it gets its name, joins the lockfile and is offered updates. Another file of a project that has more than one, such as an extra beside the main pack, stays "Added by hand", because an update would bring the main one in its place.

## Add a resource pack from a file

1. The player presses "Add a file from this computer" on the Resource packs tab, which opens the dialog of Windows for zip files, or drags files onto the window while the tab is open. The app keeps the paths of the files for the core (`src-tauri/src/files.rs`): the page only hears that something is over the window or was dropped, and asks for it to be added to its instance.
2. Each file is looked at before anything is copied (`crates/core/src/content/packs/add.rs`). It is refused, by name and with the reason, when it is no zip file or a folder, cannot be read, has no `pack.mcmeta` at its top, or has a path inside that leads out of its folder: `..` between slashes of either kind, a path from the root, or a drive. Every name that the archive has for a file counts, because it can have three. One whose files share long names, which an honest archive never does, is refused as damaged, so that a small file cannot keep the launcher busy. Nothing is ever unpacked, neither here nor by the game, so this keeps a file away that was made to do harm elsewhere. A pack whose `pack.mcmeta` the launcher cannot make sense of comes in, because the game reads some that the launcher does not, and its row says so.
3. The good files are copied as one task, which can be cancelled, into `cache/packs/`. Each copy is looked at once more in the same way, because the file can have changed since, above all before a Retry. They go into `resourcepacks` when all of them are there, and when one of them finds no place there, none stays. The file of the player stays where it is. A game that runs is no hindrance: it finds the pack when its own list is opened.
4. No file is replaced. The same content under the same name is there already, and the launcher says so. Another content gets the next free name, such as "Fancy (1)". The game looks for `.zip` in small letters only, so the copy has it so.

The tab lists what the game takes for a pack: every `.zip`, and every folder with a `pack.mcmeta`. The name is that of the project for a pack in the lockfile, else that of the file, as in the game. The description and the pack format come from `pack.mcmeta`, in every form that the versions of the game have had: `pack_format`, `supported_formats` (1.20.2 to 1.21.8), and `min_format` with `max_format` (since 1.21.9, which can be numbers like 88.1). The list is read anew when a task ends and when the player comes back to the window. Versions before 1.6 have texture packs in another folder and another form. The launcher does not know them. The versions 1.6.1 to 1.6.4 use one pack at a time, which they name in another line of their options, so there the player chooses it in the game, and the tab says so in the place of the switches. How a pack for another version is marked stands in `rules.md` ("Packs for another version").

## Copy packs from another instance

1. "Copy packs from another instance" in the More menu of the Resource packs tab and of the Shader packs tab opens a question (`src/instances/CopyPacks.tsx`). It offers the other instances that have packs of this kind, the one played last first.
2. The packs of the chosen one are listed (`crates/core/src/content/packs/copy.rs`), those that are on there first. Each is compared with the game version of the instance that would get it. A resource pack says itself what it is made for (`rules.md`, "Packs for another version"). A shader pack does not, so Modrinth is asked which versions that very file is for, and the nearest one is named. Modrinth also says which projects the files are, for both kinds. Without an answer within four seconds the list comes without that. The hint stops nothing. A folder, a damaged file and a pack that is in this instance already, as the same project or as the same file, cannot be ticked, and say why. When two or more can be, one box above them ticks all of these. A line above the list says what becomes of those that are copied. When no pack can be ticked, it says that, and there is no button to copy.
3. The files that the player has ticked are copied as in "Add a resource pack from a file", from its second step on: looked at, copied aside, all or none, and nothing is replaced. They are files of this instance then, and never links, so what becomes of the ones in the other instance changes nothing here.
4. What the lockfile of the other instance says about its packs does not come along, because an instance can come from somebody else. The tab looks for updates when the task has ended, as after every new file, and Modrinth says then what the files are. In the question, its name for a pack is shown only when Modrinth has the file as the same project, or does not answer. So a pack has its name and gets updates from then on.
5. The new packs are turned on as every new pack is. Of shader packs the first of the list is the one in use.

## What is different for a shader pack

The Shader packs tab and Browse shader packs work as described above, with these differences (E11-5). They were read in the source of Iris.

- Iris takes a zip file with a folder `shaders` in it, at whatever depth, and a folder with `shaders` at its top. A zip file without one is refused, or marked when it is in the folder already. The folder `assets/minecraft/shaders` of a resource pack does not count.
- Browse shader packs lists only what Modrinth has for the loader `iris`. The instance need not have Iris: a pack is a file that waits for it, and both screens say that shader packs need the mod.
- A shader pack says nothing about itself and has no picture. The row has its name, with the icon of the project when Modrinth knows it.
- Iris uses one pack at a time and keeps its name in `config/iris.properties`, as `shaderPack`. What the player has set for a pack is in a file beside it, `<name>.zip.txt`. An update gives the pack another name, so both change with it (`packs/iris.rs`), and the pack in use stays the one in use. When the name cannot be changed there, the answer says that the pack has to be turned on again. Settings of a pack that cannot be renamed stay where they are, and the log says so.
- Each pack has a switch, and no place (E11-7). Turning one on writes its name and `enableShaders=true` into that file of this instance, which is made when Iris has not written it yet, and every other pack is off then. Turning that one off writes `enableShaders=false` and leaves the name, so that the key for shaders in the game brings the same pack back. All else in the file stays to the letter. A new pack is turned on as it comes, and of several the first one. With no pack on, the game draws without shaders.
- While the game runs, a choice waits for its end like that of a resource pack. The pack that is on waits to be turned off beside it, so that both rows say what comes, also when it was chosen in the game since. When `config` is a link, the launcher changes nothing in it and says so at once, also while the game runs, because behind it can be the settings of another instance.
- The tab does not say that a shader pack is for another version of the game: the file says nothing about it, and most of them work with more versions than their page names. Browse shader packs says it, where Modrinth knows.
- Remove leaves the settings of the pack where they are, so that they are there again when the pack comes back. While the game runs it waits, as with the other kinds.

## Add what shader packs need

An instance has Iris when it has a loader and Iris is among the mods that are on at the next start of the game: by its project in the lockfile, or by the ID `iris` that the file itself names, so that one put there by hand counts. That asks nobody. Without it the Shader packs tab asks what is missing (E11-6):

1. A Vanilla instance would get Fabric with the loader that Fabric recommends. When Fabric does not support the version of the game, the notice says so and leads to New instance.
2. Iris and what it needs are looked for as in "Add a mod". When Iris or one of the mods it needs has no build for the version, the notice names it and leads to New instance as well. Nothing is offered to add then, because Iris without Sodium does not start.
3. A file of Iris or of a mod it needs counts only when Modrinth has it as a build for this version of the game (`only_fitting` in `content/there.rs`). Another one, as in a folder that was copied, is turned off when the build that fits comes, and an old Iris also when one that fits is there already, and the notice says so before the press. While the game runs it has such a file open, so the player is asked to close it first, before anything is fetched. Add mods does the same with a library when a build fits ("Add a mod").
4. Otherwise the notice says what comes and how much there is to download, and whether other mods are in the folder that would load as well once Fabric is there. Those are all but the Iris that Modrinth knows by its hash and the files that are off and stay off, whatever a file or the lockfile says of itself, because an instance can come from anybody. What has only a beta or an alpha, or does not go with a mod that is there, is said before the press as well, so nothing is asked after it.
5. One press adds all of it as one task, or nothing: the loader goes into `instance.json` together with the lockfile once every file is there, and is taken out again when the lockfile cannot be written. A loader that the player has chosen meanwhile stays. Mods that are there and turned off are turned on.

When Fabric or Modrinth gives no answer, the tab says so once, for this and for the updates of the packs, and one Try again asks for both.

Taking it away is what the player does with any mod, and Fabric goes in the settings.

## Turn a resource pack on or off, order it, or remove it

1. The game keeps in its own `options.txt` which packs are on (`packs/options.rs`). The launcher has no list beside it: each look at the tab reads the file, so what the player does in the game shows there as well.
2. The switch in the row of a pack writes it there. One that is turned on goes to the top and wins, as in the game, and so does a pack that has just come. Of several that come at once the first one wins.
3. The two buttons before the name let a pack change places with the next one above it or below it. The arrow keys do the same while one of them has the keyboard, and the keyboard goes along with the pack. Packs of the game itself and those whose file is gone keep their places in the file, and nobody sees them.
4. Remove in the menu of the row asks first. The file goes into the recycle bin, and the pack out of both files.

While the game runs it would write its own list over that of the launcher. So the switch, Remove and a new pack wait in the lockfile (`waitingPacks`) and are done as the game ends, as with mods. The order stays as it is until then. While an instance starts, a new pack waits as well.

In the file the last pack is the one that wins. The game writes its name with `file/` before it since 1.13, and finds it by the name alone as well. A pack that the launcher turns on stands there twice, as `"a.zip","file/a.zip"`, and once in `incompatibleResourcePacks`, as `"a.zip"`. So each version uses it, and the launcher need not know which formats that version takes:

- The game leaves out a pack that is made for another version, unless the player has agreed to it in `incompatibleResourcePacks`. The first name is there.
- Since 1.13 it also leaves out a pack for its own version whose name is there, once, and takes the name away (`Options.loadSelectedResourcePacks`, read in 1.13 and 26.4.1). The second name then turns the pack on. For the game both are one pack.
- Before 1.13 it knows the pack by the first name alone, and passes over the second.

The launcher shows both names as one pack, and moves and removes them together. No name of the file is ever looked for on the disk, because the folder of a game can come from somebody else and a name can be the address of another computer: only what is in `resourcepacks` counts.

## Turn a mod off or on, or remove it

1. The switch in the row of a mod gives its file another name, or the one from before. The row says "Turned off".
2. Remove in the menu of the row asks first. The question names the mods that need it at the next start, by what their own files say and by what Modrinth says. A mod that has the same packed into it, or finds it in another one that stays, is not named. The question offers to remove the libraries as well that nothing else needs. They are chosen from the start, unless a mod is there that Modrinth does not know and that may need one of them.
3. The files go into the recycle bin and their entries out of the lockfile. The row that comes next gets the keyboard.

While the game of the instance runs nothing happens to the files. The row says "Turned off once the game has ended", and Keep it takes a removal back. As the game ends it is done.

## Bring the mods back from the lockfile

1. Every mod of the lockfile is missing whose file is not there, neither by its hash nor by its name. A file that the player has put in the place of one stays.
2. The source is asked for the address of each by its SHA-512. When it does not have one of them any more, the task names it and nothing is brought.
3. They are fetched, checked and moved in as when a mod is added, turned on or off as the lockfile says.

No screen begins this yet. It is there for going back in the history (E20-2).

## Save the mods of an instance as a preset

1. Look at the files in the mods folder and at the lockfile, without asking anybody (`content/portable.rs`). What goes in is each mod that is there, is on, or will be once the game has ended, and that the player chose, or that came with another preset.
2. Left out are the libraries that came because a mod needs them, since they are worked out again when the preset is applied. One that the player keeps on a chosen version goes in all the same. Left out are also the mods that are turned off, and the files that have no entry in the lockfile, because a preset names projects of Modrinth. The question before says so, with the names, and also names the libraries that came with a mod that is not in the preset. The lockfile knows only the first mod that needed one, so the question does not say that nothing in the preset needs it.
3. A mod that the player keeps on a chosen version gets that build as its `version` in the preset. The others take the newest build that fits.
4. The packs that Modrinth knows come along when the player ticks that: the resource packs that are on, in the order in which they win, and all shader packs, the one in use first, because only one can be on. A preset that the player asks for on a pack tab has the packs alone, also when the instance has mods that wait for Fabric, because it would bring Fabric to every instance that it is applied to. Files that the launcher does not know and resource packs that are off are named. An instance without a mod for the preset can be saved for its packs alone. As for the mods, the lockfile says which project a file is, so an instance from somebody else can name another one: the plan of the preset then shows that project by its own name before anything comes.
5. Look again when the player saves, so what is in the folder by then counts. Ask Modrinth for the names of the pages for 3 seconds at most, which can fail without harm, and write the file. The question cannot be left meanwhile. When nothing can go in, or the name cannot be used, nobody is asked and nothing is saved.

## For which game versions a preset is ready

1. The columns are the versions of the player's instances, the newest first, in the order of Mojang's list as it is in the cache. A version that the list does not have comes last. What cannot be the name of a version is left out, because an instance can come from somebody else and all versions stand in one question. There are fifty at most. A version that Fabric does not support stays as a column that says so, is not asked for and counts nothing. An instance that has the loader shows that it is there. Without an instance there are no columns.
2. What Modrinth said before is in `cache/preset-builds.json` and is shown at once, however old it is (`crates/core/src/preset/matrix.rs`).
3. Modrinth is asked about each mod whose answer is more than an hour old, or does not cover all of the versions: one question for each, for all versions together. Eight are asked about at once, and none after those when Modrinth does not answer, or when the player has gone on to another preset. A mod without an answer keeps the old one and takes nothing from the others. An answer that nobody has asked for again in thirty days goes the next time another preset gets one.
4. A cell is ready when a build comes without a question: one that is as finished as the preset asks for, or the one that the preset names. Otherwise it says how finished the best one is, that there is none yet, or that Modrinth does not have the mod any more. The build is chosen as in step 2 of "Apply a preset to a game version".
5. The last row counts the mods that are ready. It says nothing for a version as long as one mod is not known. Libraries are not looked at: they are part of the plan. Data packs do not count until E23.
6. A resource pack or a shader pack comes in any case, so there is no row that counts them. Its cell is ready when it has a build for the version, and otherwise says which version its newest build is for. The answers are kept beside those for the mods.

## Apply a preset to a game version

Steps 1 to 5 are the plan (`crates/core/src/preset/plan.rs`). They change nothing. `Core::plan_preset_on` works it out for a new instance (`Core::plan_new_instance` in the words of the screen), `Core::plan_preset` for one that is there.

1. For every entry, ask the source for builds that match the game version and the loader.
2. Take the newest build that is as finished as the preset asks for, which is a release unless it says `beta` or `alpha`. If there are only less finished ones, mark the entry as needing a decision. If nothing exists, mark it unavailable and note the newest game version it does have a build for (by the list of versions that is on the computer: Mojang is not asked, and without a list none is named). An entry with a `version` gets that build, however finished it is; on a game version that this build is not for, it gets the newest one as the others do, and the plan says so. When another mod names a build of an entry, that one comes. It counts as ready as long as the entry has a finished build too; when it has none, the player decides, as for any other. An entry that is gone from the source and one that is not a mod are named as such.
3. Collect the required dependencies of the chosen builds and resolve them the same way, until no new project appears.
4. Report conflicts: two mods that declare each other incompatible, or one project of which two builds that fit are named. The build that the preset names comes then, and else the newer one. A needed mod that cannot be had, or has only a less finished build, is reported too.
5. Compare with what is in the instance:
   - A mod that the player added or put there stays as it is, whatever the preset says about its version. So does a file that Modrinth does not know.
   - A mod that came with a preset or for another mod stays too, except that it gets the version that the preset names when it has another one, also when the player has chosen that other one since. A version that the preset names stays: no update changes it. Newer builds are for "Update all".
   - One that is turned off is turned on, whoever turned it off, because the preset asks for it.
   - A library that is there for another version of the game gives way to the build that fits, as when a mod is added (user decision, 1 Jan 2027). So does an old one beside one that fits, when both are on. The old file is turned off, and the plan names it. It stays when no build fits. A mod that the preset names itself is no library: when it is there, it stays as it is.
   - A mod that came with this preset and is no more in it goes away, with the libraries that nothing else needs. The libraries stay when a file is there that Modrinth does not know, because nobody can say what it needs. A mod stays when another mod needs it, or when another preset that was applied has it.
   - An entry that the player skips stays out, with the libraries that only it needs. When another mod needs the skipped one, it comes all the same, and its line says so. The choice is not kept: the next plan asks again.
   - A mod that the preset names is one of its mods and no library, also when another one needs it.
6. Show the plan. The player can apply it as they see it, and nothing else: with Install the screen gives back a mark that stands for the whole plan, the plan is worked out once more, and when it is another one by now nothing happens and the new one is shown.
7. Fetch and check the files, then move them in, take the old ones out and write the lockfile in one change, as an update does ("Update mods"). Any failure, and Cancel, leaves the instance as it was. The ID of the preset becomes the last one of `presets` in `instance.json`. From then on the instance follows the Java settings of the preset. The plan names those that will hold: not what the instance has itself or gets from another preset, and how many options stay off (`java::Followed`). So a preset can be applied that has nothing but these, and one whose mods are all there already. When the instance has the preset too, there is nothing to press.
8. Go back in the Mods tab undoes it like an update: mods that went away are there again, what came is gone, a file that gave way is on again, and `presets` is as before. When the player has asked since for what took the place of a file, that stays and the old one stays off. The packs stay.

**Resource packs and shader packs** (`crates/core/src/preset/packs.rs`) are planned beside the mods and need no loader, so a preset with nothing but resource packs works on a Vanilla instance.

- Each one comes in the newest build for the version of the game, and without one in its newest build of all. The plan names that one with the version it is for, and the player can leave it out. The same holds for an optional one.
- One that the instance has, by its project or its file, stays as it is and is turned on. The resource packs of the preset stand in its order above the others of the instance, and the plan says so when one of the player's own is on that would win otherwise. The first shader pack becomes the one in use. Once the instance has the preset and all of its packs, the shader pack in use stays the player's choice, and a resource pack that the player has put above them stays there. When they stand in another order than in the preset, the plan says so and applying it puts them right.
- Shader packs need Iris. When neither the preset nor the instance has it, the plan offers it with what it needs, chosen at first. What comes or is turned on this way counts as a mod of the player's own, so another version of the preset does not take it away. An Iris that is there because of the preset or as a library stays as long as the preset has shader packs. Where Iris has no build, or Fabric does not support the version, the plan says so and the packs come all the same. It says the same when the preset names Iris itself and Iris does not come, or the player leaves it out.
- A file of Iris or of a mod it needs counts only in a build for this version of the game, as on the Shader packs tab ("Add what shader packs need"), unless Iris runs there already. Every other one that is on is turned off when the build that fits comes, and the plan names it. A library is turned off only when the plan brings another build of it, or uses one that fits and is on already: a preset can name a build of Iris that needs other mods than the newest one. Without a build that fits, the old file stays as it is, on or off, and the plan says that Iris has no build. Going back takes out what came, Iris too, and turns the old files on again.
- The files are fetched and checked before anything changes. Then the packs are put into their folders, the mods are exchanged, and at the end the packs are turned on. When a step fails, the packs go away again. A preset cannot be applied while the game of the instance runs. A preset without packs does not wait for other work on packs, and one with packs does, whatever the instance.
- A pack that the preset does not have any more stays in the instance.

An entry that is a data pack is named and left out until E23. A preset can be applied to every instance, one that was just made for it too ("Create an instance"). A Vanilla one gets the recommended Fabric Loader as soon as it has a mod of the preset, also when all of them are there already, in the same change as the mods. The plan says how many other mods in the folder load from then on. A loader that the player chooses while the mods come stays. Going back takes the loader out again that came with the preset, unless the player has chosen another version since (E9-9). A preset with Java settings alone needs no loader. Where Fabric does not support the version, the plan says so and nothing can be installed.

Checked against Modrinth on 24 Dec 2026 with a 12-mod example preset on 26.4.1: 9 mods ready, 1 available only as a beta (Mod Menu), 2 with no build yet (Zoomify, BetterF3), 1 dependency added (Text Placeholder API), 13.0 MB in total. The same preset resolves completely on 26.3, 1.21.11 and 1.20.1. The answers of Modrinth are recorded in `crates/core/tests/fixtures/modrinth/`, and tests check these numbers. Zoomify has a build for 26.4.1 by now, so the live numbers differ (looked up on 30 Dec 2026).

