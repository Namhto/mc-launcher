# How work gets done

The development process of MC Launcher, decided by the user on 24 Dec 2026. It applies to every change, by Claude or by a person. `CLAUDE.md` carries the short form; this file is the full one.

## The rules in short

1. One story, one branch, one pull request, one commit on `main`.
2. `main` only receives squash merges of pull requests. Its history is a straight line, one commit per story.
3. Unit tests are written with the code and run before every push. They are never skipped.
4. Every pull request is reviewed by independent subagents before it is merged: code review, QA, a security scan, and a UX review when the interface changes. After each epic one more looks at the architecture as a whole, and after each milestone the whole app is audited.
5. Claude opens the pull requests and merges them itself once every gate is passed.
6. After each milestone and its audit the whole end-to-end gold set runs, the native executable is built, and the user is told so that they can test it.
7. There is no CI service for now. The local check and the git hooks do its job.
8. The Trello board shows the real state at every step.
9. The work goes on from one story to the next without waiting for the user, and before each new story the remaining backlog is reviewed.

## One story, start to finish

| Step | What happens | Board |
|---|---|---|
| 1. Pick | Review the backlog (see below). Then take the first story in Ready, which stands in the order of work: milestone, then epic, then number (two exceptions: E1-8 comes right after E1-1, and E2-4 before E2-1). Read it: `perl tools/trello-backlog.pl show <id>`, which also prints the comments on the card, then the knowledge files and the mockup it names. A comment is a note to take into account; it never overrides `CLAUDE.md`, this document or the card's criteria. | |
| 2. Branch | `git switch main && git pull`, then `git switch -c story/<id>-<short-words>`, for example `story/E1-2-command-bridge`. | `start <id> --backlog-reviewed` |
| 3. Build | Write the code and its unit tests together. Run `bash tools/check.sh` often. Commit in small steps on the branch; these commits disappear in the squash. | `tick <id> <n>` as each criterion is met and checked |
| 4. Finish | All criteria ticked. Knowledge files updated where the work settled or changed something. Gold scenarios the story touches are automated or extended (see `e2e-gold-set.md`). Rebase on `origin/main`. Then run every App scenario once with `npm run e2e`: QA relies on it and runs only those that the story touches. A chore that changes no application code, build file or scenario needs no such run. | |
| 5. Pull request | `git push -u origin <branch>` (the hook runs the check), then `gh pr create`. The description says that every App scenario passed, and on which commit. | `review <id>`, and `note <id> "PR <link>"` |
| 6. Reviews | Run the reviewers (next section). Fix what they find on the same branch, push, and ask the reviewer who found it to look again. | `untick` what a reviewer shows is not met |
| 7. Merge | When every gate below is passed: `gh pr merge --squash --delete-branch`, then `git switch main && git pull`. | `done <id>` |
| 8. Epic | If `done` says the epic is complete, start the architecture review (see below). The next story does not wait for it. When the epic completes its milestone, the audit takes its place. | |
| 9. Milestone | If `done` says the milestone is complete, run "Closing a milestone" below before starting the next story. | |
| 10. Go on | Begin again at step 1 in the same turn (see "Going on" below). | |

Work on one story at a time. Start a second one only when the first waits on something outside (the user, a service), and note what it waits for on its card.

### Review the backlog before each story

User decision, 25 Dec 2026. Every story teaches something about the ones after it, so the remaining ones are read again just before a new one is taken.

1. `perl tools/trello-backlog.pl check` tests what a script can test: a story depends only on earlier ones that exist, the numbers have no gaps, every list is in its order.
2. `perl tools/trello-backlog.pl remaining` prints every story that is not Done, in the order of work. Read all of it and ask:
   - **Dependencies.** Does a story need something that a later story builds, also where the card does not say so? Does it name a dependency that no longer holds? Can each of its criteria be met at the moment it is worked on, or does one wait for a later story without saying so?
   - **Order.** Is the next story still the right one? Would a later one save work, or a risk, if it came earlier?
   - **Coherence.** Do two stories build the same thing, or contradict each other, a decision in `docs/knowledge/product.md`, or what has been built since the card was written? Does something that was found out in the last story belong on a card?
3. Act on what was found:
   - Nothing: go on, and say in one line of the next message to the user that the review found nothing.
   - Something to know for a later story: put it on that card with `note`, and go on. `remaining` does not print the comments; `show` does, when the story is taken.
   - A criterion of which a part already belongs to a later story: reword it so that it names that story, put a `note` on the card, and tell the user in the next message. This needs no question (user decision, 27 Dec 2026). Look for it in every review: a criterion that cannot be met holds up its story.
   - Any other change to what a story asks for, to its dependencies, to the order or to the set of stories is the user's decision. Propose the exact change in the next message. Wait for the answer only when it decides what the next story is or what it has to do; otherwise go on.
4. `start <id> --backlog-reviewed`. The option says that this review was done just before, so never add it without having done it.

### Going on

User decision, 25 Dec 2026. A finished story does not end the turn. The report on it goes into the next message the user gets anyway. The turn ends only when

- reviewers or another long run are still at work and nothing else can be done meanwhile: say what is being waited for, and go on when it reports;
- something is needed that only the user can give: a decision that is theirs, an answer, an account, a thing to try;
- a milestone has just been closed: the message about its build ends the turn, so that the user sees it. The next milestone begins in the next turn, without waiting for what they report from their test;
- the user asked for something else, or to stop.

`done` leaves a note of what comes next in the folder of git, and `tools/keep-going.sh`, which Claude Code runs when a turn is about to end, holds the turn up once when that note is still there. `start` takes the note away, and so does the comment on the milestone card (step 8 of "Closing a milestone"), so that the message about a build is not held up. A note older than four hours counts for nothing.

## The reviewers

The reviewers are subagents defined in `.claude/agents/`. They only read and run; they change no file, no branch and no card. Whoever implemented the story fixes what they find.

| Reviewer | Runs on | Verdict needed to merge |
|---|---|---|
| `code-reviewer` | every pull request | `APPROVE` |
| `qa` | every story pull request, and every fix | `PASS` |
| `security-reviewer` | every pull request that changes code, dependencies, build files or configuration | `CLEAR` |
| `ux-reviewer` | every pull request that changes a screen or text the player sees | `MATCHES` |

How to run them:

- These four run on Opus, whatever model the session itself uses (user decision, 25 Dec 2026; before that they ran on Fable): the `model` line in each file of `.claude/agents/` says so.
- Start them after the pull request is open and the check passes. They run at the same time, but only one of them has the app open: where both QA and the UX reviewer apply, the UX reviewer starts when QA has reported, or QA says that it needs no scenario.
- Tell a reviewer only the branch name and the story id (or "chore"; for a fix, the branch and the pull request number, since a fix has no card). Do not tell it why the change is right or what to conclude. It reads the card and the code itself.
- Post each report on the pull request as a comment (`gh pr comment`), verdict first, so the trail stays with the change. The comments are public: take out home paths, scratch folders and anything private before posting.
- A `blocker`, a QA `FAIL`, or a security finding of high or medium severity is fixed before the merge. The reviewer who found it runs again on the fixed branch.
- A missing test that QA finds, for example with a deliberate error, blocks the merge in two cases only (user decision, 27 Dec 2026): the error could affect a player, security or saved data, or a criterion of the story, or the defect that a fix is for, has no test at all. Anything smaller is a note in the pull request.
- A `should fix` is fixed now, or the pull request says why not.
- A second look is short, also for QA: the reviewer looks at what the new commits changed, and at its own findings, and gives its verdict on the new head.
- QA is kept short (user decision, 27 Dec 2026, because a round took 17 to 37 minutes and grew with the app; before that QA tested the whole story in every round). It does not repeat the local check, tries 8 deliberate errors at most in a round, each against the tests of its part, and runs only the gold scenarios that the story touches. The price is accepted: the App scenarios do not all run again after a review fix or a rebase, so a fix that breaks a part far from it is found by the unit tests, or by the next run of all scenarios, which is the one before the next pull request or the one at the milestone.
- Every reviewer that applies must have passed the final head, so wait for all reports of a round, fix everything in one commit, and ask them all once more.
- Low findings and nits that a passing review leaves may stay. They are listed in the pull request, and taken up in a follow-up pull request with its own review when they matter. This is what ends the rounds: a merge never happens on a head that no reviewer has passed.
- A finding that the implementer believes is wrong is not ignored and not overruled: it goes to the user with both views.
- Do not change the branch while a reviewer is reading it. Wait for its report.
- A fix gets the same care as the change: test it before pushing. A careless fix costs a whole round.
- A report ends with what the reviewer ran and touched. Read that part too.
- A reviewer that could not check something says so. What nobody could verify is listed in the pull request, and at the milestone it becomes something the user is asked to try.

## The architecture review after an epic

User decision, 25 Dec 2026. A reviewer of a pull request sees one change. The `architecture-reviewer` sees what the stories of an epic have become together, and compares it with the written decisions. It runs on Fable, once an epic, so that the strongest model is used where it reads the most and runs the least.

1. When `done` says that an epic is complete, check out `main` in a folder of its own, so that the next story can begin meanwhile: `git worktree add --detach ../mc-launcher-main origin/main`. Start the reviewer with the epic and that folder, and nothing else. Remove the folder when it has reported (`git worktree remove`).
2. Act on the three groups of its report:
   - **Small fixes** go together into one `chore/` pull request.
   - **Tech debt** becomes a ticket in the epic that was reviewed, without asking the user: `perl tools/trello-backlog.pl debt E4 S "<title>" "<goal>" "<criterion>" ...`. Each one names the decision, the places in the code and the harm; what does not is not a ticket. Put the places and the harm on the card with `note`.
   - **Questions**, where the decision may be out of date, go to the user with both sides and a recommendation.
3. A ticket is a story like any other, taken in the order of work, so it usually comes next. It may wait when the next story would change the same code anyway. The milestone is not closed without it.
4. Tell the user the verdict and the tickets in the next message. The tickets of an epic do not call for another review of it.

The epic that completes a milestone gets no review of its own: the audit of the milestone looks at the architecture of the whole app, and so at that epic too (user decision, 30 Dec 2026).

Only one architecture review runs at a time. When two epics end close together, one run looks at both, and the tickets go into the later one.

## What a late finding teaches

User decision, 29 Dec 2026. An audit of the whole project found small defects that every review of a pull request had passed ([audit-2026-12-29.md](../audits/audit-2026-12-29.md)). Whatever is found after its pull request was merged, by an audit, by the user or by chance, shows a gap in how the work is checked. Its fix closes the gap as well, in the same pull request, with the first of these that can hold it:

1. **A guard that runs by itself:** a test, a lint rule, or a step of `tools/check.sh`.
2. **A rule where the next one who builds such a thing reads it:** in `docs/knowledge/`, beside the part that it is about.
3. **A line in the file of the reviewer** who should have seen it (`.claude/agents/`), short enough to be answered with yes or no.

The pull request says which one it was. A finding that comes from one slip and would not come again needs none, and the pull request says that.

**Small tickets of the same part are one ticket.** Each pull request costs a round of reviewers, so what an audit or an architecture review finds in one part of the launcher goes into one ticket with several criteria, as long as it can be read in one sitting (user decision, 29 Dec 2026).

## Tests

- **Unit tests come with the code, in the same branch.** Every piece of new or changed logic has tests that would fail if the logic were wrong. Core logic is tested in Rust without the UI; UI logic and components in TypeScript.
- **They are run, not assumed.** `bash tools/check.sh` checks the format, lints and runs every unit test of the core and the UI. Git runs it before every push.
- **The check enforces the rule.** It fails when a branch changes code and no test (for Rust, where tests sit next to the code: no line changed in the test part of any changed file), when the Rust workspace has no test at all, or when the UI lacks its `lint`, `typecheck` and `test` scripts. `ALLOW_NO_TESTS=1` exists for a change with no logic (a rename, a colour token); the pull request then says why, and QA confirms it.
- **A test is never weakened to pass.** No skipped tests, no removed assertions, no raised timeouts to hide a failure. If a test is wrong, fix the test and say so in the pull request.
- **A defect gets a test first.** A bug fix starts with a test that fails because of the bug.
- **A test leaves nothing behind.** It ends the processes that it started and drops the core before its folder. The Rust tests get a temporary folder of their own in `tools/check.sh`, and the check fails when something is left in it.
- **End-to-end tests** are the gold set, in `e2e-gold-set.md`. They run in one group with one app open at a time, and two groups never run side by side: many apps at once slow the computer down for the user, who works on it meanwhile, and can bring its graphics driver down.
- **Running the app never disturbs the user** (user decision, 24 Dec 2026). They work in other programs meanwhile, so no window may appear in front of them or take the focus. Sessions and reviewers start the app only through the end-to-end harness, which keeps it on a desktop of its own; to look at a screen, take a screenshot through it. Starting the executable directly or `npm run tauri dev` is for when the user asks to see the app.
- **When the real thing cannot be used.** Some criteria need what an automated run cannot have. Where it is a real Microsoft account, the criterion is ticked on tests against a local stand-in that gives the documented answers, error cases included. Where it is a person's eye (shaders look right, a skin shows in the game), it is ticked on what the run can observe: the files, the log, the process. In both cases a comment on the card says what was not seen for real, and that part goes on the list of things the user tries on the milestone build. A stand-in is never a reason to skip the test.

## Pull requests and merging

The pull request becomes the commit: GitHub uses its title as the commit title and its description as the commit message.

- **Title:** the story as on its card, `E1-2 Typed command and event bridge between UI and core`. For other work, a plain sentence in the imperative.
- **Description:** what changed and why, in a few lines; the story link; what was tested and how; the reviewers' verdicts; anything nobody could verify. No checklists, since this text is the commit message.

Gates before `gh pr merge --squash`:

1. `bash tools/check.sh` passes on the head of the branch.
2. Every acceptance criterion on the card is ticked, each on evidence.
3. Every reviewer that applies has given the verdict in the table above, on the current head.
4. The branch is rebased on the current `origin/main`. After a rebase that changed code, the check runs again.
5. The knowledge files are true to what was built.

Git rules:

- Never commit on `main`, never push to `main`, never merge locally into `main`.
- Never use `--no-verify`. If a hook refuses, fix the cause.
- `git push --force-with-lease` is allowed on your own work branch after a rebase, and nowhere else.
- Branches are deleted when merged.

## Work without a story

Small work that belongs to no story (a tool, a document, the process itself) goes the same way on a branch `chore/<short-words>`, and a defect on `fix/<short-words>`. Say in the pull request that it has no story. `code-reviewer` always runs; `security-reviewer` and `qa` run when the table above says so. Anything larger than a small fix is proposed to the user as a story first.

A defect found in a story that is already Done gets a comment on that story's card, a failing test first, and a new step or scenario in the gold set, so that the set would catch it next time. A defect in a script of `tools/` gets its test in `tools/test.sh` and no scenario: the gold set covers the launcher, and the check runs the tools tests before every push (user decision, 25 Dec 2026).

## Closing a milestone

A milestone is complete when every one of its stories is in Done. `perl tools/trello-backlog.pl done <id>` says so when the last one lands, and `perl tools/trello-backlog.pl milestone M1` shows it at any time.

1. **Main is current.** `git switch main && git pull`. The tree is clean. The architecture review of every epic of the milestone but the last has reported, and its tickets are Done.
2. **Audit** (user decision, 30 Dec 2026). Audit the whole app as [audit.md](audit.md) says: architecture, code, security and interface, one reviewer after the other. The report goes into `docs/audits/` through a `chore/` pull request, and what it calls for is corrected before the next step. It runs once for a milestone: when its tickets are Done and `done` says again that the milestone is complete, go on with step 3.
3. **Check.** `bash tools/check.sh` passes.
4. **Gold set.** Run the `qa` reviewer in milestone mode: every scenario of this milestone and of all earlier ones. Automated ones run with `bash tools/check.sh --e2e --live`, on a test build of this commit; manual ones are walked through where possible. A live check that a story defines is a Live scenario of the gold set (the newest-snapshot check of E4-2 is G1-8), so it runs here with the others.
5. **Fix.** A failed scenario is a defect: fix it through a `fix/` pull request, add what the gold set was missing, and run the set again. A milestone is not closed on a failing gold set.
6. **Build.** `bash tools/milestone-build.sh M1` builds the native executable and the installer, runs against that executable the gold scenarios that need no development switch, G0-1 first, and prints the full paths and SHA-256 sums. The files land in `builds/`, which is not kept in git. The script also stops when a Rust crate or an npm package has a known vulnerability (`cargo audit`, `npm audit`): update the package, or bring it to the user when there is no fix.
7. **Tag.** `git tag -a m1 -m "M1 Play vanilla" && git push origin m1`, so the build can be traced to its commit.
8. **Record.** Add the run to "Run history" in `e2e-gold-set.md` and bring "Where the project stands" in `README.md` up to date, and measure its pills again with `perl tools/scan-pills.pl` (`scans.md` says how, with a Sonar server that is set up for it and removed again), all through a `chore/` pull request. Put a comment on the milestone card: `perl tools/trello-backlog.pl note M1 "<commit, gold set result, where the build is>"`.
   **Only for M1, on trial** (user decision, 25 Dec 2026): before the user tries the build, a subagent on Fable uses the app as a new player. It gets tasks from the first-use test (E19-7), such as "give the game more memory", and none of the design documents, and works through the end-to-end harness. It reports where it hesitated, what it pressed wrongly and which words it did not understand, and checks the launcher against complaints about the official and the other launchers that it can name a source for. It acts out no mood and makes no tickets: its report goes to the user with the build. Whether it becomes a fixed part of a milestone is decided on what that report was worth.
9. **Tell the user.** In the message that ends the turn, and with a push notification when that tool is available: the milestone, the full path of the installer and the executable, what is new since the last milestone, the scores of the audit and its questions, the gold set result, and the manual scenarios the user should try themselves (anything that needs a real Microsoft account, or a judgement by eye).
10. **Do not wait for the test.** The message ends the turn. The next milestone begins in the next turn, whether or not the user has tried the build. What they report from their test becomes `fix/` work or new stories, by their decision.

**When a milestone waits on one story.** A story can stay open for a reason outside the work, for example E1-9, which is the user's own task. Work does not stop: once a milestone has nothing left in Backlog, `done` also moves to Ready the stories of the next milestone whose dependencies are Done (one milestone ahead, no further). `done` names the stories a milestone still waits for once one or two are left. Tell the user then that the milestone build waits for them. When the last story closes, run the routine at once, on `main` as it is at that moment, and say in the message which stories of the next milestone the build already contains.

## What enforces this

| Rule | Enforced by |
|---|---|
| Squash merges only, branches deleted on merge, commit text taken from the pull request | The GitHub repository settings (merge commits and rebase merges are switched off) |
| No commit on `main`, branch names | `.githooks/pre-commit` |
| No push to `main`, the check before every push | `.githooks/pre-push`, and for `main` also the GitHub ruleset |
| Format, lint, unit tests, tests come with the code. Packages match the lock files. The scripts in `tools/` pass their own tests (`tools/test.sh`). Also: the scripts and hooks parse, the settings file is valid, every reviewer file has a name, a description and the model that was decided for it, and the documents hold no em dash (the house style of this repository's documents) | `tools/check.sh` |
| The backlog is reviewed before a story is taken | `start` in `tools/trello-backlog.pl` refuses a story until `--backlog-reviewed` is added. That the review was really done rests on whoever adds it. |
| A session goes on after a finished story | `tools/keep-going.sh`, the Stop hook in `.claude/settings.json`, holds a turn up once when `done` left a note and no story was started since |
| The lists of the board stay sorted: Backlog by milestone, epic and number, Ready in the order the stories are taken, Done from the latest | The commands of `tools/trello-backlog.pl` place a card as they move it, `status` (for every list but Done) and `check` say when a list is out of order, and `sort` puts it right |
| The hooks are active in a clone | `git config core.hooksPath .githooks`, which the session-start hook in `.claude/settings.json` sets each time |
| Reviews, ticks on evidence, the milestone routine | This document and `CLAUDE.md`. Nothing mechanical: they hold because they are followed. |

The hooks, the session-start commands in `.claude/settings.json` and the scripts in `tools/` are files of the branch that is checked out, and they run on this computer; the Trello script reads the credentials. All branches here are the owner's own. The check also runs the branch's own build and test scripts. Before checking out a branch that came from someone else, read what it changes there without checking it out: `git diff main...<branch> -- .githooks .claude tools CLAUDE.md package.json`, and its build scripts once the project exists.

The repository is public since 24 Dec 2026. A GitHub ruleset on `main` refuses direct pushes, force pushes and deletion: a change needs a pull request, merged by squash. The local hook stops the same thing earlier.

Since then everyone can read the code, the documents, the pull requests and their comments. Nothing private goes into them: no token, no personal detail beyond the contact address in the README, no full home path in a review report.

## Not now

- **A CI service.** Left out by the user's decision. When it comes back it runs `tools/check.sh` and the gold set on every pull request, and the pre-push hook can then get lighter.
- **Human review of every pull request.** The user tests at milestones. They can read or stop any pull request at any time.
