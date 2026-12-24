# MC Launcher

A desktop launcher for Minecraft: Java Edition. Every configured game version is its own folder (an instance), mods come as presets resolved for the version the player picks, and worlds stay with their instance until a copy is upgraded. Planning is done; no application code exists yet.

## Read before working

The design is written down in `docs/knowledge/`. Start with `docs/knowledge/README.md`, which says which file answers what:

- `product.md`: what the launcher must do, decisions made, decisions still to confirm
- `architecture.md`: layers, modules, key decisions, outside services, security, risks
- `data-model.md`, `flows.md`, `rules.md`: file formats, step-by-step flows, case-by-case behaviour
- `screens.md`, `ui-conventions.md`: every screen, the fixed wording, colours, shared parts, the mockups
- `roadmap.md`: milestones, epics, and how to read the backlog

Read the files a task touches before writing code, and keep them true: when implementation settles or changes something written there, update the file in the same piece of work.

## The backlog is in Trello

Stories, their status and their acceptance criteria live only on the Trello board (link in `docs/knowledge/roadmap.md`). Do not create a local copy of the backlog.

- Read it with `perl tools/trello-backlog.pl` (`summary`, `show E2-3`, `find <words>`, `check`, `json`). The script never writes to Trello.
- Its credentials are in `~/.trello-mc-launcher`. Never print or copy that file.
- Changing or moving cards is a write to the user's board: only when asked.

## Rules that hold everywhere

- The UI never touches files, the network or tokens. It sends typed commands to the core and draws the events it gets back.
- Everything a player can change sits in the instance's own folder. Shared game files are read-only and verified by hash.
- Tokens exist only in memory and the OS credential store, never in files or logs.
- Simple by default: common controls first, the rest behind "More options", a More menu or a details switch.
- Fixed wording: "More options", "Vanilla", "Logs", "Instances", "Go back" (history), "Restore" (world backups only). The accent colour is violet, never green or teal.
- The stack (Tauri 2, Rust core, React and TypeScript UI) is recommended but not yet confirmed by the user. Confirm it before scaffolding.

## Environment

Windows 11. No Python or Node is installed at the time of writing; the existing scripts use perl and bash (Git Bash), and headless Edge for the mockup check in `docs/mockup-check/`.
