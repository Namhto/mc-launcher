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
- Each screen has one main action, and only that action has a filled button. In a list with the main action on each entry, one entry has it filled (rule 5 of "Window sizes and hierarchy"). On Instances and inside an instance it is Play, on Instances filled only for the instance played last ("Instances: cards or a list"), so New instance and the actions of a tab, such as Add mods, are outlined (user decision, 25 Dec 2026). While nobody is signed in, nothing can be played there: Play is greyed, and Sign in is the filled one (user decision, 27 Dec 2026). On Instances without any instance, and on every other screen outside an instance whose list is empty, the one button is the main action. The task tray lies over the screen and does not count.
- An empty list shows one sentence that says what the list is for, and one button. There is no tour.

## Fixed wording

The one word list of the launcher. The user chose these words. Use them in the UI, in code comments that name UI parts, and in messages. `src/text/words.test.ts` reads this table and fails when a text uses a word of the column "Not". A word there with a note in brackets is wrong in that one meaning only, and is left to the review.

| Use | Not | Notes |
|---|---|---|
| More options | Advanced, Preset options, More filters | The label of every closed section. Other disclosure labels that name their content stay, for example "Another version". |
| Vanilla | Plain Minecraft | An instance without a mod loader. |
| Modded | With mods (as the choice) | The choice beside Vanilla where the kind of an instance is chosen (user decision, 27 Dec 2026). The line below it says that it adds Fabric. A sentence may still speak of mods. |
| Fabric | Modded (for the loader) | The mod loader, where it is meant: in the tags, the filter and the head of an instance, and in "Fabric Loader". "Vanilla" is the word beside both. |
| Account problem | Needs you (on the account button) | Its meaning is under "The sidebar and the account". "Needs you" stays the status word of a task and an instance (user decision, 27 Dec 2026). |
| Logs | Console, Launch console | The screen and its buttons. The mockup file is still called `Console`. |
| Instance | | One game version, set up in a folder of its own, with its own mods, packs and worlds. |
| Instances | Library (as the name of the screen) | The main screen and its item in the sidebar. |
| Preset | | A list of mods and data packs. It holds no files: they are chosen for the game version it is applied to. |
| Modpack | | A finished set of mods and settings that someone published for one game version. It installs as its own instance. |
| Data pack | | A pack that changes the rules or the content of a world, with or without a mod loader. |
| Data packs | Shelf | The tab where an instance keeps its data packs and the player picks the worlds that use them (user decision, 27 Dec 2026). |
| Go back | Restore (of an instance), Roll back | Going to an earlier point in an instance's history. |
| Restore | | Only for world backups. |
| Too old | Incompatible, Blocked | The status of a resource pack far behind the game version. It is a hint and must never stop the player from turning the pack on or off. |
| MC Launcher | The launcher | What the launcher calls itself in every text (user decision, 26 Dec 2026). Working title. No screen shows the tagline (user decision, 27 Dec 2026); the sign-in still does until E26-10. |

Other wording rules:

- Labels say what a choice does, in plain words, and name the technical term second: the choice is "Modded", and the line below it says that it adds Fabric, so that a player who does not know the word sees what it does (user decision, 27 Dec 2026). Memory is "6 GB", not `-Xmx6144m`.
- The app shows this line on every screen, and it is worded like this everywhere, outside the app too: "Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft." (user decision, 27 Dec 2026; where it stands is rule 18 of "Window sizes and hierarchy"). Minecraft is never the main name of the app.
- A date has the month as a word, "17 Dec 2026", in the language of the texts (`src/text/day.ts`).
- No emoji in the interface.
- The button that copies what a problem report needs is called **Copy diagnostics**. It sits on the Settings screen in the row "When something goes wrong", which says in plain words what is copied and is the last one of the group "Storage and help".
- A message about a download that failed names the service as the player knows it: Mojang, Modrinth, Fabric, GitHub or GitLab. For any other server it says "the download server". It never shows the name of a server; that is in the detail and in the log (user decision, 25 Dec 2026).

## Writing a text

Every text a player reads or hears from a screen reader is in `text/en/ui.json`, or in `text/en/core.json` when the core says it (user decision, 25 Dec 2026). The code names it by its key; how that works is in `architecture.md` under "Texts".

- A key names the place and the use, not the words, with a dot between: `task.cancel`, `screen.presets.line`. The texts of one part stand together.
- A sentence is one text, with names in braces for what changes: `"Stopped at {time}"`. It is never put together from pieces, because another language orders and bends them differently: a server without a name has a sentence of its own beside `"{service} is busy."`. Only names and numbers go into braces. A list is the one exception: a text may end in a colon and the items, each of which is a text of its own with its number in brackets: "Downloaded again: game files (1), libraries (2)". Nothing in it has to be bent to fit the rest.
- Two places share a text only when they mean the same thing. Two buttons that both say "Cancel" for different reasons may need two words in another language.
- A text of the UI with a number has an entry for one and for more: `{ "one": "{count} task running", "other": "{count} tasks running" }`.

## Window sizes and hierarchy

Decided by the user on 27 Dec 2026. What stands here wins over a sentence elsewhere in this file that says how a part is built today: the screens that exist get their new shape with the epic E26, and a new screen is built to these rules from the start. The settled mockups follow them and show them on pages of their own: Rules, Parts, Window sizes and Easter egg. How the rules came about, with the variants that were not taken, is on a second canvas: https://claude.ai/artifact/D5P9s5VtexoqoxJzdEhYi7. The numbers are CSS pixels.

### The rules

1. **Four windows.** Every screen is looked at in 960 x 600, 1280 x 800 (as it opens), 1920 x 1000 (maximised on Full HD) and 2560 x 1360 (maximised on 4K at 150 %). In each of them nothing is cut, nothing scrolls sideways, and the eye has one order to follow. 960 x 600 is the smallest window, before the scale of Windows (`minWidth` and `minHeight` in `src-tauri/tauri.conf.json`), and nothing is designed or checked for less. On a display with less room than that the screen scrolls as it always does.
2. **The width goes with the content.** Settings, forms and text take 720px at most, rows of a list and tables 1080px, cards and pictures 1600px. A line of text takes 600px at most, about 90 characters. What is left of the window stays empty.
3. **One left edge.** Every screen begins 32px from the sidebar, in every window, and is never centred. The title keeps its size and stands 28px below the upper edge of the window, on Instances as well. On a screen with a way back it stands 30px lower, because the link is above it, and at that same height on every such screen.
4. **One column for settings and forms**, in every window, however wide. Things stand side by side only when the player compares them or picks one of them: cards, tiles, pictures.
5. **One thing first.** After the title the eye finds the one filled button, or on a screen without one its first group. Nothing else is filled or larger than a section title. How many groups stand before More options depends on the screen and on how crowded it is, and has no fixed number. In the settings of an instance the memory is that one thing: it may be larger and has a box of its own. Where a list has the main action on each entry, one entry has it filled and the others outlined; the filled look belongs to that entry and does not move on when it is hidden or busy.
6. **A box holds two rows or more**, or it is one card of a list. A single setting joins its neighbours. No box stands in a box, and no heading over a single row. A line in the colour of borders runs from edge to edge between each row and the next. A settings screen has two levels at most, a heading and its rows, and More options is such a heading.
7. **Nothing that is only not there.** No row, box or heading says only that something comes later or that there is nothing to do. The exceptions are the screens of the sidebar that wait for their story, and the one sentence of an empty list.
8. **Name and control stay together.** The name is on the left and its control on the right of the same row, in every window. A button stands beside the sentence it answers. The exceptions are in a form that makes something, such as New instance: a text field that the player fills in, and a choice between tiles, have their name above them and the width of the form. Move up is made of rows, and there the name stands beside the field as everywhere else.
9. **Long values break where a person would.** A path has a line of its own under its name, begins at the left and has the type of a hint. It takes one line: where there is no room its middle goes, and the last folder stays. The whole path is in the tooltip and can be copied. A name breaks between words, takes two lines at most and then ends in dots.
10. **The main action stays in view.** The button that ends a form is at the lower edge of the window, above the notice of rule 18, when the form is longer than the window. What it costs stands on its left, such as the size of the download.
11. **One thing lives in one place.** Each setting, action and piece of news has one home.
    - Another place may lead there, at the moment the player needs it (Sign in where Play is greyed), and does not show it a second time. The default and the value of one instance are two things. A thing may have the same menu on its row in a list and on its own screen.
    - A form that makes something may ask for what its settings can change later, like the name, and the memory of a new instance. It has the same control and the same name there. What the player does not touch is not stored as a value of its own.
    - Settled homes: Find the broken mod is in the More menu of the instance and not in that of the Mods tab. The backups of a world, with Restore, are in its World details, and the Worlds tab has only those of worlds that were deleted. Which worlds use a data pack is changed on the Data packs tab of the instance, and World details leads there. Where the sign-in is kept is said on the sign-in only.
    - A fact is said once on a screen. What the head of the screen says, no row says again: the settings of an instance have no "Game version". A row that starts an action says what the action does: "Change game version" says "Shows first what would be updated, kept and removed". It names a value only when the head does not, as "Fabric Loader" does with "0.20.1, the recommended one".
    - A settings screen holds only what can be set or pressed, so it has no list of Java versions. A fact that only help needs goes with Copy diagnostics or into About.
    - A way of looking at a screen is switched on that screen, like cards or a list. What is set once and then left alone is in Settings, like Search in world names.
12. **Nothing of the system's own look.** A dropdown and a scrollbar are our own parts, described below, and never the native ones. What the browser draws in our colours stays native and keeps its keyboard: tick boxes, round choices, sliders and text fields. So do the windows of the system for choosing a file or a folder.
13. **What goes on shows a scrollbar.** It is there as long as something is out of view, not only under the pointer, and gone when all fits. It stands at the right edge of what scrolls, which for a screen is the edge of the window and not of its column.
14. **A control stays where it is.** It does not move when the thing it switches changes, nor when a scrollbar comes or goes, so a second press finds it under the pointer. This decides where it stands: the switch between cards and a list is on the left, because the two end at different places on the right.
15. **A label says by itself what it is about**, because the eye may land on it first and no heading may explain it: "Account problem" on the account button, where "Needs you" left open who needs what, and "Search in world names" in a section without headings.
16. **A result says why it is there.** When a search or a filter finds something by a thing that is not on the screen, the entry names it: "World: Old village".
17. **A theme or a size may have a version of its own.** When a picture looks wrong with other colours, that theme gets a scene of its own. When an arrangement looks wrong in one window, that window gets another one, with the same things in the same order and within rules 3 and 4: the row of a list says how it stands at the right, and in its second line where the row is narrow. A table with a panel beside it has the panel below it, or the list that chooses above it, where the two do not fit next to each other. When the panel has the one button of the screen, such as Install on the details of a modpack, it stands above the table there. So does the panel of the chosen picture on Screenshots, or it would be below all of them.
18. **The notice is on every screen.** "Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft." stands at the lower edge of the window, beside the sidebar, on every screen and in every window, the sign-in among them. It is a strip of 36px in the colour of the window with a text of 12px in the muted colour that ends 12px above the edge of the window (user decision, 27 Dec 2026), it begins at the left edge of the screen, and it does not scroll. What the keyboard reaches is scrolled clear of it (`scroll-padding`). These are the only words for it, in the app and outside, and no screen says it a second time.

### The sidebar and the account

- **It never scrolls with the screen** and is as high as the window. The account button is always at its lower edge, 12px from the end of the window, the same as from its sides (user decision, 27 Dec 2026). Above it stand the task tray button and then the games that run. When not all of it fits, only the part between the app name and the task tray button scrolls (`.sidebar-middle`), and the current item is scrolled into view when another screen opens and when that part gets lower. The ring of the keyboard is drawn inside an item there, because that part cuts off what is beside it.
- **The account has a screen of its own**, and Settings has no part for it. The account button leads there and never to Settings, and to the sign-in while nobody is signed in. Who is signed in, the session, a message about the account and Sign out are there.
- **The second line of the account button** is "Microsoft account", "Account problem", "Sign in again", "Signing in" or "Not signed in". "Account problem" is for a player who is signed in while something about the Microsoft or Xbox account stands in the way that only they can put right: a child account, no Xbox profile, a proof of age, the region, a ban, no player name. An account without the game is none of these: the player is signed out then, and the button says "Sign in again". A session that could not be renewed and needs nothing from the player leaves the line as it is. "Account problem" and "Sign in again" are in copper, because only the player can do something.
- **A long name** ends in dots and never makes the sidebar wider. It is whole on the Account screen.

### The top of a screen

- **Way back.** A screen that opens from another one has one link above its title: an arrow to the left from our icon set and the name of where it came from, "Instances". It does not name the screen itself, because the title does. New instance, every tab of an instance and every screen that opens from one have it.
- **The head of an instance** has its picture, its name, the version, "Snapshot" or "Old version" when it is no release, Vanilla or Fabric, and Play, on every tab. "Old version" is what Mojang's list calls `old_beta` and `old_alpha`, everything before 1.0. A release has no word, and the card and the row of the instance say the same.
- **No number under the title** that a filter below says as well: Instances has "All 7" and not also "7 instances".

### The sign-in

It stands beside the normal sidebar, with all of its entries, Account as the current one, and the title and the column where they are on every other screen. Any entry leaves it, so it has no "Not now", and a sign-in that is going on goes on. One filled button, a link for the code, and one line about the password. The card of what is going on and the section "What is MC Launcher doing?" come below the title as the sign-in needs them.

### More options on a settings screen

- Only plain rows with a line between each and the next: no headings, no box and no table. It may hold a single row while the stories that bring the others are not there yet.
- The order says what headings would: rows that belong together stand next to each other.
- Tick boxes that belong together are one row, with a name, a sentence and the boxes in three columns. In Settings "Game settings kept in step" is such a row, the second one.

### Lists, filters and pages

Decided by the user on 27 Dec 2026, with the mockups of the lists.

- **What the player has is there as a whole.** The mods of an instance, its packs and worlds, the mods of a modpack and the screenshots stand in one list, and the screen scrolls. No line says "Showing 9 of 14", and no button shows more.
- **What comes from Modrinth has pages of 10.** The line below the list says "1 to 10 of 4,420" and has Previous, the numbers and Next. The current page has the look of the chosen filter. Every Install in such a list is outlined, because none of them is the main one.
- **Its filters stand in a card on the left of the list**, all in view and without More options, also in the smallest window. There are few of them, the ones that matter for this kind of thing and not all that Modrinth has. Which ones is settled by the story that builds the screen; the mockups propose them.
- **Search and sorting** stand in one row above the filters and the list.
- **One screen for each kind:** Add mods, Modpacks, and Browse packs for resource packs, shader packs and data packs. They are built from the same parts. What the instance has already says Installed in the place of its button. A resource or shader pack for an older version may be installed all the same, and its row says which version its newest build is for.
- **A panel beside a table begins level with the table.** A filter or a heading that belongs to both stands above both.
- **Rows that open.** Where a plan or a list has more to say, its row opens to a table of its own, as on Update a modpack. The row itself says the sum, "9 updated, 2 new, 1 gone".

### About

The last group of Settings, below More options, and no screen of its own in the sidebar, because it is seldom opened (user decision, 27 Dec 2026). Its rows are the version, the release date, the website (the repository on GitHub), "Found a problem?" with the link Report an issue, and "Privacy" with "Logs and crash reports stay on this computer." and a link to that part of the README. With E25-2 the row of the version says whether it is up to date and has What's new and Check for updates. With E25-4 comes "Open source licences", whose button opens a list on a screen of its own (`Licences`). A link that leaves the launcher has a small arrow out of a box behind it.

### The dropdown

For every Choice and every other place with a list of values (`src/parts/Dropdown.tsx`). `src/tokens.test.ts` fails when a native select comes back.

- **Closed.** A button of 220px in a row, or as wide as its form, and 44px high, with the window colour, the border and the corners of a text field. The text begins 12px from the border and the arrow ends 12px from the other one, measured to the drawn line and not to the frame of the icon. The arrow is the one of the More menu. A value that is too long ends in dots. With the pointer on it and while it is open it has the hover colour. Greyed it has muted text, and the reason stands beside it.
- **Open.** The list looks like the More menu: its colour, border, corners and shadow, and entries of 44px. It lies over the screen and moves nothing. It is as wide as the button, or wider up to 400px, from the right edge of the button to the left. The text of an entry stands under the text of the button. The chosen entry is bold and has a tick at the right. After seven entries and a half it scrolls. Without room below it opens upwards. In the middle of a low window a long list fits neither way: it takes the side with more room and is as high as that.
- **Pointer.** A press on the button opens and closes it, a press on an entry chooses it, and a press elsewhere closes it without a change.
- **Keyboard.** Enter, Space and the arrows up and down open it at the chosen entry. The arrows go from entry to entry and around, Home and End to the first and the last, and a letter to the next entry that begins with it. Enter or Space chooses. Escape closes it without a change, and so does Tab, which then goes on to the next control. The keyboard stays on the button all the while, so it is there when the list closes; the ring shows on the entry that Enter would choose.
- **Screen reader.** The button has the role `combobox` with `aria-haspopup="listbox"`, `aria-expanded` and `aria-activedescendant`, so that its name and its value are read apart. The list is a `listbox` with the same name, and its entries are `option` with `aria-selected`.

### The scrollbar

- **Size.** 16px for a screen, with 8px drawn in the middle of them. 12px for a part of a screen (the middle of the sidebar, a dropdown or menu, the task tray, the logs, the content of a dialog), with 6px drawn. All 16 or 12px take the pointer, up to the edge. The thumb is at least 48px high. There is no track and there are no arrows.
- **Room.** The 16px are always kept free. They are part of the 32px between a screen and the edge of the window, so 16px stay between the bar and the content. In the sidebar the 12px are the padding that is there anyway. In a menu the entries get 12px narrower and the menu does not.
- **Colours.** `#7A8090` at rest, which has at least 3.3 : 1 on every ground it stands on (4.1 on the window, 4.4 on the sidebar, 3.3 on a menu). `#AEB2BE` with the pointer on it, `#ECEAE4` while it is dragged. Never violet, because it is no action.
- **In a dialog** the question and its buttons stay, and only what is between them scrolls. The keyboard begins in its first field, or on its first button. The page behind it does not scroll meanwhile, and its 16px take the darker colour of what is behind the dialog.
- **How.** The page itself scrolls, and only its bar is styled, with `::-webkit-scrollbar` and `scrollbar-gutter: stable`. No script moves anything, so the wheel, the keyboard and screen readers go on working. `scrollbar-color` and `scrollbar-width` are never set, because Chromium then ignores the style. It is in `src/styles.css` for all of the launcher, so a part that scrolls only needs `overflow-y: auto`, `scrollbar-gutter: stable` and 12px less padding at the right (`--bar-part`). In a list whose rows go from border to border, such as the versions, the rows and their lines end where those 12px begin, also when all fits. Chromium takes the bar of the screen from `body` and not from `html`. A menu keeps no room free, because it opens anew each time. In a high contrast mode of the system the thumb has the colour of text there.

### Instances: cards or a list

- **The choice.** Cards at first. The player switches on the screen, and the choice applies at once and is kept over restarts in `launcher.json`, for the launcher as a whole. When it cannot be saved, the same holds as for every Choice. Both layouts show the same instances in the same order, and the search and the filter stay as they are.
- **The control** is a group called "Layout" with two joined buttons of 44 by 44px, "Cards" and "List", of which one is pressed (`aria-pressed`), as in the filter. Each has an icon, and its name as the accessible name and the tooltip. The chosen one has the look of the chosen filter, and its icon is filled while the other is an outline, so the state can be read without colour. It stands in the row of the filter, after "Sorted by last played". Without an instance it is not there, like the search and the filter.
- **One filled Play**, in both layouts: that of the instance played last. No Play is filled while that instance is hidden by the search or the filter, or while its button is not Play, because the game starts, runs or downloads. While no instance has been played yet, the first one of the whole list counts as the one played last. While nobody is signed in every Play is greyed and Sign in is the filled one.
- **The search finds worlds too.** The box is called "Search instances and worlds". It shows the instances whose own name has what was typed in it, and beside them those that have such a world. When a world is the reason, the line about what is in the instance names it in place of the number of worlds: "World: Old village", or "World: Old castle and 1 more" when several fit, with the first of them by name. An instance whose own name fits stays as it is. The order is the one without a search, and the filter holds as well. When nothing fits, the screen says "No instance or world fits what you are looking for."
- **The search can leave the worlds out.** Settings has the switch "Search in world names" under More options, beside the other rows about worlds, with the line "The search of the Instances screen finds an instance by its worlds too." It is on at first and kept in `launcher.json`. While it is off, the box is called "Search instances" and keeps its width, no line names a world, and when nothing fits the screen says "No instance fits what you are looking for."
- **The notice "Sign in with your Microsoft account to play."** is as wide as the content of its layout: up to 1600px over cards and up to 1080px over the list. Its box ends where New instance, the cards and the list end. Sign in stands 12px inside its border, as the buttons of the rows do in theirs, so these end at one edge.
- **A row of the list** has the picture, the name, and under it the version, Vanilla or Fabric, Snapshot or Old version, and what is in it. Then come how it stands, in the words and colours of the card ("Running for 12 min" in violet, "The game ended with an error. The logs say why." in copper), and one button, the one a card has in that place: Play, its progress, Logs while the game runs, or Delete for a folder that cannot be used. Stop game is inside the instance, for both layouts. The name leads into the instance and its press area is the whole row, with a small arrow behind the name, so a row has no Manage. A card keeps Manage.

### The easter egg

In a wide window a small picture stands in the empty part of Settings and says "You don't need all this space". It is the one exception to rule 2 (what is left stays empty) and rule 7 (nothing without a use). The light colours are provisional until the light theme is designed.

- **Where.** On the Settings screen only, to keep it rare and fun. It shows when 720px or more are free to the right of the column, which is a window of 1688px or more, and goes when the window gets narrower. It stands on the lower edge of the window to the right of the notice, in the middle of the free part. It takes no room in the layout: it never pushes, covers or scrolls anything, and it does not move when the column scrolls.
- **Which one.** Four pictures, each with a dark and a light version. The person and the words stand in the same place in both.

  | Picture | In the dark theme | In the light theme |
  |---|---|---|
  | The camp | by night, with the moon and stars | the same scene by day, with the sun and clouds |
  | The moon | an astronaut at work on the moon | the astronaut on a day off, in a deck chair on a beach with no sea |
  | The fishing | a lighthouse far off, small, with its light on | a rocky island in its place, small too |
  | The small plane | over a village, with its lights on, stars and a thin moon | over bare hills, with a few clouds |

- **When it changes.** One is picked at random each time the screen is opened, never the same one twice in a row. It stays as long as the screen is open: a window that gets too narrow hides it, and the same one comes back. The pictures are one list, each with its drawing and the place of its speech bubble, so a new one is added without a change elsewhere.
- **How it is drawn.** Drawings of our own, each on a grid of 104 by 50 squares, in violet, copper and the greys, with muted sand in the light theme, and with nothing from Minecraft or anyone else. One square is 5px, and 7px from 1080px of free width, always a whole number so that the edges stay sharp. Nothing in it moves, and it is dimmed to 70%, so it does not compete with the first thing on the screen (rule 5).
- **Its colours.** A square has a role and never a fixed colour, and each theme gives every role its colour as a CSS variable, so what both themes share is drawn once. The roles are: ground, its edge, its shade and its hollows; wood, skin and their shade; the light, middle and dark grey; pale and ink; the violet, its light and its shade; copper and glow; stars, clouds, the beam, sand with its edge and shade, a long shadow, and what is the moon by night and the sun by day. A role may be empty in one theme. What belongs to one theme only is a layer that the other one does not show. The beam of the lighthouse fades out in three steps, from 1.5 to 1.1 to 1, because it is only a glow.
- **Its contrast**, after the dimming and against the window: what the joke needs (the figure and its things) has at least 2 to 1 in its main colour or its outline, the ground at least 1.5 to 1 at its edge, and no square more than 7.5 to 1, where the title of the screen has more than 13. The words keep the 4.5 to 1 of every text.
- **Its words** are a text in `text/en/` like every other, set in a speech bubble that grows with them and breaks into a second line, so a translation needs no new drawing.
- **Decoration only.** Screen readers pass over it (`aria-hidden`), and it cannot be focused, selected or pressed.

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
| Danger text (Delete, Remove), and the lines of errors in a log, which also say ERROR | `#F2A29C` |
| Over the window, below a question | `#000000`, two thirds of it |

Text and its background keep a contrast of at least 4.5 to 1. A light theme is planned (Settings has a theme choice) and has no mockups yet; the planning documents used `#5B3FC4` as the violet on a light background.

## Type and shape

- **Inter** for the interface (weights 400, 500, 600). Most text is 14px, secondary lines 13px, table heads and small labels 12px, the title of a section on a screen 15px, the name on the card of the first start 20px, the opening line and the card title of sign-in 16px.
- **JetBrains Mono** for versions, file names, paths, IDs and log lines.
- **Jersey 20** for the app name and screen titles (25px for the app name in the sidebar, 36px for a screen title, 28px and 56px on sign-in, larger also on the first-run import).
- Corners: 4px on buttons and fields, 6px on cards, sections and menus, 3px on small tags.
- Every click target is at least 44px high and wide. Inline text links are the exception.
- What has the keyboard shows a ring of 2px in the hover colour of the accent, the same on every control. A part may move the ring and never removes it.
- The mockup frame is 1280px wide; the windows a screen is looked at in are rule 1 of "Window sizes and hierarchy". The sidebar is 216px wide.

## Shared parts

Build each of these once and use it everywhere. They are described as they are built today; where "Window sizes and hierarchy" says something else, that is what they become. A part that only one screen has so far may stand in the files of that screen, as named here. The story that brings its second user moves it to `src/parts/` and does not copy it.

- **Sidebar.** ("The sidebar and the account" says how it stands beside a long screen and where its account item leads.) The app name, then Instances, Presets, Modpacks, Servers, Screenshots and Settings. Below them: what is running now, the task tray button ("2 tasks running", and "1 failed" beside it in copper), and the signed-in account. The sign-in screen has the whole window and no sidebar until E26-10. The mark beside the app name is the violet block of the mockups, which is also the icon of the app (`src-tauri/icons/icon.svg`; user decision, 27 Dec 2026). The pictures of the README keep the play mark for now. While nobody is signed in, the account item says "Account" and "Not signed in" with a plain silhouette, "Sign in again" when the renewal of the session ended the sign-in of a player who did not sign out (Microsoft wants to see them, or the account no longer owns the game), until the launcher is closed, and "Signing in" while a sign-in is going on. After that it says the player's name and "Microsoft account", with the face of the player's skin (`src/shell/Face.tsx`), or the silhouette when the launcher could not get the skin. The player ID is not shown there. The current item has its own background; the account item also gets a border in the accent colour. When the last task is taken away while the keyboard is in the task tray, the keyboard goes to the current item.
- **The frame of a screen** (`src/shell/shell.css`). `main` gives every screen its left edge and the room above the notice, and its parts are as wide as a list. `as-form` and `as-cards` on `main`, or on one part of a screen, make them as wide as settings and forms or as cards and pictures; a screen of the sidebar says which in `src/shell/screens.tsx`. The measures are tokens (`--width-form`, `--width-list`, `--width-cards`, `--width-text`, `--notice-height`). The scenario G0-13 looks at every screen in the four windows, and a new screen gets a line in it.
- **Primary button.** For the main action only: accent background, dark text, 44px high. Other actions are outlined buttons or sit in a More menu. Both are `src/parts/Button.tsx`.
- **Row for a mod, modpack, resource pack, shader pack or data pack.** The project's own icon (28px), its name, one line of plain words, then status and a switch. The same row in every list. A server shows the icon it sends in its status reply.
- **Sections of a settings screen** (`src/parts/sections.css`). The boxes with a heading and their columns, for the settings of the launcher and of an instance. They become one column (rules 4 and 6 of "Window sizes and hierarchy").
- **Memory** (`src/parts/Memory.tsx`). The slider for the memory of the game, with what is left for the computer in plain words: as a box in the settings of an instance, and as a line in Settings and on New instance. It asks the core itself what the slider goes by, because all three need the same.
- **Choice** (`src/parts/Choice.tsx`). A line of a settings screen, or the filter of a list: the name on the left and "The dropdown" on the right, always in the same row (rule 8). A name that is too long breaks into a second line. A change applies at once; there is no Save button. When it cannot be saved, the old value is back and a message at the top of the screen says why. `makeKept` (`src/parts/useKept.ts`) makes the hook for such a screen, which saves the changes in their order. A name or another text is saved when the player leaves its field or presses Enter.
- **Top of a screen** (`src/shell/ScreenHead.tsx`). The title, which takes the keyboard when the screen opens, one line about the screen, and on the other side what the player can do on the screen as a whole, such as New instance.
- **Search and filter of a list** (`src/parts/Search.tsx`, `src/parts/Filter.tsx`). What is particular to Instances is in "Instances: cards or a list". The search is a field with its name inside, in the top of the screen. The filter is a row of buttons with the number of each, of which one is pressed (`aria-pressed`). In the log of a game each level is switched on and off by itself, so several can be pressed, with the same look. A list whose filter has two or three values with a number each has this row; one with more values, or in a narrow place, has a Choice. While the list is not known, there is no number, no search and no filter. When nothing fits, the screen says so and has one button that shows everything again.
- **The picture of an instance** (`src/instances/Block.tsx`). The block of the mockup `Main` in one of its seven colours. Until E26-8 the colour goes with the name of the folder. From then on a new instance gets the one that the fewest instances have, and E18-7 lets the player choose it. It means nothing.
- **Question** (`src/parts/Dialog.tsx`). Asks before something is done that takes a decision, over the whole window: the question as its title, a line that says what will happen, Cancel, and the button that does it, with the word of the menu entry that led here. What takes something away is outlined in the colour of danger. Escape is Cancel, Enter in a field presses the button, and a refusal stays inside. While the core answers, the question says what is being done and cannot be left, because Cancel would not stop it any more.
- **Progress on a button** (`progress` of `src/parts/Button.tsx`, `src/tasks/going.ts`). While the work of a button goes on, it says how far that is in place of its name, "Downloading 62%", on the soft accent ground with the share filled in, and a press opens the task tray. Its name for a screen reader begins with the words on it and goes on with the instance: "Downloading 62%: Survival. Open tasks". It is the same button before and after, so it keeps the keyboard. Without a number it says "Downloading", and "Cancelling" after a Cancel. An instance has one piece of work at a time, so Play shows whatever runs for it, a check of the files too. Check game files, a line of More options, says how far its own check is in place of its name, without the filled ground, and below it that a press shows the tasks. While something else runs for the instance no check begins: the line says that, and a press shows the tasks. While an instance is started the button says "Starting", or "Downloading 62%" while something of the game is fetched, and a press opens the logs of the instance, where the steps are.
- **A game that runs** (`src/launch/Running.tsx`). In the sidebar a violet item for each, "Running · 12 min" with the name of the instance, which leads to its logs. Its card has a violet border, "Running for 12 min", and Logs in the place of Play. The top of the instance says "12 min · started 12:01" and has Stop game in the place of Play, outlined in the colour of danger. Stop asks first ("Keep playing" and "Stop game"), because what the game has not saved is lost. During the first minute there is only "Running", and "Stopping" once it is being stopped. Play, the progress and these are one button, which keeps the keyboard. An Enter that is held down presses a button once, so that "Stop game" in the question does not go on to press Play. When the game goes while the question is open, by itself or after "Stop game", the keyboard goes to the title of the screen, so that an Enter meant for the question does not press Play.
- **The log of a game** (`src/launch/GameLog.tsx`). The buttons Info, Warnings and Errors each show or hide their lines, and the last two have their number. The search looks through whole lines, with the time and the thread. Copy takes the lines that are shown. The log scrolls by itself, stays at its end while lines come, and stays where the player has scrolled to. The lines are drawn in blocks of 200, and the window draws only the blocks in view, so ten thousand of them do not slow it down. Its ground has a colour of its own (`--log`). In a narrow window the order is: steps, log, command.
- **Closing the launcher** (`src/tasks/ClosingQuestion.tsx`). While something runs, the question "Close MC Launcher?" lists it, with "Keep it open" and "Close". After Close it says that it stops what runs, and cannot be left any more. Without a running task it closes at once.
- **Tabs** (`.tabs` in `src/instances/instanceScreen.css`). The parts of an instance: links in a row, the open one in bold with a violet line below it.
- **An option that does something** (`.option`, the same file). A line of More options with its name and one line about it, pressed as a whole, such as Check game files. What came of it stands below.
- **Way back** (`.screen-back` in `src/shell/shell.css`). A screen that opens from another one has "Instances / New instance" above its title, with a link to where it came from. It becomes the link of "The top of a screen" with E26-7. The link can be pressed over 44px, and takes only the height of its line.
- **Problem** (`src/parts/Problem.tsx`). What went wrong and what to do about it, in copper, at the top of what it belongs to. A screen reader hears it at once. Where the button that it answers can be far below, the window scrolls to it (`toView`). What the player stopped on purpose, here or on the page of a service, is no problem: it is said in a plain card. The core gives it the code `cancelled`.
- **Switch.** A real button with `role="switch"` and a label that names what it switches.
- **Tiles** (`src/parts/Tile.tsx`). A choice between a few ways to go, side by side: each has its name and a line that says what it means, and the chosen one is violet.
- **More options section** (`src/parts/MoreOptions.tsx`). A closed `details` element with a one-line hint and the Changed tag, as described above. The part has no way to give it another label. A closed section that explains and has no controls, such as "What is MC Launcher doing?" on the sign-in, is the part under it (`src/parts/Fold.tsx`), which takes its title from the screen. The screen says what the line is and whether a value inside differs from its default; both stay when the section is open.
- **More menu** (`src/parts/MoreMenu.tsx`). A menu that opens under its button, aligned with the right edge of it, and stays inside the window: where there is no room it opens above the button or towards the right, and when it fits neither above nor below it stands on the lower edge of the window. A menu without entries has no button. Its button is outlined, or looks like a tab at the end of a tab row, or is the "⋯" of a list row, which is then called "More for Sodium". Only one menu is open at a time. Destructive entries (Delete, Remove, Detach) come last, after a divider, in the danger colour. Enter, Space or the arrow down opens it at its first entry, the arrow up at its last; the arrows, Home and End move in it. Escape and a chosen entry close it and give the keyboard back to the button, Tab closes it and goes on from there, and a press elsewhere only closes it. A name longer than the menu is wrapped. In a tab row it can lead to a screen of its own: while that one is open, the button names it, "More: Logs", and looks like the current tab.
- **Details switch.** An entry of the More menu of a list that shows or hides its extra columns, named after them: "Show versions and sources", as the mockups have it. It has a tick while the columns are shown, and a screen reader says whether it is on.
- **Detail** (`src/parts/Detail.tsx`). A folder path, the name of a build, an ID or a hash: its plain name, the value in JetBrains Mono, and Copy. Below the row it says that the value was copied, until something else is or the value changes. It belongs into a More options section or a screen of details. In a details column the value stands without a Copy button, and its text can be selected.
- **Plan lines.** Before a change that touches many files (apply a preset, update a modpack, move up, go back), the screen shows a few lines that say what will happen and one button. The full list sits one step deeper.
- **Status words.** Up to date, Update available, Installed, Too old, Changed, Needs you. Status is always a word, never colour alone.
- **Task tray.** Long work runs as a task with progress and Cancel. A failed task stays in the tray with Retry. It is no screen: the tray lies over whatever screen is open. It opens beside the sidebar from the button at its bottom, ends above the notice at the lower edge of the window, and closes on a click elsewhere, on Escape and on the button. The button says "2 tasks running" and "1 failed", or "Tasks" when nothing runs, and is not there when the launcher has no task to show; it has the soft accent background of the mockup only while its tray is open. The groups are Running, Needs you and Finished, the last with the task that ended last on top. A task that has no number yet says "Starting" and its bar moves instead of showing a share. Each failed row has its own filled Retry, as the mockup draws it: the rule of one primary button per screen does not count the rows of the tray. Retry is not offered when the task was refused for what it asked (`invalidInput`), since a second try ends the same way; such a row has Dismiss only. When a button goes away with what it was for, the keyboard stays in the tray: on the row of the same task, or else on the row after it, or the one before, and on the tray itself when no such row is left. It goes to the row and not to a button in it, so that a key held down does not press what has just appeared there (Cancel in the place of Retry). Where movement is not wanted, the bar of a task without a number is dashed and stands still. A size is written in KB, MB or GB with 1024 as the step, as Windows does, and is cut off and not rounded ("148 of 239 MB"); a time of day is written in the short form of the language of the computer ("14:20" and "09:05", or "2:20 PM" and "9:05 AM").

Accessibility is part of every story, not a later pass: real buttons, links and labelled inputs, a name on every control, keyboard reach for everything a mouse can do, and the contrast and target sizes above. E19 holds the stories that test this across the app.

## The mockups

- Canvas: [Minecraft launcher mockups](https://claude.ai/artifact/W3kZBFa1xtfV9jHRxhYFLJ), drawn anew on 27 Dec 2026 in the language of "Window sizes and hierarchy". Its pages are Screens (40 artboards, the ones listed in `screens.md`), Rules (the list above, short), Parts (colours, type and measures, buttons and fields, rows and boxes, the frame of every screen, dropdown, scrollbar), Window sizes (how the main screens stand in the four windows) and Easter egg. When a rule here and the board on the page Rules differ, this file counts. A single screen opens at `…#artboard-<Key>`, with the keys listed in `screens.md`.
- The sources live in the canvas artifact, as `project/<Key>.dc.html` plus `project/canvas.json`. They are not in this repository. Read them from the artifact when a screen is built: the inline styles carry the exact sizes and spacing.
- The mockups are static. Only menus, dropdowns, More options sections, switches and links between artboards react. Instances, mods, servers, versions and numbers on them are example data, partly invented.
- The mod and pack icons on the mockups are the projects' real Modrinth icons, stored as images of the canvas. The server icons are drawn for the mockups.
- `docs/mockup-check/check.sh <work dir>` runs every artboard in headless Edge and checks it: script errors, images, names on buttons and fields, sections and menus opening, 44px targets, sideways scroll, content against the frame height, links between artboards. `shot.sh` there takes screenshots with menus open. The header of `check.sh` says what the work folder must hold. Run it before the canvas is updated, with the names of the artboards on the page Screens: those of the other pages show single states, with links that lead nowhere, and it rejects them. It looks at 1280px only, so look at the other three windows as well.
