# Architecture

Taken on 24 Dec 2026 from the original plan page, which no longer exists. File formats are in `data-model.md`, step-by-step flows in `flows.md`, behaviour tables in `rules.md`.

The stack is Tauri 2 with a Rust core and a React and TypeScript UI, confirmed by the user on 24 Dec 2026.

## The two layers

The UI never reads a file or opens a connection. It asks the core, and the core answers with results and a stream of events. This keeps every rule testable without a window and lets the same core serve a command-line tool or another UI later.

The UI talks only to the core. The core is the only part that reaches the internet, the credential store and the disk. A running game reads the shared store and writes only into its own instance folder, which is what keeps instances independent.

## System diagram

The same as a picture, with every module and its milestone, is `docs/images/architecture.svg`, which the README shows. It is written by hand: a module that is added, renamed or moved to another milestone is changed there, in the diagram below and in the table "Core modules", in the same pull request.

```
Launcher window: React UI in a Tauri web view
  Instances, New instance, Instance tabs, Presets, Modpacks, Servers, Screenshots, Account, Settings, Logs
      |  commands (typed)                 ^  events: tasks, sign-in, log lines
      v                                   |
Core: a Rust library with no UI code
  the only part that touches the network, the disk and sign-in tokens
  feature modules   auth, profile, meta, install, instance, launch, loader, content, preset, world,
                    jvm, modpack, server, options, history, gallery, import, settings
  shared services   net (HTTP, retries, hash checks), task (queue, progress, cancel),
                    store (paths, atomic JSON, locks), log (launcher log, no secrets),
                    text (the words for the player), browser (opens a web page)
      |
      |-- HTTPS, only from net ------> Internet services: Microsoft and Xbox sign-in; Minecraft services
      |                                (profile, skins); Mojang (versions, assets, Java); Fabric Meta and
      |                                Maven; Modrinth (mods, packs, modpacks); game servers the player listed
      |-- tokens --------------------> OS credential store: refresh tokens, one entry per account
      |-- reads and writes ----------> Data folder: shared/ (game files, read-only, hash-verified),
      |                                instances/<id>/ (mods, packs, options, worlds, server list)
      '-- starts, watches, stops ----> Game process (Java), one per running instance:
                                       reads shared files, writes only into its own instance folder
```

## Key decisions

| Decision | Choice | Why | Alternative |
|---|---|---|---|
| Shell and languages | Tauri 2, Rust core, React and TypeScript UI | Small installer because it uses the system web view. Strong types for file, network and process work. The core is a plain library. | Electron and TypeScript: one language, larger download. Kotlin and Compose: native to the JVM world, needs its own bundled runtime. |
| UI and core boundary | Typed commands in, events out, long work as cancellable tasks | The UI cannot corrupt state. Every rule has a unit test without a window. | Logic in the UI layer: faster to start, hard to test and to port. |
| Instance isolation | Everything changeable per instance. Identical game files shared, read-only, verified. | Independence where it matters, without downloading the same assets for each instance. | Full copies per instance: simplest to reason about, costs disk and download time. |
| Source of truth | JSON files beside the data they describe, plus a cache that can be rebuilt | An instance folder can be copied, backed up or deleted by hand and the launcher adapts. | A central database: quicker queries, fragile when folders change outside the app. |
| Mod source | Modrinth first, behind a content source interface | Open API with hashes, dependencies and filters by game version and loader. No API key needed. | CurseForge as well: needs a key, and some mods forbid third-party downloads. Assessed in E24-4. |
| Lockfile per instance | `content.lock.json` lists exact files and hashes | Updates become a diff, rollbacks are safe, an instance can be rebuilt elsewhere. | Trust the folder contents: no record of why a file is there. |
| Presets | Resolved when applied, never stored as files | One list serves every game version. Gaps are reported per version. | A preset per game version: duplicates the list and goes stale. |
| World upgrade | Always on a copy, after a backup | Minecraft converts worlds one way only. Since 26.1 the save layout itself changed. | In-place upgrade: no way back when something goes wrong. |
| Sign-in | System browser with PKCE and a loopback redirect, device code as fallback | The password never enters the app. Tokens live in the OS credential store. | Embedded web view: simpler flow, weaker trust. |
| Java | Mojang's own runtimes, chosen from each version's description | The right Java for every era with nothing to install: 8, 16, 17, 21 or 25. | System Java: breaks as soon as two versions need different ones. |
| Java settings | Three layers, resolved at launch: instance, preset, launcher default | A preset can ask for more memory, and one instance can still differ. Changing the preset reaches every instance that has not set its own value. | Copy the preset's values into the instance when it is applied: simpler, and later changes to the preset never arrive. |
| Modpacks | A pack installs as its own instance and stays linked to the pack | A pack pins exact files, a loader version and settings files for one game version. Mixing that into an existing instance would break both. | Import a pack as a preset: loses the exact versions and the settings that packs are tuned with. |
| Server list | One list in the launcher, a scope per server, written into each instance before launch | A big network accepts many versions and belongs everywhere. A small server runs one version and belongs to one instance. A scope covers both. | One list per instance, as the game does it: the same server is typed again in every instance. One list for all: servers show up where they cannot be joined. |
| New game version | Move up creates a new instance and leaves the old one untouched | Worlds convert one way only and mods lag behind new releases. The old instance stays playable until the new one is complete. | Change the version in place: still possible (E14-5), and nothing to fall back on when a mod is missing. |
| Mod history | A history point is a copy of the lockfile. Files are fetched again by hash | The lockfile already names every file exactly, so a point costs a few kilobytes. | Copy the whole mods folder at each change: simple, and hundreds of megabytes per point. |
| Import | Offered once, at first run. Copies only | Coming from another launcher is a one-time step. Other launchers' folder layouts change, so the code that reads them stays small and separate. | A permanent import screen: more to maintain for a step most players take once. |
| Data packs | A second kind of entry in the same presets. Kept on a shelf per instance and copied into chosen worlds | Players think of mods and data packs as one setup, and both are looked up on Modrinth the same way. Minecraft reads data packs from each world's own folder, so the launcher has to place them per world. | Their own kind of preset: the matrix, the plan, export and import would all exist twice. A helper mod that loads packs for every world: only on Fabric, and it adds a mod the player did not choose. |
| Simple by default | One interface. Common controls first, the rest behind More options sections, More menus and details switches | Most players want to play, add a few mods and give the game more memory. The same screens still reach every option, so an advanced player loses a click and nothing else. | A simple mode and an expert mode: two interfaces to build and test, and help that fits only one of them. Everything in view at once: a new player has to read through options they will never change. |

## Where the code lives

One Cargo workspace at the repository root, and one npm project beside it.

| Path | What | Notes |
|---|---|---|
| `crates/core` | The core, the library `mc-launcher-core` | No UI code and no dependency on Tauri. The modules below are built here. |
| `crates/cli` | The command-line test binary `mc-launcher-cli` | Calls the core with no window, for tests and the Core scenarios of the gold set. Not part of the installed app. |
| `crates/test-server` | The local test server `mc-launcher-test-server` | Stands in for the outside services in tests. A test says what each path answers, request after request, and reads afterwards what was asked. It can fail, be slow, send nothing, or cut a connection in the middle of a file. Plain HTTP, on this computer only, no dependencies. Not part of the installed app. |
| `src-tauri` | The app `mc-launcher` | Opens the window and connects the UI to the core. Holds the Tauri settings, the content security policy and the icons. `src/bridge.rs` lists every command the UI may call, `src/outside.rs` gives the core the real services and the browser, or the stand-ins of a test, `capabilities/` what it may use of Tauri itself. No launcher logic. |
| `src` | The React and TypeScript UI | Vite builds it into `dist/`, which goes into the executable. Component tests sit beside the code as `*.test.tsx` and run in Vitest. `src/core/` is the UI's side of the bridge. `src/shell/` is the frame of the window with the sidebar and the way between the screens, each screen has a folder of its own (`src/settings/`, `src/sign-in/`) with its hook, its style sheet and its tests, `src/tasks/` is the task tray, `src/text/` gives the words, `src/parts/` holds the parts that every screen shares, among them the More options section and the More menu, and `src/tokens.css` the colours, type, distances and corners. |
| `text/en` | Every text the player reads, in English | `ui.json` for the UI, `core.json` for the core and for what the app says before it has a window. See "Texts" below. |
| `e2e` | The end-to-end harness and the automated gold scenarios | Start the built app and drive its window. How it works is in `docs/process/e2e-gold-set.md`. |

### The bridge between the UI and the core

- **Commands.** A function in `src-tauri/src/bridge.rs` hands its arguments to the core and gives back the answer. The UI calls it as `commands.appInfo()`. A command that can fail gives `{ status: "ok", data }` or `{ status: "error", error }`, so the UI has to look at both. A command that reads or writes a file, asks the system for something or can wait is `#[tauri::command(async)]`, so that it does not hold up the thread of the window. Two such commands can overtake each other: when the order matters, as for two changes of one setting, the UI sends the second after the first has answered.
- **Errors.** The core has one error type: a code the UI decides by, a message for the player (what is wrong in one sentence, and what to do about it if there is something), and a detail. The answer to the UI leaves the detail out; it is in the line that `Core::answer` adds to the launcher log. Log lines reach the UI as events, so a detail holds no secret, and a filter sits where every event leaves the core (see "The launcher log" below). That place is `Outlet::send` in `crates/core/src/lib.rs`: `Core::send` goes through it, and so do the shared services that write into the log on their own, such as the network. A failure that is no answer of the core, such as an unknown command, is a mistake in the program and is thrown.
- **Events.** The core knows nothing of Tauri. Whoever creates it says where its events go: the app sends them to the UI, a test collects them. There is one stream with the types `task`, `tasksGone`, `signIn` and `log`; the UI subscribes with `onCoreEvent("log", handler)`. Nothing is kept for a late subscriber, so a screen subscribes, waits for `ready`, and then asks for the present state. An event sent before `ready` can be missed.
- **Types.** `src/core/bindings.ts` is generated from the Rust definitions by tauri-specta and is never edited. `npm run bindings` writes it anew, and so does every test run; the test fails when that changed the file. tauri-specta and specta are release candidates, so their versions are pinned exactly.
- **Script errors of the UI** that nothing handles are sent to the launcher log by themselves (`src/core/problems.ts`), errors in an event handler included. The core takes 20 of them a minute, so that a screen that fails on every log line cannot fill the log with its own reports.
- **Permissions.** The page may call the listed commands and listen to events. It may not send events or use anything else of Tauri; a screen that needs more adds it in `src-tauri/capabilities/main.json`, and the security reviewer looks at it.

### The window and its screens

- **Screens.** `src/shell/route.ts` lists them. The open screen is the part of the address after the `#` (`#/presets`), so an item of the sidebar is a plain link and there is no router package. A screen with parts of its own adds them behind its name (`#/instances/<id>`), and the sidebar item stays the current one. An address that names no screen opens the instances. When the screen changes, it begins at its top and its title takes the keyboard, so that Tab and a screen reader go on in the new screen. A screen that is not built yet shows its title, what it is for, and a line saying that it comes later.
- **Tokens.** `src/tokens.css` is the only place where a colour, a font, a type size, a distance or a corner is written. The width and height of a single part, such as a drawing of 32 pixels, stay with that part. `src/tokens.test.ts` fails when another style sheet writes one out or names a token that does not exist, when the window colour in `src-tauri/tauri.conf.json` (which CSS cannot reach) differs, and when a text colour has less than 4.5 to 1 on a background it stands on.
- **Fonts** come from the npm packages of Fontsource and go into the executable. Their licence is the SIL Open Font License; the list of third-party licences comes with E25-4. Vite writes no file into the page as a `data:` address (`assetsInlineLimit`), because the content security policy would refuse it.
- **Not a browser.** The title bar is dark whatever the theme of Windows. The keys of the browser (F5, Ctrl+P, Ctrl+F) and its form suggestions are switched off in `src-tauri/tauri.conf.json`. Its right-click menu opens only where text is typed (`src/shell/contextMenu.ts`); under `npm run tauri dev` it opens everywhere, because the inspector is in it.
- **The window stays on the launcher's page.** The page in this window may call the core, so `src-tauri/src/navigation.rs` refuses every other address, and Tauri refuses a request for a new window. This is a second line of defence with two known gaps: the web view may already have sent the request when the address is refused (only the answer is thrown away), and an address that Tauri itself cannot read is let through without asking the guard. The first line is a rule: **an address from outside (a mod's home page, a link in a description, a server's text) never becomes a link or a location of the page.** It opens in the player's browser, through the core: `crates/core/src/browser.rs` reads and checks the address (https only, no user name in it) and hands it to the one function of the app that asks Windows to open it. The sign-in is its first user. A command that takes an address from the UI does not exist yet; the first story whose screen shows such an address adds it.

### Texts

A player reads no text that is written in the code. The texts are in `text/en/ui.json` and `text/en/core.json`, each under a key, so that another language is a second folder beside `en` (E19-4). How to write one is in `ui-conventions.md`.

- **The UI** gets a text with `say("task.cancel")` from `src/text/say.ts`. A name in braces takes a value: `say("task.cancel-which", { task: title })`. A text that counts has one entry for each form the language has (`one`, `other`), and the value `count` chooses. A key that does not exist does not compile. A value that does not fit goes to the launcher log and makes a test fail, and the player sees the rest of the text.
- **The core** gets one with `say` or `fill` from `crates/core/src/text.rs`. Both give a `Text`, and the message of an error and the title and the stage of a task are of that type, so a text written in the code does not compile there. A test compares the keys and the names in braces with the file. `Text::unlisted` is for tests and for the command-line test binary, whose words no player reads. The core has no forms for counting yet: the few texts with a number are only used for more than one. The first language that needs more forms brings them.
- **What keeps it so.** The lint rule `tools/eslint/own-text.js` finds words for the player in the code of the UI: everything that is drawn or read out, and elsewhere what looks like a label or a sentence. It does not know a single word without a capital (`"later"`) that sits in a variable or goes to a component of ours, a word all in capitals (`"OK"`) in a variable, and words that begin small, have no full stop and have a comma or another sign among them, so a reviewer still looks. Tests fail when a file holds a text that nothing uses, and when the core goes round the file.
- **What stays in the code, in English:** the launcher log, the details of errors, and the text that Copy diagnostics puts on the clipboard, because they are for whoever looks into the problem. The names of the launcher and of the services (Mojang, Modrinth) are names and not texts, and the name of the launcher is also written out in the sentences.

### Starting

`src-tauri/src/start.rs` finds the data folder and opens it before there is a window. When another launcher has it, the process number in `launcher.pid` tells whose window to bring to the front, once that process is seen to be a launcher (`src-tauri/src/system.rs`, the only place with calls to Windows itself). Another launcher that is just starting or ending gets ten seconds. An error at this point is shown in a message window of the system, because the launcher has no window of its own yet.

The version number is written once, in the root `Cargo.toml`. The Microsoft client ID is build configuration, in `.cargo/config.toml`; it is public, and there is no client secret. TypeScript stays on 6.0 until typescript-eslint supports 7.

The content security policy in `src-tauri/tauri.conf.json` lets the UI load only its own files and talk only to the core. Injected `<style>` elements and `style` attributes in markup are refused; React's `style` prop works. Only the built app applies the policy, `npm run tauri dev` does not, so anything that could run into it is tried in a build.

To look at again with the final name (E25-4): the User-Agent in `crates/core/src/net.rs`, the bundle identifier `io.github.namhto.mc-launcher` (the data folder is named after it, so a change has to move the data of players), the publisher "MC Launcher" that Windows shows, the placeholder icon, and the name itself in `crates/core/src/lib.rs`, `src-tauri/tauri.conf.json`, `index.html` and the two files of `text/en`.

The Windows installer is NSIS only and installs per user. On a computer without WebView2 it downloads Microsoft's WebView2 setup and runs it (the Tauri default; Windows 11 has WebView2). E25-1 confirms or changes this. The window opens at 1280 by 800, or smaller where the screen has less room, and goes down to 960 by 600.

### The launcher log

`crates/core/src/log.rs` writes the file, `filter.rs` decides what may be in it.

- **The file** is `logs/launcher.log` in the data folder. A line has the moment in UTC, the level (`INFO`, `WARNING`, `ERROR`) and the text. At one megabyte the file becomes `launcher.1.log` and a new one begins; three full ones are kept. One thread at a time uses the files, and a full file that another program holds goes on being written while the older ones stay. Each start of the launcher writes one line with its version and the system. A line that cannot be written is lost without a word: the launcher works without its log.
- **One entry is one line.** Line breaks, control characters, invisible signs and the ones that turn the reading direction are written as their codes, so no text from outside can pass for another entry or steer a terminal. The event of the same line carries the text as it is.
- **The filter** takes secrets and the name of the user out of a text. `Outlet::send` runs it on every event: the text of a log line, and the title, the stage and the error of a task. The texts of a task are filtered as they enter the list too, because the command `tasks` gives out the list itself. What a command answers does not pass it, so an error message for the player is made of the launcher's own words and never of an outside text that could hold a secret.
- **A secret** is known by the word before it (a name that ends in `token`, `secret` or `password`, `Authorization`, `Bearer`, `--accessToken`, `code=` in an address and the like) or by its shape: a JWT, a code or refresh token of a personal Microsoft account, or 32 signs and more that look drawn by lot from large and small letters, also in base64 with a `/` in it. It becomes `[removed]`. By shape alone the filter finds most tokens and not all: of 32 bytes in base64 it lets a few in a hundred pass. A secret of digits and letters of one case, with no such word before it, looks like a hash and stays, because the log needs hashes. The filter is therefore the second line of defence: **no text is ever built from a token**.
- **The user name.** The home folder becomes `~`, in either kind of slash, doubled, or written as in an address or in JSON; a folder whose name only begins like it is the folder of another user. The folder of any other user below `Users` or `home`, and the user's name as a folder anywhere else, becomes `<user>`. A user name that is a common word, such as `data`, therefore takes that folder out of every path and address in the log. The one message that names the data folder comes before there is a log and is only shown.
- **Diagnostics** (`Core::diagnostics`, the command `diagnostics`) are one text: the version of the launcher, the system, and the last 20 errors of the log files, also those of earlier runs, each cut to 1000 characters. They pass the filter again, before the cut, so that no secret is cut in two and passes. The button Copy diagnostics on the Settings screen puts them on the clipboard.
- **Crates.** regex (the patterns; its running time grows only with the length of the text, so a text from outside cannot stall it), time (the date) and os_info (the name and version of the system).

### The network

`crates/core/src/net` is the only place that sends a request. It fetches files (story E1-4) and sends the forms of the sign-in (story E3-1); requests for metadata are added there by the stories that need them.

- **Crates.** reqwest (HTTP), tokio and tokio-util (the async runtime and the cancel signal), sha1 and sha2 (the hashes), httpdate (a `Retry-After` given as a date) and fastrand (the chance in the pause). reqwest brings rustls with aws-lc-rs, whose C code is built with the C compiler that the build needs anyway.
- **Async.** The network runs on tokio, with reqwest as the HTTP client. Its functions are `async`, so whoever calls them runs inside a tokio runtime: the app has Tauri's, the command-line binary starts its own. Long work is started as a task, and the tasks bring a runtime of their own (see "Tasks" below).
- **TLS** is rustls, and certificates are checked by the operating system (the default of reqwest 0.13), so a certificate that a school or company network installed is accepted as in a browser. The proxy of the system is used. Requests to this computer never go through a proxy.
- **One download.** `Net::download` takes an address, the place for the file, and what is expected of it (`Expected`): the size and a SHA-1, a SHA-512, or both. The bytes go into an unfinished file, `cache/downloads/<hash>.part`. When all bytes are there, the file is read again from the disk, and only a file with the expected size and hashes is flushed and renamed to its place. A file that does not fit is deleted, and what was in place before stays.
- **Going on.** A try that fails leaves the unfinished file, and the next try asks for the rest with a `Range` header, in the same call or in a later run of the launcher. A server that answers with the whole file is taken from the start. When a file put together from parts does not fit, it is fetched once more from the start, because the part may have come from a file that the server has replaced since. A file that came as one answer and does not fit is an error at once.
- **Trying again.** A connection that fails, a server that sends nothing for 30 seconds, an answer that ends early, and the statuses 408, 429 and 5xx are tried again: five tries, with a pause that doubles from half a second to eight seconds and is shortened by chance by up to half. A try that got the file further than it ever was starts the count again, so a large file on a bad connection arrives in many parts. Getting only as far as before does not, or a server without ranges whose connections are cut would be asked forever. After the one fresh start of a file whose parts did not fit, how far it got is counted from the start again. A 408 counts as trouble with the connection, a 5xx as trouble of the server, a 429 as a busy server; the message of the error that ends the tries says which. Any other status ends the download (`unavailable`).
- **A server that asks to wait.** `Retry-After` is followed, on 429 and on 503, in seconds or as a date. On 429 without it, `X-Ratelimit-Reset` is read: Modrinth gives the seconds there, GitHub the moment. After a 429 no download asks that server before the time is over; that is the server that answered, which is another one when the launcher was sent on. The wait is never shorter than the usual pause, whatever the server says. When a server asks for more than five minutes, the download ends with an error that says how long, instead of a task that seems to hang (user decision, 25 Dec 2026; the card of E1-4 says "waits as long as the server asks", and up to that limit it does); a number too large to be a time at all counts as such.
- **Side by side.** `Net::download_all` fetches many files at once, eight at a time per server (name and port). The first error ends the others, whose unfinished files stay for the next try. Two downloads of the same content wait for each other, because they share the unfinished file.
- **Cancel.** A `CancellationToken` ends a download at once, also while it waits for a server or for a pause, and its unfinished file is deleted. `download_all` returns only when every download has come to rest.
- **Progress.** A `Transfer` counts the bytes that are expected and the bytes that are on the disk, for all downloads that share it. It can be read at any time, and goes back when a part has to be fetched again.
- **Every request** carries the User-Agent `Namhto/mc-launcher/<version> (github.com/Namhto/mc-launcher)`, the form Modrinth asks for. A download asks for the bytes as they are, without compression, since the hash is made of those.
- **A question.** `Net::post_form` sends a form and `Net::post_json` JSON, as the sign-in needs them, and both give back the status and the answer, at most 256 KB of it. It is asked once: a code of Microsoft works one time only, so trying again is for the player. It never follows the server to another address, because the question holds secrets, and nothing of the question or the answer is in an error. When a service asks for quiet (`Retry-After` with 429 or 503), it gets it, for five minutes at most. A short quiet is waited out before the next question; one that is longer than the silence a server is allowed (30 seconds) ends the next question at once with a message that says how long to wait, because a player who pressed a button should not sit through it. `Reply::trouble` is the error for a service that is busy or broken.
- **Errors** have the codes `network` (trying again later can help), `unavailable` (the server will not give the file), `wrongContent` (not the file that was described) and `cancelled`. The messages name the service as the player knows it (Mojang, Microsoft, Xbox Live, Modrinth, Fabric, GitHub, GitLab, by the end of the server's name in `net/address.rs`) and say "the download server" or "the server" for any other; they never name a server (user decision, 25 Dec 2026). The service is the one that was asked first. Details and log lines name the address without its query, which can hold a key, without a user name and a password, and cut to 200 characters; when the launcher was sent on, they also name the server that answered. A refused address is shown as it was read, part by part, and a text that cannot be read as an address is shown without anything before its last @, or not at all when an @ follows its first `?` or `#`; in such a text an @ written as `%40` counts as one. An address with an @ after its server, in the path, the query or the fragment, is refused and not shown at all: it is what is left of a user name and a password written with a `/`, a `?` or a `#` in it, or with a number that reads as a port, and what then looks like the server is the user name (user decision, 25 Dec 2026). An address that needs the sign there writes it as `%40`, which is a sign like any other in an address that can be read: a user name and a password written wholly in such codes are not recognised there. The rule is for the address the launcher is given. An address a server sends it on to may hold an @ after its server, as signed addresses do, and nothing of that address but its server is named.
- **Settings** for all these numbers are in `net::Settings`. `Core::net` gives the network of the running core, made when it is first asked for. `Core::with_network` makes a core with other settings; the tests and the command-line binary use it. `Core::with_outside` also takes the addresses of the sign-in and the browser.

### The sign-in

`crates/core/src/auth.rs`. So far it goes as far as the token for Minecraft (stories E3-1 to E3-3); the licence and the profile follow in E3-4.

- **The way.** The authorization code flow with PKCE for a public client. `Core::start_sign_in` opens a port, sends the browser to Microsoft with a drawn `state` and the SHA-256 of a drawn verifier, waits for the code, and exchanges the code and the verifier for the tokens. The page always asks which account it should be (`prompt=select_account`).
- **The port** (`auth/doorway.rs`) is drawn anew for each sign-in, listens on `127.0.0.1` and `[::1]` only, and is closed when the sign-in ends. When another program holds the same number at the other address, another port is drawn, because the browser may try either for `localhost`. Only a request with the right `state` counts; anything else gets an error page and the wait goes on. The page the browser shows at the end has no script and says that the tab can be closed.
- **The code for another device** (`auth/code.rs`) is the way for a player whose browser does not come back. `Core::start_sign_in_with_code` asks Microsoft for a code (the device authorization grant, RFC 8628), shows it with the address to type it at, and asks for the tokens until the code is used, refused or too old. It waits between two questions as long as Microsoft says, and 5 seconds longer each time Microsoft wants to be asked less often. Five questions in a row without a proper answer end it. It takes the place of a sign-in in the browser that is going on, whose port is closed then; the browser never takes the place of a code. Both ways end with the same tokens in the same place. The code and the address are shown only when they look like some, and the code that stands for the launcher (`device_code`) is a `Secret`.
- **How far it is.** The state is `signedOut` (with the problem that ended the last sign-in), `inBrowser`, `finishing`, `gettingCode`, `withCode` (with the code and the address), `askingXbox`, `askingMinecraft` or `signedIn`. `signedOut` also names the step that failed (`microsoft`, `xbox`, `licence`), for the list on the screen; a sign-in that the player stopped failed at none. Every change is one `signIn` event, and the command `sign_in_state` gives the present one. The state holds no token and nothing made of one.
- **Xbox Live and Minecraft** (`auth/chain.rs`). Microsoft's token goes to Xbox Live, its token to XSTS, and that one to Minecraft's services, which give the token that starts the game. XSTS refuses an account with a number, and the numbers that the Minecraft Wiki explains to a player (no Xbox profile, a child, the region, the proof of age, a ban) have a message of their own; any other gets the general one, and its number is in the log. When Mojang has not approved the launcher, Minecraft's services say so, and the message tells the player that the account is not the reason. How these services answer was read on the Minecraft Wiki on 25 Dec 2026, except for the refusal of a launcher that is not approved, which nobody has seen here yet.
- **How it ends without a player.** The launcher cannot see that a tab was closed. The screen offers Open the page again and Cancel all the while, and after 15 minutes the sign-in ends by itself and says so. That is long enough to set a new password on the way.
- **Tokens** are of the type `Secret` (`auth/secret.rs`), which prints as `[secret]` and cannot be serialised. They are in memory only, the one for Minecraft with the time it ends (24 hours). E3-5 keeps Microsoft's refresh token in the credential store, and no other.
- **Commands** for the UI: `sign_in_state`, `start_sign_in`, `start_sign_in_with_code`, `open_sign_in_page`, `cancel_sign_in`.
- **Crates.** base64 (the form PKCE wants) and getrandom (the drawn values, from the system).

### Tasks

`crates/core/src/task.rs`. Everything that takes long runs as a task: `core.tasks().start(title, work)` gives its number at once, and the work goes on in the background.

- **What a task is.** A number, a title for the player ("Snapshot testing: getting the game"), a state (`running`, `cancelling`, `finished`, `cancelled` or `failed` with the error), a stage in words for the player, a percent, the bytes done and expected, the moment it ended in whole seconds, and the number of its ending, counted over all tasks, which says which of two tasks ended last when both ended in the same second. What is not known is left out. The stage of a finished task is the line that says what came of it ("Downloaded and checked").
- **The work** is a function that gets a `Step` and is called once for every try. Through the step it says its stage and its percent, hands `step.transfer()` to the network, which counts the bytes, and watches `step.stop()`. The percent follows from the bytes unless the work says one itself.
- **Events.** Every change of a task is one `task` event that carries the whole task, so the UI keeps no state of its own and a missed event is healed by the next one. The events of a task leave in the order of its changes; for that they are sent while the list of tasks is held, so whatever takes the events (`Outlet::send`, with the log file and the filter) may not ask the tasks for anything while it does. While a task runs, its bytes are read five times a second and an event is sent only when a number changed. `tasksGone` names the tasks that were taken out of the list. The UI subscribes first and then asks for the list with the command `tasks`; for a task that an event spoke of meanwhile, the event counts.
- **Cancel** is asked of the work and not forced on it: the task shows `cancelling`, the work ends as soon as it can, removes what it had begun (the network deletes the unfinished file, also one that an earlier try left), and answers with the code `cancelled`. Only then is the task `cancelled`, and it shows no numbers any more. Once Cancel was asked for, the task ends as `cancelled` whatever error its work answers with, since the player stopped it; another error than `cancelled` is logged as a warning, and what such work left in the cache stays there (a download that had failed just before Cancel reached it keeps its unfinished file like any failed download). Work that gets done all the same ends as `finished`. Work that answers `cancelled` when nobody asked has failed. Work has to heed the stop signal: a task whose work does not stays `cancelling` until the launcher closes. Cancel on a task that is not running does nothing. When a try ends, in whatever way, its stop signal is set, so that nothing the work started goes on by itself; and nothing an earlier try left running can change the task.
- **A failure** leaves the task in the list as `failed`, with the message of its error and the numbers it had reached; the detail of the error goes to the launcher log, with the title of the task. The message is what the tray shows, so the work says in it what failed and what state things are in: `Error::with_state` adds that sentence to an error from deeper down ("Nothing was changed, the old Jade is still in place."). Work that panics ends the same way, with the code `internal`. `retry` runs the work again under the same number: what was fetched so far is still in the cache, so a download goes on from there. The tray offers Retry for every code but `invalidInput`, where the same request is refused the same way. A failed task stays until the player dismisses it; its unfinished file then stays in the cache for the next download of the same content (see `data-model.md`).
- **The list** lives in memory, in the order the tasks were started, and is in no file: nothing of it is there after the launcher was closed. Of the finished and cancelled tasks it keeps the 50 that ended last, by the number of their ending.
- **Where it runs.** The tasks have a tokio runtime of their own with four threads, made with the first task, so the core does not depend on who calls it: the app, the command-line binary and a test start tasks the same way. Tasks run side by side. Work that blocks must not sit on one of these threads, or the other tasks stand still: `store::read` and `store::write` block, for up to half a second when another program holds the file, and so does every other call for a file, so a task runs them in `spawn_blocking`, as the network does with its own files. A rule such as "one change to an instance at a time" belongs to the feature that starts the task.
- **Commands** for the UI: `tasks`, `cancel_task`, `retry_task`, `dismiss_task`, `clear_finished_tasks`.
- **Not there yet:** the question before the launcher closes while a task runs, which the mockup names, and progress on the button that started a task. Both come with the first features that start tasks.

## Core modules

| Module | Owns | Epics |
|---|---|---|
| auth | Microsoft sign-in, the Xbox Live and XSTS exchange, the Minecraft token, renewal, several accounts, the credential store. | E3 E15 |
| profile | Licence check, player profile, skin upload and reset, capes, request throttling. | E3 E15 |
| meta | Version manifest, version description parsing, rule evaluation, merging a loader profile over vanilla, Java runtime choice. | E4 |
| install | Download plan for client, libraries, assets and Java. Verify and repair. The shared store. | E4 E18 |
| instance | Create, list, change, duplicate, delete. Folder layout and per-instance settings. The move-up flow, which joins presets, packs, settings and world upgrade. | E5 E14 |
| launch | Pre-launch checks, the command line, the game process, log stream with token removal, exit and crash handling. | E6 E18 |
| loader | Fabric Meta, loader versions, profile install, adding and removing a loader. | E7 |
| content | The content source interface and its Modrinth client. Search, install with dependencies, updates, hand-added files, the lockfile. Used for mods, resource packs, shader packs and data packs. | E8 E11 E23 |
| preset | Preset files, the resolver, plans and applying them, export and import. | E9 E17 E23 E24 |
| world | Reading saves, backup and restore, import and export, upgrade checks and upgrade by copy. Copying data packs from an instance's shelf into a world and out of it. | E12 E23 |
| jvm | Java settings in three layers, the memory slider's limits, explaining and testing extra options. Hands the final Java options to `launch`. | E6 E10 E18 |
| modpack | Reading and checking Modrinth pack files, installing a pack as an instance, pack updates, exporting an instance as a pack. | E13 E17 E24 |
| server | The server book and its scopes, reading and writing each instance's `servers.dat`, status requests, joining through quick play. | E16 |
| options | Reading and writing `options.txt` key by key, copying groups of settings between instances, keeping them in step. | E14 E21 |
| history | History points and going back to one, and the search for a broken mod. Both work on the lockfile and the on and off state of mods. | E20 |
| gallery | The index of screenshots across instances and their thumbnails. | E21 |
| import | Finding and reading other launchers' folders on first run. Read-only towards them. | E22 |
| settings | The settings of the launcher as a whole, in `launcher.json`. | E2 E19 |
| net · task · store · log · text · browser | Shared services: verified downloads with retries and rate limits, the task queue with progress and cancel, atomic JSON files with schema numbers and locks, the launcher log with its filter, the words for the player, and opening a checked address in the player's browser. | E1 E2 E3 |

## Outside services

| Service | Used for | Notes |
|---|---|---|
| Microsoft identity platform | Sign-in for personal accounts: authorize, token and device code endpoints of the `consumers` tenant. | Needs an Entra app registration as a public client, with no secret. Minecraft API access is approved by hand through `aka.ms/mce-reviewappid`. |
| Xbox Live | User token and XSTS token. | XSTS errors identify accounts without an Xbox profile, child accounts, regions and bans. |
| Minecraft services | Game token, entitlements, profile, skins, capes. | About 200 requests per 2 minutes. Hitting that limit again and again with skin uploads can get an account suspended, so changes are throttled and never retried automatically. |
| Mojang metadata and CDN | Version manifest, version descriptions, client jars, libraries, assets, Java runtimes. | Every file comes with a SHA-1 and a size. No key needed. |
| Fabric Meta and Maven | Loader versions per game version, launch profile, loader libraries. | Supports game versions from 1.14. Loader 0.20.1 is the stable one today. |
| Modrinth API and CDN | Search, projects, builds per game version and loader, lookup and update check by file hash, downloads. | 300 requests per minute, an identifying User-Agent is required, files come with SHA-1 and SHA-512. Modpacks are `.mrpack` files whose index lists each file with both hashes. |
| Game servers the player listed | Status request: players, version text, icon. | Sent only to servers in the server book. The answer is written by the server, so it is shown as a hint. |

## Security and compliance

- Tokens exist only in memory and in the OS credential store. A filter removes anything token-shaped from every event and every line of the launcher log ("The launcher log" above), and gold scenario G0-6 scans the data folder and the output for marked secrets.
- The game takes its access token on the command line, as every launcher must pass it. It lasts 24 hours, and the Logs screen and copied text never show it.
- Every download is checked against a hash that arrived over HTTPS from the service's own metadata. Archives from players (worlds, packs) are checked for unsafe paths before use.
- The network asks over https only. The tests and the command-line binary switch on plain http to an address of this computer written as a number (`127.0.0.1`), where the test server is (`net::Settings::http_to_this_computer`); the installed app never does. An address with a user name or a password is refused, and so is one with an @ after its server, which is a user name and a password that were misspelled; this holds for the address the launcher is given, not for one it is sent on to. A server may send the launcher on to another https address, at most ten times, and never to plain http. A server on the internet cannot send it to an address that names this computer or the network around it: `localhost`, and loopback, private and link-local numbers. A name that leads there through the name service is not seen by this rule; what protects then is that the answer is thrown away unless it has the expected hash. Where a file comes from after being sent on does not matter for its content, which is checked by hash.
- Nothing bounds how long a download may take as a whole: a server can send slowly without ever being silent for 30 seconds. Whatever starts downloads therefore runs them as a task, which the player can cancel.
- The network does not decide where a file may go. Whoever asks for a download keeps its place inside the data folder.
- A download never writes more than the expected size, so a server cannot fill the disk.
- Mods are programs. The launcher shows where each one came from and marks local files it cannot identify.
- A modpack file is treated as untrusted: paths that leave the instance folder are refused, downloads are limited to the hosts Modrinth allows, and every file must match both of its hashes.
- Java options can start other programs. The launcher checks the Java options of an imported preset, and of an instance imported from another launcher. Options that only tune Java are on at once. An option that can load or run other code (for example `-javaagent`, `-agentpath`, `-agentlib`, `-Xbootclasspath`, `-XX:OnError`, `-XX:OnOutOfMemoryError`, or an `@file` of further options) is named with a warning and stays off until the player turns it on. The exact list is fixed when story E17-2 is built. A pack file carries no Java options.
- Other launchers' folders are only read during the first-run import. Their account and sign-in files are never opened.
- The web view loads no remote content, and the UI can call only the listed core commands and listen to the core's events (`src-tauri/src/bridge.rs`, `src-tauri/capabilities/main.json`).
- The web view is not sealed against other programs of the same user: WebView2 opens a debugging port, on this computer only, in any build when the environment it starts with asks for one, and the end-to-end scenarios rely on that. Such a program can call what the UI can call, so **no command and no event may ever hand the UI a token or another secret**. Released builds keep honouring that variable (decided in E3-1): a program that can set the environment of the launcher runs as the same user and could read its memory or replace its files anyway, and the scenarios can then test the very file a player gets.
- `MC_LAUNCHER_DATA` in the environment decides where any build keeps its data, and later the Java, libraries and mods it runs. Only a program of the same user can set it, and released builds keep honouring it for the same reason (decided in E3-1).
- `MC_LAUNCHER_TEST_SERVICES` and `MC_LAUNCHER_TEST_BROWSER` put a stand-in in the place of Microsoft and of the browser (`src-tauri/src/outside.rs`). The code that reads them is in builds with debug assertions only, so no variable can send a player's sign-in elsewhere in a released launcher.
- No game file is redistributed. Everything is downloaded from Mojang when an instance is installed, for an account that owns the game. A released launcher has no way to play without a licence; the demo launch of story E6-5 exists in development builds only.
- The app shows "Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft." and does not use Minecraft as its main name.
- No telemetry by default. Logs and crash reports stay on the computer.

## Testing and risks

### How it is tested

- Pure logic has unit tests on recorded real data: rule evaluation, profile merging, command building, the preset resolver, upgrade checks. Mojang's version descriptions for 26.4.1, 1.21.11, 1.20.1, 1.16.5 and 1.8.9 are recorded in `crates/core/tests/fixtures/mojang/versions`, byte for byte.
- Network code runs against a local test server (`crates/test-server`): retries, timeouts, rate limits, hash mismatches, going on after a cut connection, cancel. The tasks are tested with the same server: progress in bytes, cancel in mid-download, a failure and its second try.
- An isolation test starts two instances and proves that neither wrote outside its folder.
- A scripted run installs and starts five game versions from 1.8.9 to the latest before each release.

### Risks

| Risk | Response |
|---|---|
| The app ID approval has no promised turnaround | Request it in M0 (E1-9). Install and launch are built against the development demo launch (E6-5) meanwhile. |
| Mojang changes formats again, as in 26.1 | Parse defensively, keep fixtures per era, run a nightly check against the newest snapshot (E4-2). |
| Mods lag behind new game versions | The resolver reports gaps and the launcher offers to add a mod when its build appears. |
| Very old versions behave differently | Vanilla from 1.8.9 is in scope. Anything older is best effort and clearly marked. |
| Unsigned builds trigger Windows warnings | Code signing is part of M6, before any public release. |
| A Java option stops the game from starting | Options are tested with the instance's own Java before launch, and a failed start offers one run without the extra options (E10-2). |
| A pack update overwrites what the player changed | Settings files changed since the install are kept and listed, worlds are backed up first, and the update can be undone (E17-3). |
| A server's version answer is wrong or vague | It is only ever a hint. The player's choice of instances is never blocked (E16-4). |
| Copied settings make an older game reset its settings | Settings are written key by key, and the target keeps its own version line (E14-2). |
| A file needed to go back is gone from Modrinth | The plan checks that every file is available before anything changes, and replaced files stay in the download cache until clean-up (E20-1, E18-2). |
| The mod search reports the wrong mod | Mods are only tested together with what they need, the player confirms each round, and the original state is always put back (E20-3, E20-4). |
| A data pack made for another version breaks a world | Worlds are backed up before a pack is added or removed, and the upgrade checks look up each pack for the target version (E23-3, E23-6). |
| A web view of another system places a menu differently | The More menu relies on CSS anchor positioning and the top layer, which WebView2 has. The web views of macOS and Linux are checked with E25-3. |
| A player does not find an option that sits one step deeper | A closed section says what it holds, one switch shows everything, and new players are watched on four common tasks (E2-1, E19-6, E19-7). |
| Another launcher changes its folder layout | Import code is small, tested against recorded samples, and fails by listing what it could not read (E22-3). |
| Synced or very long folder paths on Windows | The default data folder sits outside cloud-synced locations, and the move flow warns. |

## Sources of the facts

Version numbers, mod builds and sizes were read on 24 Dec 2026 from Mojang's version and Java runtime manifests, Fabric Meta and the Modrinth API. Sign-in steps, profile endpoints, the save format and quick play follow the Minecraft Wiki pages Microsoft authentication, Mojang API, Java Edition level format, Java Edition 26.1 and Quick Play. The modpack format follows Modrinth's Modpack Format page. The server list file and the status request follow the wiki pages Servers.dat format and Server List Ping. Game settings and the official game folder follow the wiki pages Options.txt and .minecraft. Data packs follow the wiki page Data pack. Features were compared with the Modrinth App through its changelog up to version 0.25.1.

Check these again before relying on a number or an endpoint: they are a reading of that day, and the services change.
