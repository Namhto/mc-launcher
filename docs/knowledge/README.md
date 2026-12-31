# MC Launcher: project knowledge

What was decided before the first line of code, in a form that is quick to read during implementation. Written on 24 Dec 2026 from the original plan page, the mockups and the user's decisions. The plan page has since been removed: these files are the only copy of the design.

## Which file answers what

| File | Read it when you need |
|---|---|
| [product.md](product.md) | What the launcher is and what it must do, area by area, with every design decision the user has settled, and what was left out on purpose. |
| [architecture.md](architecture.md) | The two layers, the system diagram, key decisions with their alternatives, where the code lives, the core modules and what each owns, outside services with their limits, security rules, testing and risks. |
| [data-model.md](data-model.md) | The data folder layout and the shape of `instance.json`, a preset file and a lockfile entry. |
| [flows.md](flows.md) | The steps of sign-in, install and launch, and applying a preset. |
| [rules.md](rules.md) | Case-by-case behaviour: Java settings, preset or modpack, server scopes, moving up, first-run import, data packs, moving a world. |
| [screens.md](screens.md) | The first five minutes, what each screen shows first and what sits one step deeper, and all screens with their mockup and stories. |
| [ui-conventions.md](ui-conventions.md) | Simple by default, the fixed wording, colours, type, shared parts, and how to read and check the mockups. |
| [roadmap.md](roadmap.md) | Milestones, epics, order of work, and how to read the backlog, which lives in Trello. |

## Where things live

| What | Where | Notes |
|---|---|---|
| Stories, status, acceptance criteria | Trello board [mc-launcher](https://trello.com/b/PGuyKfqV/mc-launcher) | The only copy. Read and kept current with `perl tools/trello-backlog.pl`, see [roadmap.md](roadmap.md). |
| Design knowledge | This folder | The only copy of the design, and the working reference during implementation. |
| Mockups | [Minecraft launcher mockups](https://claude.ai/artifact/W3kZBFa1xtfV9jHRxhYFLJ) | Sources live in the canvas, not in this repository. Its pages: Screens, Rules, Parts, Window sizes, Easter egg. |
| How the rules for window sizes came about | [MC Launcher: window sizes and hierarchy](https://claude.ai/artifact/D5P9s5VtexoqoxJzdEhYi7) | The drafts of 27 Dec 2026 with every window and the variants that were not taken. The settled result is in [ui-conventions.md](ui-conventions.md) and on the canvas above. |
| Mockup pictures in the README | `docs/images/` | The artboards `Main`, `NewInstance`, `PresetDetails` (`presets.png`), `MoveUp`, `InstanceSettings` and `SignIn` at the frame size in `canvas.json`. All six were taken on 29 Dec 2026, and `Main`, `NewInstance` and that of a preset again on 30 Dec 2026 after a change, and that of a preset once more on 31 Dec 2026, with the violet block as the icon of the app and the blocks of the instances (user decision, after Mojang had approved the app ID; until then the pictures had neutral drawings). Two things differ from the canvas, in copies of the artboards: the face in the account item is that of the user's own skin (user decision; the drawn one looks much like the usual skin of the game), and the icons of the mods on `PresetDetails` are left out, because they belong to the authors of the mods. Do the same when a mockup changes and a picture is taken again. |
| Architecture picture in the README | `docs/images/architecture.svg` | Written by hand after the drawing of the first plan page. Kept in step with [architecture.md](architecture.md). |
| Mockup run check | `docs/mockup-check/` | See [ui-conventions.md](ui-conventions.md). |
| Microsoft app registration | `docs/microsoft-app-registration.md` | How the app was registered and approved (E1-9, done). Kept as the record. |
| How work gets done | `docs/process/workflow.md` | Branches, pull requests, reviews by subagents, tests, closing a milestone. |
| End-to-end gold set | `docs/process/e2e-gold-set.md` | The scenarios run after each milestone, and how the set grows. |
| Audits of the whole app | `docs/audits/`, `docs/process/audit.md` | The health of the app on a day: what is in good shape, what was found and what was not looked at. A report is not changed afterwards. Each milestone is audited before its build, as the second file says. |
| Pills of the README | `docs/process/scans.md`, `tools/scan-pills.pl` | Test coverage and known vulnerabilities, measured again when a milestone is closed. |
| Local check and milestone build | `tools/check.sh`, `tools/milestone-build.sh` | The check runs before every push; there is no CI service for now. |

## How to use these files

- Before a story: read its card (`trello-backlog.pl show <id>`), then the parts of these files it touches. A card's acceptance criteria say what to build; these files say how the pieces fit and which rules hold everywhere.
- Epic and story numbers in these files (E4, E6-3) are those of 24 Dec 2026. If a number no longer fits, find the story by its words with `trello-backlog.pl find`.
- When implementation settles or changes something written here (the stack, a file format, a rule), change the file in the same piece of work, so it stays true. If the change is one the user has not decided, ask first.
- Facts about outside services (endpoints, rate limits, version numbers) are a reading of 24 Dec 2026. Check them again before relying on one.
