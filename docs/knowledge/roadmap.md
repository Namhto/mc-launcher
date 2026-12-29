# Roadmap and backlog

## The backlog lives in Trello

The backlog is kept on the Trello board [mc-launcher](https://trello.com/b/PGuyKfqV/mc-launcher) and nowhere else (user decision, 24 Dec 2026). Every story, its status, size, dependencies and acceptance criteria are on its card. **Do not keep a copy of the stories or their status in this repository.** This file holds only the outline that changes rarely: milestones, epics and the order of work.

Read and update the board with `tools/trello-backlog.pl`. Its commands change the status of a story, its ticks and its comments; they never change what a story asks for. Two commands add a card: `debt`, for a tech debt ticket from an architecture review or an audit, and `story`, for a story that the user has decided.

```
perl tools/trello-backlog.pl summary          cards per list; stories, sizes and days per milestone
perl tools/trello-backlog.pl show E2-3 E6-7   whole stories: status, goal, dependencies, acceptance criteria, comments
perl tools/trello-backlog.pl find memory      stories whose title, goal or criteria contain the words
perl tools/trello-backlog.pl check            the rules below; exit code 1 when one is broken
perl tools/trello-backlog.pl milestone M1     stories done in a milestone, the ones still open, comments on its card
perl tools/trello-backlog.pl status           what is in progress, in review and ready
perl tools/trello-backlog.pl remaining        every story that is not Done, in the order of work, to review before a new one is taken
perl tools/trello-backlog.pl json             everything as JSON

perl tools/trello-backlog.pl start E1-2 --backlog-reviewed
                                              moves the card to In progress; refused while a dependency is not Done, and until the
                                              backlog was reviewed
perl tools/trello-backlog.pl tick E1-2 1 3    ticks acceptance criteria 1 and 3 (or: all); untick takes them back
perl tools/trello-backlog.pl review E1-2      moves the card to In review; refused while a criterion is not ticked
perl tools/trello-backlog.pl done E1-2        moves the card to the top of Done, then moves to Ready the stories that were waiting for it
perl tools/trello-backlog.pl note E1-2 "text" adds a comment to the card
perl tools/trello-backlog.pl debt E4 S "title" "goal" "criterion"   adds a ticket for what the architecture review of an epic or an audit found
perl tools/trello-backlog.pl story E19 S "title" "goal" "criterion"  adds a story that the user has decided
perl tools/trello-backlog.pl label            puts the red label on every ticket for tech debt that lacks it
perl tools/trello-backlog.pl sort             puts the cards of every list in their order
```

It reads the Trello key and token from `~/.trello-mc-launcher` or from `TRELLO_KEY` and `TRELLO_TOKEN`. Never print or copy them.

The status on the board is kept current by whoever does the work, as it happens: a story moves to In progress when work on it begins, its criteria are ticked as each one is met and checked, it moves to In review when all are ticked and its pull request is open, and to Done when the pull request is merged. The exact rules are in the repository's `CLAUDE.md`, section "Keep the board current". Changing what a story asks for (title, goal, criteria, dependencies), or adding and removing cards, follows a decision by the user. The tech debt tickets of the architecture review are decided for good ("The architecture review after an epic" in `docs/process/workflow.md`).

Before starting a story: review the remaining ones ("Review the backlog before each story" in `docs/process/workflow.md`), `show` it and the stories it depends on, read the mockup it links to, and work against its acceptance criteria. A story is done when every criterion is ticked, its pull request is squash-merged into `main` and its card is in Done. How a story gets there is in `docs/process/workflow.md`.

## How the board is organised

| On the board | What it means |
|---|---|
| List | The status of a story: Backlog, Ready, In progress, In review or Done. The first list, Milestones, holds one card per milestone with the state that ends it and the epics it contains. |
| Order in a list | Backlog in the order of work, so that the stories of an epic stay together: by milestone, then epic, then number. Ready, In progress and In review in the order the stories will be taken, which is the same. Done from the story completed last to the one completed first (user decision, 25 Dec 2026). The commands place a card as they move it; `sort` puts a list right after a move by hand. |
| Card name | The story number, then its title, as in `E2-3 Settings screen, first version`. The number before the dash is the epic. An epic that is added later takes the next free number and not a place between the others, so E26 is worked in M1, before E7 (user decision, 27 Dec 2026). |
| Labels | Two per story: its milestone and its epic. A ticket for tech debt also has the red label "Tech debt" (user decision, 26 Dec 2026): `debt` puts it there, and `label` puts it on tickets that lack it. |
| Description | The goal in one sentence, then `**Size:**` S, M or L, `**Depends on:**` with links to the cards it needs, and `**Mockup:**` with a link to its artboard when it has one. A story that was moved to another epic has `**Was:**` with its old number, which is not used again; `show` finds it by that number too. |
| Checklist | The acceptance criteria. |

Rules the backlog keeps, tested by `check`: each epic sits in one milestone; epic numbers have no gap; story numbers have no gaps inside an epic, but for a story that was moved; a story never depends on one that comes later in the order of work; every story has a size and at least one acceptance criterion; every list is in its order. A new story takes the next free number in its epic and both labels.

Sizes are for one developer: S is one to two days, M three to five days, L one to two weeks.

## Snapshot

The outline below was read from the board on 24 Dec 2026: 7 milestones, 25 epics, 148 stories, 326 to 585 days for one developer with no slack. On 27 Dec 2026 E26 was added with ten new stories, and one that moved there from E15. On 28 Dec 2026 M7 was added, still without epics and stories, and four stories about importing worlds: E12-9 to E12-11 and E22-5. Where the outline disagrees with the board, the board is right; `summary` gives the current counts and progress.

## Milestones

| Milestone | Done when |
|---|---|
| `M0` Foundations | A window opens, the core library is callable without the UI, downloads are verified by hash in tests, the local check is green and the Microsoft app ID has been requested. |
| `M1` Play vanilla | A player signs in with Microsoft, creates a vanilla instance of any release from 1.8.9 to the latest, and presses Play. The launcher fetches the game and the right Java by itself. Right after the first sign-in, the latest release is ready and Play is the only button to press. Two instances share no mutable file. Memory is set per instance with a slider. Every screen has one clear order in every window, from 960 x 600 to a 4K display. |
| `M2` Fabric, mods and presets | A Fabric instance runs with mods installed from Modrinth, dependencies included. One preset applied to two game versions gives the right build of each mod, and the lockfile rebuilds the same instance. A preset can carry memory and Java options that an instance may override. |
| `M3` Packs, modpacks and worlds | Resource packs are ordered per instance, a shader pack runs through Iris, a Modrinth modpack installs as its own instance, worlds are listed per instance, backed up, and upgraded by copy into a newer instance. Moving up to a new game version is one flow that creates a new instance and leaves the old one untouched. |
| `M4` Profile, servers and polish | Skin and cape change from the launcher, several accounts, one server list that shows each server in the instances it fits, modpack updates, presets shared as files, settings, crash help, keyboard and screen-reader access, sensible offline behaviour. |
| `M5` Safety net and extras | An instance can go back to an earlier set of mods, the launcher finds the mod that breaks the game, game settings stay in step across instances, screenshots of all instances sit in one gallery, the first run offers to bring over worlds and instances from other launchers, and data packs can be part of presets and are added to worlds from the launcher. |
| `M6` Ship | An instance exports as a pack file and shows when its preset has changed. Signed Windows installer with auto-update, macOS and Linux builds, legal and brand check done, release test matrix passing. |
| `M7` More loaders | An instance runs with Forge or NeoForge as well as with Fabric, each with the mods made for it. It comes after the release (user decision, 28 Dec 2026). |

## Order of work

A story never depends on a later one, so the stories can be worked by milestone, then epic, then number. Two exceptions are made. In M0, E1-8 follows E1-1 directly, because the local check and the end-to-end harness it builds serve every later story. In M1, E2-4 comes before E2-1: it moves all text into resource files, so that no screen is built with its words inside and then opened again (user decision, 25 Dec 2026). E1 comes first, and its last story requests the Microsoft approval on the first day. In M1, E2 sets the patterns every screen uses and the first Settings screen, E3 to E5 build sign-in, game installs and instances, and E6 joins them into Play. E26 closes M1: it gives the screens that exist by then the shape of "Window sizes and hierarchy" in `ui-conventions.md`, before M2 adds more of them (user decision, 27 Dec 2026). In M2, mods (E8) need Fabric (E7), presets (E9) build on mods, and E10 adds the Java options set by hand. In M3, packs (E11), worlds (E12) and modpacks (E13) come before E14, which joins them into the move to a new version. M4 adds what stands on a working launcher: skins and several accounts (E15, whose first story, the Account screen, is E26-5 now), servers (E16), sharing and updates (E17), upkeep (E18), then settings and the first-use test (E19). The four epics of M5 (E20 to E23) do not depend on each other and can be taken in any order. M6 ends with the release (E25), after the export and the groundwork for later (E24). M7 follows the release. Its epics and stories are written when its turn comes, on the loader interface of E24-3. The day ranges add up the story sizes and include no slack.

## Epics

| Epic | Outcome | Milestone |
|---|---|---|
| `E1` Foundations and app shell | A reliable base: UI and core talk through typed commands, files are written atomically, downloads are verified. | M0 |
| `E2` Simple by default | Every screen shows the common tasks first. Everything else sits one step deeper, in the same place on every screen, and labels use plain words. Settings exists from the first release, so every feature has a place for its switch. | M1 |
| `E3` Microsoft sign-in | Players sign in once with Microsoft and stay signed in, with tokens kept out of files and logs. | M1 |
| `E4` Game versions and Java | Any game version installs itself, with the Java runtime it needs. | M1 |
| `E5` Instances | Each configured version lives in its own folder and never affects another. | M1 |
| `E6` Launch and first start | Play starts the right game with the right files and shows what it is doing. Memory is set in plain words, and a new player only has to press Play. | M1 |
| `E26` Window sizes and hierarchy | Every screen has one clear order in every window, from the smallest to a 4K display, and is built from the same few parts. The account has a screen of its own. | M1 |
| `E7` Fabric loader | Fabric is one choice on the New instance screen, installed and updated by the launcher. | M2 |
| `E8` Mods from Modrinth | Mods are found, installed with their dependencies, updated and tracked per instance, and they look the same in every list. | M2 |
| `E9` Presets | A list of mods chosen once, resolved to the right files for whatever game version it is applied to. | M2 |
| `E10` Java options | Every Java option can be set by hand, tested before playing, and carried by a preset. The garbage collector is picked from a short list. | M2 |
| `E11` Resource and shader packs | Packs are managed per instance like mods, and shaders work without the player knowing about Iris first. | M3 |
| `E12` Worlds | Worlds belong to one instance, are easy to back up, and move to a newer version only as an upgraded copy. | M3 |
| `E13` Modpacks | A Modrinth modpack, or a pack file from disk, installs as its own instance. | M3 |
| `E14` Move up to a new game version | Moving to a new game version is one flow that leaves the old instance untouched, and game settings come along. | M3 |
| `E15` Accounts, profile and skins | The player sees their profile, changes skin or cape without leaving the launcher, and switches between several accounts. | M4 |
| `E16` Servers | One server list for the whole launcher, with each server shown only in the instances it fits. | M4 |
| `E17` Presets and modpacks: sharing and updates | Presets are shared as files, a modpack can be updated or turned into a preset, the launcher says when a missing mod arrives, and the loose ends of a move up are tied up. | M4 |
| `E18` Instance upkeep | Disk use, play time and world details are in view, unused shared files can be removed, a crash comes with help, and an instance can run on a Java the player chose. | M4 |
| `E19` Settings and quality | The app is configurable, accessible, usable without a network, and tested with new players. | M4 |
| `E20` History and troubleshooting | An instance can go back to an earlier set of mods, and the launcher finds the mod that breaks the game. | M5 |
| `E21` Shared across instances | Screenshots from every instance are in one place, and game settings stay in step across instances. | M5 |
| `E22` Import on first run | The first run offers to bring over worlds, settings and instances from other launchers, as copies. | M5 |
| `E23` Data packs | Data packs sit in presets next to mods, are kept per instance, and are added to the worlds the player chooses. | M5 |
| `E24` Export and groundwork for later | An instance leaves as a pack file, instances follow their preset, the next loader is prepared, and a second content source is looked into. | M6 |
| `E25` Release | The app is signed, updatable, documented and legally clean on Windows, macOS and Linux. | M6 |
