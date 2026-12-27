# UI conventions

Collected on 24 Dec 2026 from the mockup canvas and from what the user decided in conversation. These apply to every screen, including ones that have no mockup yet. Which screen shows what is in `screens.md`.

## Simple by default

This is the rule the user set for the whole interface: "Default options should be enough for most players, but allow further customization for advanced users. Show high level / common features by default, hide more advanced features into deeper screens or menus."

- There is one interface, not a simple mode and an expert mode.
- A screen opens on the common task, with the choices already made.
- Less common controls sit one step deeper, in one of three places, the same on every screen:
  - a closed **More options** section, which says in one line what it holds and shows a **Changed** tag when a value inside differs from its default;
  - a **More** menu, at the end of a tab row or as a "⋯" button on a list row;
  - a details switch that adds columns to a list. It is an entry of the More menu of that list.
- Nothing is reachable only by a shortcut or a right-click. Each setting and action is at most two steps away from its screen, through controls that can be seen: open the More menu, choose; or open More options, change.
- Every option stays reachable. One switch in Settings, **Always show more options**, opens every More options section and every details column.
- Default views show no folder paths, build names, player IDs or hashes. Those sit in details, where each can be copied (`src/parts/Detail.tsx`); in a details column of a list the text can be selected. One exception, decided by the user on 25 Dec 2026: the message at the start that the data folder cannot be used names that folder, because it is hidden and the player has to find it. The launch command on the Logs screen is another one, as the mockup draws it: that screen is itself behind the More menu, and whoever helps a player asks for the whole command.
- Each screen has one main action, and only that action has a filled button. It may repeat on each card or row. On Instances and inside an instance it is Play, so New instance and the actions of a tab, such as Add mods, are outlined (user decision, 25 Dec 2026). While nobody is signed in, nothing can be played there: Play is greyed, and Sign in is the filled one (user decision, 27 Dec 2026). On Instances without any instance, and on every other screen outside an instance whose list is empty, the one button is the main action. The task tray lies over the screen and does not count.
- An empty list shows one sentence that says what the list is for, and one button. There is no tour.

## Fixed wording

The one word list of the launcher. The user chose these words. Use them in the UI, in code comments that name UI parts, and in messages. `src/text/words.test.ts` reads this table and fails when a text uses a word of the column "Not". A word there with a note in brackets is wrong in that one meaning only, and is left to the review.

| Use | Not | Notes |
|---|---|---|
| More options | Advanced, Preset options, More filters | The label of every closed section. Other disclosure labels that name their content stay, for example "Choose instances myself" and "Another version". |
| Vanilla | Plain Minecraft | An instance without a mod loader. |
| Logs | Console, Launch console | The screen and its buttons. The mockup file is still called `Console`. |
| Instance | | One game version, set up in a folder of its own, with its own mods, packs and worlds. |
| Instances | Library (as the name of the screen) | The main screen and its item in the sidebar. |
| Preset | | A list of mods and data packs. It holds no files: they are chosen for the game version it is applied to. |
| Modpack | | A finished set of mods and settings that someone published for one game version. It installs as its own instance. |
| Data pack | | A pack that changes the rules or the content of a world, with or without a mod loader. |
| Shelf | | Where an instance keeps its data packs until the player picks the worlds that use them. |
| Go back | Restore (of an instance), Roll back | Going to an earlier point in an instance's history. |
| Restore | | Only for world backups. |
| Too old | Incompatible, Blocked | The status of a resource pack far behind the game version. It is a hint and must never stop the player from turning the pack on or off. |
| MC Launcher | The launcher | What the launcher calls itself in every text (user decision, 26 Dec 2026). Working title. Tagline: "The last and only launcher you will ever need for Minecraft: Java Edition". |

Other wording rules:

- Labels say what a choice does, in plain words, and name the technical term second: "With mods", which adds Fabric. Memory is "6 GB", not `-Xmx6144m`.
- The app shows this line: "Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft." Minecraft is never the main name of the app.
- A date has the month as a word, "17 Dec 2026", in the language of the texts (`src/text/day.ts`).
- No emoji in the interface.
- The button that copies what a problem report needs is called **Copy diagnostics**. It sits on the Settings screen under "When something goes wrong", which says in plain words what is copied. The Settings mockup does not draw it; E19-1 finds its final place.
- A message about a download that failed names the service as the player knows it: Mojang, Modrinth, Fabric, GitHub or GitLab. For any other server it says "the download server". It never shows the name of a server; that is in the detail and in the log (user decision, 25 Dec 2026).

## Writing a text

Every text a player reads or hears from a screen reader is in `text/en/ui.json`, or in `text/en/core.json` when the core says it (user decision, 25 Dec 2026). The code names it by its key; how that works is in `architecture.md` under "Texts".

- A key names the place and the use, not the words, with a dot between: `task.cancel`, `screen.presets.line`. The texts of one part stand together.
- A sentence is one text, with names in braces for what changes: `"Stopped at {time}"`. It is never put together from pieces, because another language orders and bends them differently: a server without a name has a sentence of its own beside `"{service} is busy."`. Only names and numbers go into braces. A list is the one exception: a text may end in a colon and the items, each of which is a text of its own with its number in brackets: "Downloaded again: game files (1), libraries (2)". Nothing in it has to be bent to fit the rest.
- Two places share a text only when they mean the same thing. Two buttons that both say "Cancel" for different reasons may need two words in another language.
- A text of the UI with a number has an entry for one and for more: `{ "one": "{count} task running", "other": "{count} tasks running" }`.

## Colours

The values below are in `src/tokens.css`, the one file that every style sheet takes them from.

The mockups are drawn in a dark theme. The accent is violet. The user asked to drop an earlier green and teal accent because it "looks like modrinth too much": do not go back to green or teal. Copper is the second colour and means "needs attention".

| Role | Value |
|---|---|
| Window background | `#1F2128` |
| Sidebar | `#191B21` |
| Surface (cards, tables, sections) | `#272A33` |
| More options section; its hover | `#23262E`, `#2A2D37` |
| Tile; hover; menus and the current item of the sidebar | `#343846`, `#30343F`, `#2C303A` |
| Lines and borders; around menus and in dashed frames | `#3A3F4C`; `#4A4F5C` |
| Text | `#ECEAE4` |
| Muted text | `#AEB2BE` |
| Accent (primary button, selected tab, links) | `#B197F7` |
| Accent, hover | `#CDBBFB` |
| Accent, dim | `#5B4A9E` |
| Accent, soft background (selected card) | `#2A2540` |
| Text on accent | `#17122B` |
| Attention (copper): text and icon | `#E39A62` |
| Attention: border and background | `#8A6444`, `#2E2A27` |
| Danger text (Delete, Remove) | `#F2A29C` |
| Over the window, below a question | `#000000`, two thirds of it |

Text and its background keep a contrast of at least 4.5 to 1. A light theme is planned (Settings has a theme choice) and has no mockups yet; the planning documents used `#5B3FC4` as the violet on a light background.

## Type and shape

- **Inter** for the interface (weights 400, 500, 600). Most text is 14px, secondary lines 13px, table heads and small labels 12px, the title of a section on a screen 15px, the opening line and the card title of sign-in 16px.
- **JetBrains Mono** for versions, file names, paths, IDs and log lines.
- **Jersey 20** for the app name and screen titles (25px for the app name in the sidebar, 36px for a screen title, 28px and 56px on sign-in, larger also on the first-run import).
- Corners: 4px on buttons and fields, 6px on cards, sections and menus, 3px on small tags.
- Every click target is at least 44px high and wide. Inline text links are the exception.
- What has the keyboard shows a ring of 2px in the hover colour of the accent, the same on every control. A part may move the ring and never removes it.
- The mockup frame is 1280px wide; nothing scrolls sideways at that width. The sidebar is about 216px.

## Shared parts

Build each of these once and use it everywhere. A part that only one screen has so far may stand in the files of that screen, as named here. The story that brings its second user moves it to `src/parts/` and does not copy it.

- **Sidebar.** The app name, then Instances, Presets, Modpacks, Servers, Screenshots and Settings. Below them: what is running now, the task tray button ("2 tasks running", and "1 failed" beside it in copper), and the signed-in account. The sign-in screen has the whole window and no sidebar. The mark beside the app name is the violet block of the mockups, which is also the icon of the app (`src-tauri/icons/icon.svg`; user decision, 27 Dec 2026). The pictures of the README keep the play mark for now. While nobody is signed in, the account item says "Account" and "Not signed in" with a plain silhouette, "Sign in again" when the renewal of the session ended the sign-in of a player who did not sign out (Microsoft wants to see them, or the account no longer owns the game), until the launcher is closed, and "Signing in" while a sign-in is going on. After that it says the player's name and "Microsoft account", with the face of the player's skin (`src/shell/Face.tsx`), or the silhouette when the launcher could not get the skin. The player ID is not shown there. The current item has its own background; the account item also gets a border in the accent colour. When the last task is taken away while the keyboard is in the task tray, the keyboard goes to the current item.
- **Primary button.** For the main action only: accent background, dark text, 44px high. Other actions are outlined buttons or sit in a More menu. Both are `src/parts/Button.tsx`.
- **Row for a mod, modpack, resource pack, shader pack or data pack.** The project's own icon (28px), its name, one line of plain words, then status and a switch. The same row in every list. A server shows the icon it sends in its status reply.
- **Sections of a settings screen** (`src/parts/sections.css`). The boxes with a heading and their columns, for the settings of the launcher and of an instance.
- **Choice** (`src/parts/Choice.tsx`). A line of a settings screen, or the filter of a list: the name on the left and a select of 220px on the right, which goes below the name where there is no room. A change applies at once; there is no Save button. When it cannot be saved, the old value is back and a message at the top of the screen says why. `makeKept` (`src/parts/useKept.ts`) makes the hook for such a screen, which saves the changes in their order. A name or another text is saved when the player leaves its field or presses Enter.
- **Top of a screen** (`src/shell/ScreenHead.tsx`). The title, which takes the keyboard when the screen opens, one line about the screen, and on the other side what the player can do on the screen as a whole, such as New instance.
- **Search and filter of a list** (`InstancesScreen.tsx`). The search is a field with its name inside, in the top of the screen. The filter is a row of buttons with the number of each, of which one is pressed (`aria-pressed`). A list whose filter has two or three values with a number each has this row; one with more values, or in a narrow place, has a Choice. While the list is not known, there is no number, no search and no filter. When nothing fits, the screen says so and has one button that shows everything again.
- **The picture of an instance** (`src/instances/Block.tsx`). The block of the mockup `Main` in one of its seven colours, which goes with the name of the folder. Nobody chooses it, and it means nothing.
- **Question** (`src/parts/Dialog.tsx`). Asks before something is done that takes a decision, over the whole window: the question as its title, a line that says what will happen, Cancel, and the button that does it, with the word of the menu entry that led here. What takes something away is outlined in the colour of danger. Escape is Cancel, Enter in a field presses the button, and a refusal stays inside. While the core answers, the question says what is being done and cannot be left, because Cancel would not stop it any more.
- **Progress on a button** (`progress` of `src/parts/Button.tsx`, `src/tasks/going.ts`). While the work of a button goes on, it says how far that is in place of its name, "Downloading 62%", on the soft accent ground with the share filled in, and a press opens the task tray. Its name for a screen reader begins with the words on it and goes on with the instance: "Downloading 62%: Survival. Open tasks". It is the same button before and after, so it keeps the keyboard. Without a number it says "Downloading", and "Cancelling" after a Cancel. An instance has one piece of work at a time, so Play shows whatever runs for it, a check of the files too. Check game files, a line of More options, says how far its own check is in place of its name, without the filled ground, and below it that a press shows the tasks. While something else runs for the instance no check begins: the line says that, and a press shows the tasks. While an instance is started the button says "Starting", or "Downloading 62%" while something of the game is fetched, and a press opens the logs of the instance, where the steps are.
- **A game that runs** (`src/launch/Running.tsx`). In the sidebar a violet item for each, "Running · 12 min" with the name of the instance, which leads to its logs. Its card has a violet border, "Running for 12 min", and Logs in the place of Play. The top of the instance says "12 min · started 12:01" and has Stop game in the place of Play, outlined in the colour of danger. Stop asks first ("Keep playing" and "Stop game"), because what the game has not saved is lost. During the first minute there is only "Running", and "Stopping" once it is being stopped. Play, the progress and these are one button, which keeps the keyboard. An Enter that is held down presses a button once, so that "Stop game" in the question does not go on to press Play. When the game goes while the question is open, by itself or after "Stop game", the keyboard goes to the title of the screen, so that an Enter meant for the question does not press Play.
- **Closing the launcher** (`src/tasks/ClosingQuestion.tsx`). While something runs, the question "Close MC Launcher?" lists it, with "Keep it open" and "Close". After Close it says that it stops what runs, and cannot be left any more. Without a running task it closes at once.
- **Tabs** (`.tabs` in `src/instances/instanceScreen.css`). The parts of an instance: links in a row, the open one in bold with a violet line below it.
- **An option that does something** (`.option`, the same file). A line of More options with its name and one line about it, pressed as a whole, such as Check game files. What came of it stands below.
- **Way back** (`.screen-back` in `src/shell/shell.css`). A screen that opens from another one has "Instances / New instance" above its title, with a link to where it came from. The link can be pressed over 44px, and takes only the height of its line.
- **Problem** (`src/parts/Problem.tsx`). What went wrong and what to do about it, in copper, at the top of what it belongs to. A screen reader hears it at once. Where the button that it answers can be far below, the window scrolls to it (`toView`). What the player stopped on purpose, here or on the page of a service, is no problem: it is said in a plain card. The core gives it the code `cancelled`.
- **Switch.** A real button with `role="switch"` and a label that names what it switches.
- **Tiles** (`src/parts/Tile.tsx`). A choice between a few ways to go, side by side: each has its name and a line that says what it means, and the chosen one is violet.
- **More options section** (`src/parts/MoreOptions.tsx`). A closed `details` element with a one-line hint and the Changed tag, as described above. The part has no way to give it another label. A closed section that explains and has no controls, such as "What is MC Launcher doing?" on the sign-in, is the part under it (`src/parts/Fold.tsx`), which takes its title from the screen. The screen says what the line is and whether a value inside differs from its default; both stay when the section is open.
- **More menu** (`src/parts/MoreMenu.tsx`). A menu that opens under its button, aligned with the right edge of it, and stays inside the window: where there is no room it opens above the button or towards the right, and when it fits neither above nor below it stands on the lower edge of the window. A menu without entries has no button. Its button is outlined, or looks like a tab at the end of a tab row, or is the "⋯" of a list row, which is then called "More for Sodium". Only one menu is open at a time. Destructive entries (Delete, Remove, Detach) come last, after a divider, in the danger colour. Enter, Space or the arrow down opens it at its first entry, the arrow up at its last; the arrows, Home and End move in it. Escape and a chosen entry close it and give the keyboard back to the button, Tab closes it and goes on from there, and a press elsewhere only closes it. A name longer than the menu is wrapped. In a tab row it can lead to a screen of its own: while that one is open, the button names it, "More: Logs", and looks like the current tab.
- **Details switch.** An entry of the More menu of a list that shows or hides its extra columns, named after them: "Show versions and sources", as the mockups have it. It has a tick while the columns are shown, and a screen reader says whether it is on.
- **Detail** (`src/parts/Detail.tsx`). A folder path, the name of a build, an ID or a hash: its plain name, the value in JetBrains Mono, and Copy. Below the row it says that the value was copied, until something else is or the value changes. It belongs into a More options section or a screen of details. In a details column the value stands without a Copy button, and its text can be selected.
- **Plan lines.** Before a change that touches many files (apply a preset, update a modpack, move up, go back), the screen shows a few lines that say what will happen and one button. The full list sits one step deeper.
- **Status words.** Up to date, Update available, Installed, Too old, Changed, Needs you. Status is always a word, never colour alone.
- **Task tray.** Long work runs as a task with progress and Cancel. A failed task stays in the tray with Retry. The tray opens beside the sidebar from the button at its bottom, and closes on a click elsewhere, on Escape and on the button. The button says "2 tasks running" and "1 failed", or "Tasks" when nothing runs, and is not there when the launcher has no task to show; it has the soft accent background of the mockup only while its tray is open. The groups are Running, Needs you and Finished, the last with the task that ended last on top. A task that has no number yet says "Starting" and its bar moves instead of showing a share. Each failed row has its own filled Retry, as the mockup draws it: the rule of one primary button per screen does not count the rows of the tray. Retry is not offered when the task was refused for what it asked (`invalidInput`), since a second try ends the same way; such a row has Dismiss only. When a button goes away with what it was for, the keyboard stays in the tray: on the row of the same task, or else on the row after it, or the one before, and on the tray itself when no such row is left. It goes to the row and not to a button in it, so that a key held down does not press what has just appeared there (Cancel in the place of Retry). Where movement is not wanted, the bar of a task without a number is dashed and stands still. A size is written in KB, MB or GB with 1024 as the step, as Windows does, and is cut off and not rounded ("148 of 239 MB"); a time of day is written in the short form of the language of the computer ("14:20" and "09:05", or "2:20 PM" and "9:05 AM").

Accessibility is part of every story, not a later pass: real buttons, links and labelled inputs, a name on every control, keyboard reach for everything a mouse can do, and the contrast and target sizes above. E19 holds the stories that test this across the app.

## The mockups

- Canvas: [Minecraft launcher mockups](https://claude.ai/artifact/W3kZBFa1xtfV9jHRxhYFLJ), 31 artboards. A single screen opens at `…#artboard-<Key>`, with the keys listed in `screens.md`.
- The sources live in the canvas artifact, as `project/<Key>.dc.html` plus `project/canvas.json`. They are not in this repository. Read them from the artifact when a screen is built: the inline styles carry the exact sizes and spacing.
- The mockups are static. Only menus, More options sections and links between artboards react. Instances, mods, servers, versions and numbers on them are example data, partly invented.
- The mod and pack icons on the mockups are the projects' real Modrinth icons, stored as images of the canvas. The server icons are drawn for the mockups.
- `docs/mockup-check/check.sh <work dir>` runs every artboard in headless Edge and checks it: script errors, images, names on buttons and fields, sections and menus opening, 44px targets, sideways scroll, content against the frame height, links between artboards. `shot.sh` there takes screenshots with menus open. The header of `check.sh` says what the work folder must hold. Run it before the canvas is updated.
