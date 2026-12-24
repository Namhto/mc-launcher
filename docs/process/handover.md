# Handover: from planning to implementation

Written on 24 Dec 2026 by the session that planned the launcher and set up the process, for the session that starts the implementation. Everything that lasts is in `CLAUDE.md`, `docs/process/workflow.md`, `docs/knowledge/` and on the Trello board. This file holds only where things stand today and what to do first.

**Delete this file in the pull request that records the M0 gold set run** ("Closing a milestone", step 7). By then every line of it is either done or out of date. Until then, skip the steps that are already done: the board says what is true, this file only says how it began.

## Where things stand

- `main` holds the design knowledge and the process (reviewers, hooks, scripts, gold set). There is no application code.
- The board has 148 stories in 25 epics and 7 milestones. Nothing is in progress. The nine stories of M0 are in Ready. Criterion 1 of E1-1 is already ticked (the stack is confirmed and written down).
- All 148 stories were read again on 24 Dec 2026 against the design decisions and the process. The board's own check passes, no story depends on a later one, and no contradiction was found. Nothing blocks the start.
- Installed and tried: Rust stable with the MSVC target, Node.js LTS with npm, the Visual Studio C++ build tools, WebView2 (version 159 on that day). Not installed: Java (the launcher fetches its own runtimes), Python, and the WebDriver tools the end-to-end harness needs (`tauri-driver`, and an Edge WebDriver that matches the installed WebView2).

## What to do first

1. Read `CLAUDE.md`, `docs/process/workflow.md` and `docs/knowledge/README.md`. The session-start hook has already printed the board state.
2. Run `bash tools/check.sh`. It should print CHECK OK, with the Rust and UI parts skipped.
3. Tell the user that **E1-9 is theirs** and that M0 does not close without it: they register the Microsoft app, send the review form and hand over the client ID (`docs/microsoft-app-registration.md`). The approval itself is not needed for M0. Real sign-in needs it, and it is given by hand, so it can take a while.
4. **E1-1**, the scaffold. The scripts expect this from it, and the story makes scripts and scaffold agree:
   - a Cargo workspace with its `Cargo.toml` at the repository root, or in `src-tauri/`;
   - `package.json` at the root, with the scripts `lint`, `typecheck` and `test`;
   - `src-tauri/tauri.conf.json` (or `Tauri.toml`), and `npm run tauri build` for the release build;
   - at least one Rust unit test, or the check fails;
   - `cargo clippy` and `cargo test` passing on a fresh clone before any UI build exists (Tauri looks for the frontend folder at compile time).
5. **E1-8** next, out of number order (`CLAUDE.md` says why). It finishes the local check, records the version manifests as test fixtures, makes the milestone build work and builds the end-to-end harness far enough for G0-1. One item is left to it from the reviews of the first pull request: let the harness be pointed at a given executable, and mark in `e2e-gold-set.md` which scenarios need a development switch.
6. Then E1-2 to E1-7 in order.

`perl tools/trello-backlog.pl show <id>` prints the comments on a card. Several M0 cards carry one from this session.

## What the process has not been through yet

- The Rust, UI and end-to-end parts of `tools/check.sh` and the whole of `tools/milestone-build.sh` have never run, because no project existed. Expect to adjust them in E1-1 and E1-8.
- The `qa` and `ux-reviewer` subagents have never run. `code-reviewer` and `security-reviewer` have, on the pull requests that set up the process.
- No story has gone through the flow yet. The first one will show what is missing; fix the process documents in the same pull request when it does.
- None of the gold scenarios is automated.
- GitHub gives no branch protection to this repository on its plan. The git hooks on this computer are the only guard on `main`.

## Good to know on day one

- A look by one reviewer took four to eight minutes in the first pull requests and a good share of a session's budget. The workflow says how to keep the rounds few.
- Eleven stories are size L (`summary` counts them per milestone); the first is E1-4. The user wants to be told before each one begins, to switch the model to Fable: see "Large stories" in `CLAUDE.md`. If one turns out to be two pieces of work, propose the split to the user; do not split a card yourself.
- Several cards point forward to a later story ("arrives with E10-1"). Those are notes for the reader, not dependencies: build what the card asks for and leave the rest to the later story.
- A shell opened before the tools were installed may lack `cargo` and `node`: add `~/.cargo/bin` and `C:\Program Files\nodejs` to its PATH.
- The Trello script retries reads, moves and ticks, which is harmless, and never repeats a comment. If a `note` times out, look at the card with `show` before repeating it.
