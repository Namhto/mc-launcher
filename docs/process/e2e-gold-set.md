# The end-to-end gold set

The scenarios that must pass after each milestone. A scenario follows a player (or, in M0, a developer) through a whole path of the launcher and checks the result from outside: files on disk, the game process, what the screen shows. The set only grows.

## How it is used

- **After each milestone** every scenario of that milestone and of all earlier ones runs. The automated ones run on a test build of the milestone's commit: the same code, built with the development switches some scenarios need (the demo launch of story E6-5 is one, and release builds do not have it). The release build is made after that, and the scenarios that need no development switch, G0-1 first, run once more against the executable the user gets. See "Closing a milestone" in `workflow.md`.
- **In a story** the scenarios that story touches run before its pull request is merged.
- **It is enriched as the work goes:**
  - A story that builds a step of a scenario automates that step in the same pull request.
  - A story that adds a path a player will often take adds a scenario for it. The `qa` reviewer proposes these.
  - A defect that reached `main`, or that the user found in a milestone build, gets a new scenario or a new step before its fix is merged. A defect in a script of `tools/` gets a test in `tools/test.sh` in its place: the gold set covers the launcher, and the check runs the tools tests before every push.
  - The scenarios below were written from each milestone's "Done when", before any code. Their steps are made exact when the stories are built.
- **Nothing is removed or weakened** without a decision by the user. Ids never change.

## How scenarios run

| Kind | Means |
|---|---|
| Core | Automated. Drives the core through its command-line test binary, with no window. |
| App | Automated. Starts the built app and drives its window. |
| Live | Automated, and uses the real services (Mojang, Modrinth). Slower; can fail because a service is down, which is reported as "not run", not as passed. |
| User | Manual, done by the user on the milestone build. Used where a real Microsoft account is needed or the result is judged by eye. |

Automated scenarios run with `bash tools/check.sh --e2e`, or with `npm run e2e` alone. Those of the kind App live in `e2e/`, one file per scenario, named after its id, and run in Vitest. Those of the kind Core are tests of the command-line binary in `crates/cli/tests/`, named the same way, and run with the Rust tests on every check. Those of the kind Live that need no window are tests in `crates/core/tests/live.rs`, named the same way. An ordinary check leaves them out, and `bash tools/check.sh --live` runs them. One that cannot reach its service prints a line with "NOT RUN", and the check then ends with CHECK NOT COMPLETE, which is neither passed nor failed.

- **The App kind** is driven with Playwright through the debugging port that WebView2 opens when an environment variable asks for it. The app needs no change and no switch for that, so a scenario can drive the very executable a player gets. The earlier plan, `tauri-driver` with the Edge driver, was dropped in E1-8: the Edge driver has to match the installed WebView2, which updates itself. The harness runs on Windows only; macOS and Linux (E25-3) need another way in.
- **Which executable.** Without more, the harness makes a test build of the code as it is (`target/e2e/debug/mc-launcher.exe`, with the UI inside, in a build folder of its own so that an open `npm run tauri dev` is not in the way). One run at a time uses the test build: a second one cannot replace the executable while the first has it open. `MC_LAUNCHER_E2E_EXE=<path>` points it at a given executable instead; `tools/milestone-build.sh` does that with the file the user gets.
- **Every run is on its own.** The app starts with a new data folder and a new web view profile in a temporary folder, on a free port. The user's own data folder is never touched. The temporary folder is removed at the end; that of a killed run goes with the first run a day later. The local test server that stands in for the outside services is `crates/test-server` (story E1-4). The Core scenarios start it inside their test. The App scenarios have a stand-in of their own, `standIn` in `e2e/microsoft.ts`, which gives the answers of a scenario in their order. It cannot be slow or cut a file short, so the first App scenario with a download either teaches it that or starts `crates/test-server`.
- **It never disturbs the user** (user decision, 24 Dec 2026). The app runs on a Windows desktop of its own (`e2e/desktop.ps1`): its window is real, but it is not shown, takes no focus and gets nothing the user types. Whatever the app starts, later also the game, is on that desktop too, and all of it is ended with the test run, even when the run is killed. Windows shares the clipboard between desktops, so a scenario neither writes nor reads it. It shares the sound as well, so a scenario opens no message window of Windows.
- **What it watches.** Every script error, refused request and failed file from the start of the app until a second after the last step of the scenario, including what happened before the harness attached. A page with 180 or more messages on its console fails as well, because early ones may be lost by then. `e2e/harness.test.ts` breaks the page on purpose to prove that such a problem fails a scenario. `e2e/bridge.test.ts` checks in the real app that the page reaches the core and gets its events, and nothing it may not have. `e2e/window.test.ts` checks that the window refuses to leave the page of the launcher or to open another one, that the menu of the browser stays away, and that the fonts load. `e2e/parts.test.ts` puts a made-up screen (`e2e/parts/sample.tsx`) into the running app and tries the shared parts there: where a More menu opens, what it covers, the way of the keyboard, and a value that is copied.

Real sign-in is never automated: tokens exist only in memory and the OS credential store, so a test cannot hold one. G1-11 to G1-15 run the sign-in against a stand-in, and the harness has every test build write the addresses for the browser into a file, so no scenario opens a page in front of the user. What they keep goes into the real Windows Credential Manager, under a name of the scenario alone (`MC_LAUNCHER_TEST_CREDENTIALS`), and the harness takes it away at the end. The development demo launch of story E6-5 lets the automated scenarios start the game without an account.

### Development switches

A switch exists in test builds only. A scenario that needs one runs against the test build only: `test.skipIf(!inject("testBuild"))` skips it when an executable is given. The marks are the reading of 24 Dec 2026; the story that automates a scenario confirms its mark here.

| Mark | Scenarios |
|---|---|
| Needs no switch, runs against the user's executable as well | G0-1, G0-7, G0-8, G0-10, G0-11, G1-10 |
| Needs the stand-ins for Microsoft, Mojang and the browser (`MC_LAUNCHER_TEST_SERVICES`, `MC_LAUNCHER_TEST_BROWSER`) | G1-11, G1-12, G1-13, G1-14, G1-15, G1-16, G1-17 |
| Needs the demo launch (E6-5), because it starts the game without an account | G1-3, G1-5, G1-6, G2-1, G2-6, G3-6, G4-6, G4-7, G4-8, G5-2 |
| Needs a way past the sign-in screen or to the local test server, to be settled by its story | G1-9, G2-5, G4-3, G5-4, G5-5, G6-2 |
| Drives the command-line binary, which is not part of the installed app | every scenario of the kind Core, and G2-2, G2-3 |
| Is a test of the core itself, with no executable | G1-2, G1-8 |
| Done by hand on the milestone build | every scenario of the kind User |

State of a scenario: **planned** (written here, not automated), **in part** (automated as far as its text says), **automated**, or **manual**.

## M0 Foundations

| Id | Scenario | Passes when | Kind | State |
|---|---|---|---|---|
| G0-1 | The app starts | The built app opens its window, titled "MC Launcher", and the UI has loaded in it: the page holds the main area named "MC Launcher". The web view reports no script error and no content security policy violation from the start until a second after the last step. Closing the window ends the app with exit code 0. The sidebar is shown with the item Instances, and beside it the screen Instances. After the end, the launcher log in the data folder has a line that names the version and the system, and no error. | App | automated |
| G0-2 | The core answers without the UI | `mc-launcher-cli <data folder> report "it broke"` sends the command to the core and prints the event with the log line, then the typed answer, and exits with 0. With an empty text it prints the error with its code and its sentence and exits with 1, and the log line holds the detail. | Core | automated |
| G0-3 | A download is verified | `mc-launcher-cli <data folder> fetch <address> <size> <sha1> <file>` against the local test server, with a space and letters outside ASCII in the name of the data folder and of a file. A file with the right hash is stored in its place, and no unfinished file is left. When the server answers 503 once and then sends the file, the fetch ends with 0 and a warning in the log says that a second try followed. A file of the same size with one bit changed is refused with the code `wrongContent`, the message of the error says "the download server" and names no server, the log line names the address and says which hash the file had, and nothing is left in its place or in `cache/downloads`. An interrupted download is finished on a second try: the server sends 80 000 of 200 000 bytes and then nothing, the process is killed, and the second run asks for the rest only (`Range: bytes=80000-`) and stores the whole file. An address with a user name and a password is refused with `invalidInput` and without a request, and the output holds nothing of the two or of the query, also when the address is written with one slash, with a `/`, a `?` or a `#` in the password, with a password that begins like a port, or with the `@` written as `%40`. | Core | automated |
| G0-4 | A task shows progress and can be cancelled | `mc-launcher-cli <data folder> task fetch <address> <size> <sha1> <file>` against the local test server: the same download as in G0-3, run as a task of the core, with every change of the task printed as an event. A task that runs to its end begins as `running` with no percent, says the stage "Downloading", never goes back in percent, and ends as `finished` with 100 percent, all 200 000 bytes and the line "Downloaded and checked"; the file is in its place. A second task gets 80 000 of 200 000 bytes from a server that then sends nothing: it reports 40 percent with the unfinished file in `cache/downloads`. A line `cancel` on the input of the process stops it, after a line that says nothing and one that is not text: the task is `cancelling` and then `cancelled` with no numbers, the process ends with 1 and the code `cancelled`, no unfinished file and no target file is left, and the server was asked once. A third task meets a server that sends 30 000 of 100 000 bytes, cuts the connection and then answers 404: the task is `failed` with the code `unavailable`, its message and 30 percent, the log line before it holds the title and the detail, and the unfinished file stays. The process waits for its input: a moment later it still runs. A line `retry` on the input runs it again under the same number: it asks for `Range: bytes=30000-` only and ends `finished` with the file in its place. A task that fails with nobody there to try it again ends the process with 1 and its error. A task whose address has an `@` after its server fails with `invalidInput`, asks no server, and nothing of the address is in what is printed. | Core | automated |
| G0-5 | A file survives a stop in mid-write | The process is killed 25 times while a JSON file of the store is written. After each kill, and whenever the file is read in between, it has its old or its new content, never a broken one, and the next process goes on from it. | Core | automated |
| G0-6 | No secret reaches the log | In a home folder whose name is that of a player, marked secrets are reported to the core in fifteen forms: by name (`access_token=`, JSON, JSON with escaped signs, an answer of Xbox Live, what Minecraft's services are sent, a Rust `Some("...")`, `--accessToken`, `Authorization`, `Bearer`, `code=` in an address) and by shape (a JWT, a Microsoft code, 64 drawn letters and digits, base64 with a `/`), one of them in a text whose second line is made to look like a log entry. A download by itself and as a task fails on an address that holds two more. Then `mc-launcher-cli <data folder> diagnostics` gives the version, the system and the errors, each on one line. No file of the data folder, the launcher log included, and nothing that was printed holds a marked secret or the name of the player. | Core | automated |
| G0-7 | A second start shows the first window | With the window of the app minimized, the app is started again on the same data folder. The second process ends with exit code 0 and the window of the first is back. | App | automated |
| G0-8 | The first run makes the data folder | The app is started on a data folder that does not exist. The folder then holds the folders that `data-model.md` lists for the first run, the one of the launcher log among them, and no JSON file. After the app is closed and started again, a file put into `instances` in between is still there. | App | automated |
| G0-9 | A problem at the start is said | With `MC_LAUNCHER_DATA` naming a file instead of a folder, the launcher shows a message window of Windows that says what is wrong, and ends when it is closed. Not automated, because the sound of that window is heard from the hidden desktop as well. | User | manual |
| G0-10 | The player moves between the screens | Each item of the sidebar (Instances, Presets, Modpacks, Servers, Screenshots, Settings) opens the screen with its title and is marked as the current one, alone. Account opens the sign-in while nobody is signed in: it has the window without the sidebar, and Not now leads back. No screen has filled buttons for more than one action, or shows a folder path, the name of a build, an ID or a hash. In a window of 960 by 600 pixels no screen scrolls sideways, and every control is inside the window and at least 44 pixels high and wide. With the keyboard alone, Tab reaches every item, a ring shows which one has the keyboard, and Enter opens its screen, whose title then has the keyboard. | App | automated |
| G0-11 | The player copies the diagnostics | On the Settings screen, Copy diagnostics gives the clipboard one text that begins with the version of the launcher and that of the system, and the screen says "Copied. You can paste it now." The clipboard of whoever works on the computer is not written: the scenario takes the text in its place. | App | automated |

## M1 Play vanilla

| Id | Scenario | Passes when | Kind | State |
|---|---|---|---|---|
| G1-1 | First sign-in | After signing in with Microsoft in the system browser, the latest release is ready and Play is the only button to press. "What is MC Launcher doing?" goes through its four steps on the way. The sidebar shows the player's name and the face of their own skin, the right way round and with its hat. If possible, an account that has the game through Game Pass signs in as well. No token is in any file. | User | planned |
| G1-2 | Any release installs | For 26.4.1, 1.21.11, 1.20.1, 1.16.5 and 1.8.9: creating a vanilla instance fetches the game and the right Java, and every file matches its hash. | Live | planned |
| G1-3 | The game starts | The demo launch of the newest release and of 1.8.9 reaches the game's first log lines, and the launcher shows the game running, then stopped. | Live | planned |
| G1-4 | Two instances share nothing a player can change | A change to the options and a new world in one instance leave the other instance byte for byte the same. The shared game files are unchanged. | Core | planned |
| G1-5 | Memory per instance | Moving the memory slider of one instance changes the memory the game is started with for that instance only. | App | planned |
| G1-6 | A damaged file is repaired | After a game file is deleted and another is corrupted, Play fetches both again and the game starts. The same holds for the description of the version in `shared/versions`: cut in half, also while `cache/versions.json` is gone, it is fetched again and the game starts. | Live | planned |
| G1-7 | Play for real | The user presses Play, reaches the title screen, opens a world and quits. The launcher is back on the instance. | User | planned |
| G1-8 | The newest snapshot still parses | The descriptions of the newest snapshot and of the latest release in Mojang's live list are read with no place left that the launcher does not understand, and resolve for Windows, macOS and Linux on each architecture (the live check of story E4-2). | Live | automated |
| G1-9 | The task tray follows an install | While an instance installs against the local test server, the sidebar button says "1 task running" and the tray shows its stage, percent and bytes. Cancel ends it as cancelled with no file left. With the server failing, the task is under "Needs you" with its message, and Retry finishes it. Closing the launcher while it runs asks first. When the last task is dismissed with the keyboard, the keyboard is on the current item of the sidebar, with its ring. In a window of 960 by 600 the open tray is inside the window. (For the first story that starts a task in the app; proposed by QA on E1-5.) | App | planned |
| G1-10 | A setting survives a restart | On the Settings screen "When a game starts" is changed to "Minimise MC Launcher". `launcher.json` then holds the choice, and after the app is closed and started again the screen shows it. More options is closed and the data folder cannot be seen. Enter opens it, Tab goes on to Copy beside the folder, and in a window of 960 by 600 pixels nothing scrolls sideways. With a damaged `launcher.json` the screen says so and shows the usual settings; a change is saved, the message goes away, and the damaged file is kept as `launcher.json.damaged`. | App | automated |
| G1-11 | The sign-in goes to the browser and back | Against a stand-in for Microsoft, Xbox Live and Minecraft: the account item opens the sign-in, and its button sends the browser to the authorize page with the scope and a PKCE challenge. Cancel, a refusal on Microsoft's page and a refused code each lead back to the screen with a message of their own, and Open the page again opens the same page. After Cancel the port that the browser would come back to is closed, and a request with another `state` gets an error page while the launcher goes on waiting. Then the code comes back, the verifier that is sent fits the challenge, Xbox Live, Minecraft, the licence, the profile and the skin are asked in their order, the screen welcomes the player by name, and the sidebar shows the name and the face of the skin and not the player ID. No code, token, verifier or state is in a file of the data folder. | App | automated |
| G1-12 | The sign-in goes on with a code on another device | Against a stand-in for Microsoft: while the launcher waits for the browser, "Use a code on another device" shows a code and the address to type it at, the port that the browser would come back to is closed, and in a window of 960 by 600 pixels nothing scrolls sideways. A refusal on Microsoft's page and a code that got too old each lead back to the screen with a message of their own. A code that is used after a first question that came too early signs the player in, as the screen and the sidebar say, also when the picture of the skin is broken: the sidebar then shows the plain silhouette. The code opens no page in the browser, and no code or token is in a file of the data folder. | App | automated |
| G1-13 | A sign-in that fails says at which step, and what to do | Against the same stand-in: while a sign-in goes on, "What is MC Launcher doing?" names the step, and Enter lists the four of them. Xbox Live refuses the account of a child: the screen says that an adult has to add it to a family group, step 2 is marked, and nothing scrolls sideways in a window of 960 by 600 pixels. After the player closed the steps, a launcher that Mojang has not approved opens them again at step 3 and says that the account is not the reason. An account without the game is told so at step 3, one without a profile is sent to minecraft.net at step 4, and after both the sidebar says "Not signed in". The log has the number of Xbox Live's reason, and no token is in a file of the data folder. | App | automated |
| G1-14 | The sign-in survives a restart, until the player signs out | Against the same stand-in: the player signs in with a code. Windows Credential Manager then has an entry with the ID of the account, as Windows itself says, and no token is in a file of the data folder. After a restart the sidebar shows the name and the face at once, and the player was asked for nothing. On the Settings screen, in a window of 960 by 600 pixels where every control is inside, Enter on Sign out leads to "Nobody is signed in", which takes the keyboard, the entry is gone, and the name is in no file. After one more restart nobody is signed in. The player signs in again, and `accounts.json` is damaged before the next start: the sign-in screen says so and asks to sign in again, and that sign-in survives a restart too. | App | automated |
| G1-15 | The session is renewed without a question, or the player is told | Against the same stand-in: after a restart Microsoft gets the kept token, the rest of the way follows, the player is signed in all the while, and no token is in a file of the data folder. Started without a network, the launcher still shows the player, and the Settings screen says that the session was not renewed and that single-player works, in a window of 960 by 600 pixels where every control is inside. When Xbox refuses the account of a child, Settings says so and that nobody has to sign out, and nothing asks to sign in again. When Microsoft refuses the token, the sidebar says "Sign in again" and leads to the sign-in, which says why, the entry in the Credential Manager is gone, the name is in no file of the data folder, and a world in the instances folder is as it was. The player signs in again and is back. | App | automated |
| G1-16 | Play works days later, and without a network | Against the stand-in, with a kept sign-in: Play renews the session first, and the game gets the new token. Without a network, and when Mojang has not approved the launcher, Play starts single-player and shows the notice that the session was not renewed; nothing tells the player to sign out. With a refused token, Play leads to Sign in again and no game starts. (For E6-1 and E6-2; proposed by QA on E3-6.) | App | planned |
| G1-17 | The player picks a version, also without a network | Against a stand-in for Mojang with 902 versions: Instances leads to New instance, where the latest release is chosen and no list is open. With the keyboard alone, Another version opens the list of releases, a search leaves one, Space chooses it, and its row shows the ring. All 902 can be shown, and in a window of 960 by 600 pixels nothing scrolls sideways and every control is at least 44 pixels high and wide. When the screen is opened again, Mojang gets the ETag and answers that nothing has changed. After a restart without a network the list is there, says when it was last updated, and the latest release is still chosen. When Mojang answers again and has a newer release, Try again makes that one the latest release, which is still what is chosen. Choosing a version does not move the list. | App | automated |

## M2 Fabric, mods and presets

| Id | Scenario | Passes when | Kind | State |
|---|---|---|---|---|
| G2-1 | A mod with its dependencies | A Fabric instance gets a mod from Modrinth, the mods it depends on come with it, and the game's log shows them loaded. | Live | planned |
| G2-2 | One preset, two game versions | The same preset applied to two game versions installs, for each, the build of every mod made for that version. | Live | planned |
| G2-3 | The lockfile rebuilds the instance | After the mods folder is emptied, rebuilding from the lockfile gives the same files with the same hashes. | Live | planned |
| G2-4 | Preset settings and instance overrides | A preset's memory and Java options reach the launch of an instance, and a value set on the instance wins over the preset's. | Core | planned |
| G2-5 | A mod that is too old | A mod with no build for the instance's game version is reported as "Too old" and can still be switched on and off. | App | planned |
| G2-6 | A mod is switched off and on | A mod switched off is not loaded by the game, and comes back when switched on. | Live | planned |

## M3 Packs, modpacks and worlds

| Id | Scenario | Passes when | Kind | State |
|---|---|---|---|---|
| G3-1 | Resource packs in order | The order set in the launcher for one instance is the order the game uses, and another instance keeps its own. | Core | planned |
| G3-2 | A shader pack runs | When a shader pack is added, the launcher offers Fabric, Iris and Sodium in one step, and the user sees the shaders in the game. | User | planned |
| G3-3 | A modpack becomes an instance | A Modrinth modpack file installs as its own instance with its files in place. A pack with an entry that points outside its folder is refused and writes nothing. | Core | planned |
| G3-4 | A world is backed up and restored | A world is listed under its instance, backed up, changed, and brought back with Restore to the state of the backup. | Core | planned |
| G3-5 | A world moves up by copy | Upgrading a world into a newer instance copies it there. The original world and its instance are unchanged. | Core | planned |
| G3-6 | Moving up a game version | The flow creates a new instance for the new version and leaves the old one untouched and playable. | App | planned |

## M4 Profile, servers and polish

| Id | Scenario | Passes when | Kind | State |
|---|---|---|---|---|
| G4-1 | Skin and cape | The user changes skin and cape from the launcher and sees the change in the game. | User | planned |
| G4-2 | Several accounts | The user adds a second account, switches, and the game starts as the chosen one. | User | planned |
| G4-3 | One server list | A server added once shows in every instance it fits, with the icon the server itself sends, and not in the others. | App | planned |
| G4-4 | A modpack updates | An instance made from a modpack moves to the pack's newer version and still starts. | Core | planned |
| G4-5 | A preset shared as a file | A preset exported to a file and imported again is the same preset. On import, a Java option that can load or run other code is named with a warning and is off. | Core | planned |
| G4-6 | Help after a crash | A game that crashes at start leads to the crash help, with the way to the Logs. | App | planned |
| G4-7 | Keyboard and screen reader | The main path (pick an instance, press Play, add a mod, change memory) works with the keyboard alone, and every control has a name. | App | planned |
| G4-8 | Without a network | With the network off the app opens, an installed instance can still be played, and the parts that need the network say so. The same holds when `cache/versions.json` names a newer description than the one in `shared/versions`, and when `cache/versions.json` is gone: the game starts without a network, and the log says that the description was used as it is in the store. | App | planned |

## M5 Safety net and extras

| Id | Scenario | Passes when | Kind | State |
|---|---|---|---|---|
| G5-1 | Go back | An instance returns to an earlier set of mods with Go back, with the same files as then. | Core | planned |
| G5-2 | Find the mod that breaks the game | With one known bad mod among several, the launcher's search names that mod. | Live | planned |
| G5-3 | Game settings in step | With game settings kept in step, a setting changed in one instance reaches the others. | Core | planned |
| G5-4 | One gallery | Screenshots taken in two instances appear in one gallery, each with its instance. | App | planned |
| G5-5 | Bringing things over on first run | On the first run with another launcher's folder present, the import is offered and brings its instances and worlds. When it is skipped it is not offered again. The default instance is created only when nothing was imported. | App | planned |
| G5-6 | Data packs | A data pack in a preset arrives with the preset, and a data pack is added to a world from the launcher. | Core | planned |

## M6 Ship

| Id | Scenario | Passes when | Kind | State |
|---|---|---|---|---|
| G6-1 | An instance as a pack file | An instance exported as a pack file and imported on a clean data folder gives the same instance. | Core | planned |
| G6-2 | A preset that changed | An instance shows that its preset has changed since it was applied, and applying it again clears that. | App | planned |
| G6-3 | Install and uninstall | On a Windows account without administrator rights the signed installer installs with no security warning. Uninstalling keeps the data folder unless asked to remove it. | User | planned |
| G6-4 | The launcher updates itself | The previous build finds the new one, updates, and starts with the data it had. | User | planned |
| G6-5 | The other systems | The M1 path (install a release, start the game) passes on macOS and on Linux. | User | planned |

## Run history

One line per run of the whole set at a milestone.

| Date | Milestone | Commit | Passed | Failed | Not run | Notes |
|---|---|---|---|---|---|---|
| 25 Dec 2026 | M0 | `07863c2` | 11 | 0 | 0 | 10 automated. The user tried the build on the same day: G0-9, a real copy of the diagnostics, the second start, the keys, the title bar and a small screen are all right. |
