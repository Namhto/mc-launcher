# MC Launcher

A desktop launcher for Minecraft: Java Edition. Every configured game version is its own folder (an instance), mods come as presets resolved for the version the player picks, and worlds stay with their instance until a copy is upgraded. Planning is done and implementation has begun; the Trello board says how far it is. The work follows the process in `docs/process/workflow.md`.

## Read before working

The design is written down in `docs/knowledge/`. Start with `docs/knowledge/README.md`, which says which file answers what:

- `product.md`: what the launcher is and must do, with every settled design decision and what was left out on purpose
- `architecture.md`: layers, modules, where the code lives, key decisions, outside services, security, risks
- `data-model.md`, `flows.md`, `rules.md`: file formats, step-by-step flows, case-by-case behaviour
- `screens.md`, `ui-conventions.md`: every screen, the fixed wording, colours, shared parts, the mockups
- `roadmap.md`: milestones, epics, and how to read the backlog

Read the files a task touches before writing code, and keep them true: when implementation settles or changes something written there, update the file in the same piece of work.

## How work gets done

The process is decided by the user and written in full in `docs/process/workflow.md`. Read it before the first story of a session. If `docs/process/handover.md` exists, read it first: it is a note from the session before. The short form:

- **One story, one branch, one pull request, one commit on `main`.** Branch `story/<id>-<short-words>` from an up-to-date `main` (`chore/<words>` or `fix/<words>` for work without a story). Never commit on `main`, never push to it, never merge into it locally.
- **Unit tests are never skipped.** Write them with the code, in the same branch. Run `bash tools/check.sh` before every push; git also runs it in the pre-push hook. Never weaken or skip a test to make it pass, and never use `--no-verify`.
- **Every pull request is reviewed by the subagents in `.claude/agents/`** before it is merged: `code-reviewer` always, `qa` on every story and fix, `security-reviewer` when code, dependencies, build files or configuration change, `ux-reviewer` when a screen or player-facing text changes. Give a reviewer the branch and the story id only (for a fix, the branch and the pull request number). Wait for all reports of a round, fix what they found in one commit, and have every reviewer that applies pass the final head; a finding you think is wrong goes to the user.
- **The reviewers of pull requests run on Opus** whatever model the session uses, and the `architecture-reviewer` on Fable (user decisions, 25 Dec 2026): each file in `.claude/agents/` says so in its `model` line, and the check fails when one says anything else. Do not change that line without the user's decision.
- **The architecture is reviewed after each epic** (user decision, 25 Dec 2026). When `done` says that an epic is complete, run the `architecture-reviewer`: "The architecture review after an epic" in `workflow.md`. What it finds as tech debt becomes a ticket in that epic, without asking. Small findings of the same part share one ticket (user decision, 29 Dec 2026). The epic that completes a milestone gets the audit in its place.
- **You open and merge the pull requests yourself** when the gates in `workflow.md` are passed: the check passes, every criterion is ticked on evidence, every reviewer that applies has given its passing verdict on the current head. Always `gh pr merge --squash --delete-branch`. The pull request's title and description become the commit.
- **Go on by yourself** (user decision, 25 Dec 2026). When a story is Done, take the next one in the same turn: do not end the turn to report it and wait. The only reasons to stop are listed under "Going on" in `workflow.md`. A hook holds up a turn that ends right after `done`, once.
- **Review the backlog before each story** (user decision, 25 Dec 2026). Just before a new story is taken, read every story that is not Done and make sure that the order, the dependencies and the whole still fit: "Review the backlog before each story" in `workflow.md`. `start` refuses a story until `--backlog-reviewed` says that this was done.
- **A late finding closes its gap** (user decision, 29 Dec 2026). The fix of a defect that the reviews had passed brings a guard with it, a test or a lint rule where that is possible: "What a late finding teaches" in `workflow.md`.
- **There is no CI service for now** (user decision). Do not add one unless asked.
- **The gold set** of end-to-end scenarios is in `docs/process/e2e-gold-set.md`. Automate or extend the scenarios a story touches in that story's pull request, and add one whenever a defect got past it. A defect in a script of `tools/` gets a test in `tools/test.sh` in its place (user decision, 25 Dec 2026).
- **When a milestone is complete** (`done` says so), run "Closing a milestone" from `workflow.md` before the next story: the audit of the whole app (`docs/process/audit.md`, user decision, 30 Dec 2026), the whole gold set, `bash tools/milestone-build.sh <M>` for the native executable and installer, a tag, a note on the milestone card, and a message to the user with the full path of the build and what to test.

## The backlog is in Trello

Stories, their status and their acceptance criteria live only on the Trello board (link in `docs/knowledge/roadmap.md`). Do not create a local copy of the backlog.

- `perl tools/trello-backlog.pl` reads and updates it. Read: `status`, `summary`, `milestone M1`, `show E2-3`, `find <words>`, `check`, `remaining`, `json`. Update: `start`, `tick`, `untick`, `review`, `done`, `ready`, `backlog`, `note`, `debt`, `story`, `label`, `sort`.
- Its credentials are in `~/.trello-mc-launcher`. Never print or copy that file.
- A hook in `.claude/settings.json` prints the board's state at the start of each session and switches on the git hooks in `.githooks/`.

## Keep the board current

The user's standing instruction: update the board yourself while working, without asking, so that it always shows the real state of the implementation and never goes stale. This is part of the work, not a step after it.

| When | Do |
|---|---|
| You begin work on a story | Review the backlog (`check`, `remaining`), then `start <id> --backlog-reviewed`, before the first change and as you create its branch. Read the card first with `show <id>`. |
| A criterion is met and you have checked it (a test passes, you ran it and saw it work) | `tick <id> <n>` right then, not in a batch at the end. Never tick on intent. |
| Something that was ticked stops being true | `untick <id> <n>`, and say so. |
| All criteria are ticked and the pull request is open | `review <id>`, and `note <id> "PR <link>"`. |
| The pull request is squash-merged into `main` | `done <id>`. This also moves to Ready the stories that were waiting for it, and says when the milestone is complete. |
| Work stops before it is finished: blocked, waiting for the user, or set aside | `note <id> "<what it waits for>"`. Leave it In progress if you will come back soon, otherwise `ready <id>`. |
| Something worth knowing later comes up on a story: a decision, a limit, a follow-up | `note <id> "<text>"`. |

More rules:

- Work on stories in Ready, in the order in which they stand there: by milestone, then epic, then number. E26 belongs to M1 and comes right after E6, because later epics keep their numbers (user decision, 27 Dec 2026). Two exceptions: E1-8 comes right after E1-1, because it finishes the local check and builds the end-to-end harness that every later story relies on, and E2-4 comes before E2-1, so that no screen is built with its words inside (user decision, 25 Dec 2026). `start` refuses a story whose dependencies are not Done; do not force it without a reason you tell the user.
- Keep few stories In progress: the ones actually being worked on now.
- **Keep the lists sorted** (user decision, 25 Dec 2026). Backlog goes by milestone, epic and number, so that the stories of an epic stay together. Ready, In progress and In review are in the order the stories will be taken. Done goes from the story completed last to the one completed first. The commands put a card in its place as they move it. `status` (for every list but Done) and `check` say when a list is out of order, and `sort` puts every list right: run it then, without asking.
- **A large story is begun like any other** (user decision, 26 Dec 2026). The session does not stop before a story of size L, and no model is switched for one: Fable took too long, and it stays for the architecture review and the one trial of a player agent at the end of M1 (user decision, 27 Dec 2026).
- Before you end a turn in which story work happened, run `status` and compare it with what is true. Fix any difference before you report.
- Work that belongs to no story: say so. If it is more than a small fix, propose a story for it to the user.
- The commands change status, ticks, comments and the "Tech debt" label only. What a story asks for (its title, goal, criteria, dependencies) and adding or removing cards follow a decision by the user: make such a change only when they have decided it, and tell them what you changed. Two things are decided for good: a tech debt ticket from the architecture review or an audit, made with `debt`, and the new wording of a criterion of which a part already belongs to a later story. Such a criterion then names the story that brings that part; do it without asking, put a `note` on the card, and tell the user (user decision, 27 Dec 2026).
- Story E1-9 (the Microsoft app registration) is the user's own task. Tick its criteria only on what the user reports.

## Rules that hold everywhere

- The UI never touches files, the network or tokens. It sends typed commands to the core and draws the events it gets back.
- Everything a player can change sits in the instance's own folder. Shared game files are read-only and verified by hash.
- Tokens exist only in memory and the OS credential store, never in files or logs.
- Every text a player reads is in `text/en/`, never in the code ("Writing a text" in `ui-conventions.md`).
- Labels and messages are for the log and for the player only. Logic always uses error codes or enums, never a text (user rule, 26 Dec 2026).
- Simple by default: common controls first, the rest behind "More options", a More menu or a details switch.
- Fixed wording: "More options", "Vanilla", "Logs", "Instances", "Go back" (history), "Restore" (world backups only). The accent colour is violet, never green or teal.
- The stack is Tauri 2 with a Rust core and a React and TypeScript UI (confirmed by the user). Every design decision is settled by the user and written into `docs/knowledge/product.md`, which also lists what was left out on purpose.

## Environment

Windows 11. Installed for the build: Rust (rustup, stable, MSVC target), Node.js LTS with npm, Visual Studio Build Tools 2022 with the C++ tools and a Windows SDK, WebView2, and `cargo-audit` for the milestone build. A shell opened before the install may not have `%USERPROFILE%\.cargo\bin` and `C:\Program Files\nodejs` on its PATH yet. Python is not installed; the existing scripts use perl and bash, and headless Edge for the mockup check in `docs/mockup-check/`.

Run the project's commands (`perl tools/...`, `bash tools/...`, `git`, `gh`) in Git Bash. In PowerShell on this machine `bash` is the WSL launcher and `perl` is not on the PATH.

To open the app while developing, run `npm run tauri dev` (after `npm ci` on a fresh clone). `cargo run -p mc-launcher-cli -- info` calls the core with no window. `npm run e2e` runs the end-to-end scenarios. `bash tools/check.sh --live` adds the live scenarios, which ask Mojang and start the real game; `npm run e2e:live` runs those that start it. `npm run bindings` writes the TypeScript side of the bridge anew after a change to a command, an event or a type of the core.

Never open a window that takes the focus: the user works in other programs meanwhile (user decision, 24 Dec 2026). Start the app only through the end-to-end harness, which keeps it on a desktop of its own, unless the user asks to see it.

The Microsoft app is registered, and Mojang approved it on 29 Dec 2026 (story E1-9, `docs/microsoft-app-registration.md`). Real sign-in works, with the user's own account: only they try it. Automated tests use the stand-in and never a real account.
