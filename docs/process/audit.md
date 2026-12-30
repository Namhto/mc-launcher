# The audit of a milestone

User decision, 30 Dec 2026. When the last story of a milestone is Done, the whole app is audited before the milestone is tested and built, so that the build the user gets has the corrections in it. A review of a pull request sees one change, and the architecture review sees one epic. The audit sees everything together, with the same criteria each time, so that the scores can be compared.

The prompt was written by the user for the first audit ([29 Dec 2026](../audits/audit-2026-12-29.md)). "Rules for all reviewers" and the criteria below are theirs. The first part says how an audit is run, with what the first one taught.

It looks at the whole project and hardest at what changed since the last audit: `git log --oneline <commit of the last report>..HEAD` names it. It takes the place of the architecture review for the epic that completes the milestone. The other epics keep theirs.

It is read-only. Until the report is written, nothing in the project changes, nothing is installed and no ticket is made. Normal build output is fine. It runs on the computer that the user works on every day, so their files, accounts and running programs stay as they are.

## Step 1: Run the reviewers

Run the `architecture-reviewer`, the `code-reviewer`, the `security-reviewer` and the `ux-reviewer`, **one after the other**. Together they brought the graphics driver of the computer down (29 Dec 2026). One after the other took 65 minutes then.

Each one gets, because it does not see the conversation:

- the commit and the folder where it is checked out, and that this is an audit of the whole project which replaces its usual task: no branch, no card, no `VERDICT` line;
- the commit of the last audit, and that what changed since is looked at the most closely;
- "Facts for all reviewers" and "Rules for all reviewers" below, and its own section, all in full;
- the milestones and epics that are done, so that it does not report as missing what a later story builds.

The `ux-reviewer` also gets the mockups (the link is in [../knowledge/README.md](../knowledge/README.md)) and the exact steps to start the app through the end-to-end harness and to take a screenshot. If it cannot open the mockups, give it their content.

### Facts for all reviewers

- `docs/knowledge/` is the design with every decision that was taken, and `CLAUDE.md` holds the rules. A documented decision of the user is not a finding. If you think that one is harmful, make it a question.
- What a later story builds is not a finding because it is missing. `perl tools/trello-backlog.pl find <words>` and `show <id>` read the backlog.
- Do not change, create or delete a file of the project, do not commit, do not change the board. Scratch files go into a folder of your own in the scratch folder of the session. Write your notes there after each area, so that a crash does not lose them.
- Never open a window on the user's desktop. Never touch the data folder of their own launcher, their credential store, their clipboard or a program that you did not start.
- Only the code reviewer runs the test suites, and only the UX reviewer opens the app, one at a time and through the harness. At most two heavy commands run at once.
- Outside services are asked only as the project's own code asks them in normal use. Hostile input goes to a local stand-in.
- Do not start other agents.

## Step 2: Challenge their findings

For every MUST FIX, open the cited code or screenshot yourself and check that the problem is real. For COULD FIX, check anything that looks doubtful. Then give a verdict on each finding:

- **Agree**
- **Agree, but change the priority**, and why
- **Disagree**, and why

Reject any finding whose evidence does not hold up. If a "Suspected" finding is plausible but cannot be confirmed, keep it labelled as such and make its ticket an investigation, not a fix. Do not replace rejected findings with new ones to fill the list: a short report, or one with no findings in a domain, is a good result.

Also challenge the scores, and look for anything important that the reviewers missed, held to the same standard of evidence. When two reviewers report the same root cause, merge the findings into one.

## Step 3: Write the report

Write it to `docs/audits/audit-YYYY-MM-DD.md`. It reads as the state of the app at that commit: nothing about how the audit went, no questions to the user, no screenshots, no home paths (user decision, 29 Dec 2026). In this order:

1. **Summary:** the commit, the four scores beside those of the last audit, the most important problems (3 at most, or none), and what is in good shape.
2. **Findings by domain:** each accepted finding with its place and how sure it is.
3. **Tech debt:** the findings that are worth a correction, grouped by root cause and ordered by priority, each with the problem and why it matters, the files, the approach, criteria that can be checked, the priority (MUST or COULD) and the size (S, M or L).
4. **Coverage:** what was not reviewed, and which checks could not be run.

## Step 4: Act on it

- **MUST FIX** is corrected before the milestone is tested and built.
- **COULD FIX** goes together into one or two tickets, by the part of the launcher that they are about, and is corrected before the build as well. What is not worth its pull request stays in the report, which says so.
- The tickets are made with `perl tools/trello-backlog.pl debt`, without asking, in an epic of this milestone. A correction of minutes needs no ticket and goes into the `chore/` pull request that brings the report. Each correction closes its gap: "What a late finding teaches" in [workflow.md](workflow.md).
- **Questions**, such as a decision that may be out of date, go to the user in the message about the build, each with a recommendation. They do not hold up the build, unless a MUST FIX depends on the answer.
- The tickets of an audit do not call for another audit or another architecture review.
- A finding of high severity in security, or a loss of data, is told to the user at once.
- **A security hole that somebody could use is corrected first.** The repository is public, so its details enter the report, the ticket and the pull request only when the correction is on `main`. Until then they are told to the user alone, and the pull request of the correction says no more than it has to.

---

# Rules for all reviewers

## Judgment

- **Do not invent problems. Finding nothing is a good result**, not a failed review. If an area is healthy, say so and move on. Both lists can be empty, and COULD FIX is a maximum, not a target.
- Do not inflate a detail to look thorough, and do not soften a real problem to be kind. Report what the code shows.
- Read the code, or see the behavior in the running app, before reporting on it. If you suspect something but cannot confirm it, label it "Suspected" and say what would confirm it.
- The criteria are a guide, not a quota. Skip those that do not apply. If you find a serious problem that no criterion covers, report it under "Other".
- Take the project's size and documented conventions into account. Do not recommend abstractions that the app does not need today.
- Report a repeated problem once, with its locations, instead of once per file.
- If you find a secret in the code, give its location but never copy its value.

## Output

**1. Score**, with a justification of 2 or 3 sentences:

- **Excellent:** no MUST FIX.
- **Good:** a few isolated MUST FIX, on sound foundations.
- **Bad:** MUST FIX that are numerous or systemic, and that slow down or endanger most changes.
- **Unacceptable:** a serious problem is present now, such as data loss, an exploitable vulnerability or an unusable core flow. Fix it before any new feature.

**2. MUST FIX**, as many as needed. A finding belongs here only if it causes or will likely cause a bug, data loss, a security hole or a blocked user, or if it clearly makes most future changes harder.

**3. COULD FIX**, 5 maximum. Keep the most valuable ones.

For each finding:

- Location (`file:line`, plus the screen for the UX reviewer)
- Principle contradicted
- Evidence: what the code does, or a screenshot for the UX reviewer
- Consequence: a concrete scenario where it goes wrong
- Suggested fix
- Confirmed or Suspected

**4. Questions**, if any: choices that only the project owner can settle.

**5. Coverage:** the areas you read closely, skimmed or did not read.

---

# Code reviewer

Run the project's own checks: `cargo clippy`, `cargo test`, `tsc --noEmit`, the linter and the frontend tests. Use the project's scripts when they exist, without any auto-fix option. If a check fails to run, report the error under Coverage. Report what matters in the results instead of pasting them.

## Core mindsets

- **KISS:** the simplest solution that works, without cleverness or premature abstraction.
- **DRY:** duplicated logic lives in one place. Code that merely looks similar but changes for different reasons can stay separate.
- **YAGNI:** no speculative features, unused options or dead code.

## Names and readability

- **Intent-revealing names:** names say what things mean (`valid_customers`, not `tp` or `x`).
- **Consistency:** the same problem is solved the same way across the codebase.
- **Early returns:** inputs are validated up front, without deep nesting or else chains.
- **No surprises:** behavior matches the name, with no hidden side effects or flag arguments that flip the action.

## Functions and structure

- **Small, single-purpose functions:** one job at one level of abstraction.
- **Few parameters:** related inputs are grouped into structs or objects.
- **Separated responsibilities:** modules do not reach into each other's internals. In Rust, judge this through ownership, module boundaries and traits, not class-based patterns.
- **Tests as a safety net:** core logic and past bugs are covered, and tests check behavior rather than implementation details.

## Rust

- **Error handling:** no `unwrap()`, `expect()` or `panic!` on recoverable paths. Errors are typed, keep their context and are not silently ignored.
- **Async:** no blocking I/O or heavy computation in async commands, no slow work in synchronous commands, and no `std::sync` lock guard held across `.await`.
- **Shared state:** locks are held briefly, and lock order cannot cause a deadlock.
- **Ownership:** no needless `clone()` in hot paths or used only to silence the borrow checker.
- **Unsafe:** every `unsafe` block is necessary, and a comment explains why it is sound.

## TypeScript

- **Type safety:** `strict` is on, with no unjustified `any`, `as`, `!` or `@ts-ignore`.
- **Promises:** no floating promises, and every `invoke` handles its failure.
- **Cleanup:** `listen()` handlers, timers and subscriptions are removed when the component unmounts, including when it unmounts before `listen()` resolves.
- **State modeling:** impossible states cannot be represented (discriminated unions instead of several booleans).

---

# Architecture reviewer

## Boundaries

- **Clear split between Rust and the frontend:** file system, process, token and third-party access lives in one consistent place. UI components never call it directly.
- **Adapters around I/O:** OS and third-party APIs sit behind thin adapters where this helps testing or isolates change. Do not ask for a trait with a single implementation and no testing benefit.
- **Normalization at the edge:** raw API responses, exit codes and OS paths become internal domain models on arrival.
- **Isolated platform quirks:** `#[cfg(target_os)]` code and shell differences stay in dedicated modules. Paths use `Path` / `PathBuf`, not string concatenation.

## IPC contract

- **One source of truth for types:** types shared by Rust and TypeScript are generated or tested, so they cannot drift.
- **Cohesive commands:** commands are thin, delegate to core logic and match user actions. No chatty sequences of calls where one would do.
- **Consistent errors:** commands return structured errors that the UI can act on.
- **Right mechanism:** large or streamed data uses channels, not huge JSON payloads or floods of events.

## Processes and file system

- **Safe writes:** user data is written to a temp file in the same directory, then atomically renamed, so a crash cannot corrupt it.
- **Explicit lifecycles:** every process, watcher, task and handle has an owner and a teardown path. Nothing survives a window close, an error or an app exit by accident.
- **Watcher hygiene:** debouncing and ignore patterns are handled inside the watcher adapter.
- **Structured arguments:** processes start with `Command::new(cmd).args([...])`, never with a concatenated shell string.
- **Data migrations:** persisted files and databases are versioned, and an app update cannot break existing user data.

## Third-party APIs

- **Central client:** timeouts, retries, backoff and rate limits are handled in one place. Only requests that are safe to repeat are retried, and `Retry-After` is respected.
- **Economical calls:** look for duplicate, sequential or N+1 requests, needless polling, and missing batching, pagination or conditional requests.
- **Correct caching:** each cache has a clear key, owner, lifetime and invalidation rule. Look for stale data after a write, and for data leaking between accounts.

## State and offline use

- **Local-first:** UI state, local persisted state and remote state are clearly separated. The app starts and stays usable when offline or when an API is slow.
- **Checks at the right time:** required configuration is checked at startup. Network and folder access are checked when an action needs them, with a clear error.
- **Conflicts:** when local and remote data can both change, the rule that decides which one wins is explicit.

## Testability and maintainability

- **Testable core:** core workflows can be tested without the real file system, clock, processes or network.
- **Adapter tests:** a small set of integration tests covers the adapters with temp directories and dummy processes.
- **No spaghetti:** look for circular dependencies, god modules, unclear ownership, and features that require edits in many unrelated places.

---

# Security reviewer

Threat model: a compromised webview (XSS or a malicious npm package), malicious files or API responses, other local processes, and a compromised dependency or update. Everything shipped in the binary can be extracted.

Run the JavaScript package manager's audit command, without its fix option, and `cargo audit` and `cargo deny check` if they are installed. If they are not, say so under Coverage. Judge whether each advisory is reachable in this app instead of listing them all.

## Tauri boundary (highest priority)

- **Command inventory:** list every `#[tauri::command]`, what it can do and which windows can call it. By default, all windows can call all registered commands, unless restricted through `AppManifest::commands` in `build.rs`.
- **Validation in Rust:** every `invoke` argument is untrusted. Paths, URLs, identifiers and process arguments are validated in Rust, whatever the TypeScript types say.
- **Least-privilege capabilities:** no `"windows": ["*"]`, unused permissions or broad `fs`, `shell`, `http` or `opener` scopes. A window covered by several capabilities gets all their permissions combined.
- **Deny-by-default scopes:** custom command scopes reject input when the scope is empty.
- **Webview hardening:** strict CSP (not `null`, no unjustified `unsafe-inline` or `unsafe-eval`), `freezePrototype: true`, and a narrow asset protocol scope, disabled if unused.
- **Remote content:** navigation is limited to expected origins, and no remote origin gets IPC access without a strong reason.
- **HTML injection:** no unsanitized third-party content in `innerHTML` or its framework equivalent.

## Authentication and secrets

- **No embedded secrets:** no private API key in the source, the frontend bundle, the binary or the git history. If a provider requires a "client secret" for desktop apps, treat it as public.
- **OAuth:** system browser, Authorization Code flow with PKCE, a verified `state`, and a strict loopback or deep-link callback. Minimal scopes.
- **Token storage:** tokens are kept in the OS keychain, never in plain-text files or `localStorage`. They stay in Rust and are not sent to the webview.
- **Logout:** tokens and cached account data are removed, and tokens are revoked where the provider supports it.

## Local data and runtime

- **Untrusted responses:** API payloads and imported files are validated and size-limited before being parsed, rendered or written.
- **Path traversal:** paths are resolved and checked against an allowed directory, including symlinks and archive entries.
- **Command injection:** no shell interpretation of user or remote data, including arguments that start with `-`.
- **Sensitive caches:** sensitive data stored offline is encrypted with a key kept in the OS keychain. Do not require this for harmless data.
- **Logs:** no tokens, personal data or full payloads in logs, error messages or crash reports.

## Network, updates and supply chain

- **TLS:** HTTPS everywhere, and certificate checks are never disabled, even in debug builds.
- **Updates:** the updater's signing key is stored safely and backed up, and none of the updater's "dangerous" options are enabled.
- **Code signing:** installers are signed on Windows, and signed and notarized on macOS.
- **Dependencies:** lockfiles are committed, unmaintained or unnecessary packages are flagged, and CI does not expose secrets to untrusted code.
- **Privacy:** every external endpoint is documented, and telemetry is minimal and compliant with GDPR.

---

# UX / UI reviewer

Base your review on the running app, the Claude Design mockups and the code.

## Run the app

1. List the main user flows from the code and the mockups.
2. Launch the real app in the dedicated desktop, following the steps the main agent gave you, through the end-to-end harness, which uses the project's own build. Never open it, click or type on the user's desktop. The frontend opened alone in a browser is not a substitute, because the Rust commands do not work there.
3. Go through each flow from start to finish, and take a screenshot of every screen and important state: empty, loading, error, offline, dialogs, small and large window, and each supported theme.
4. Look at every screenshot before drawing conclusions, and compare it with the matching mockup.
5. Close the app and stop every process you started.

Rules while testing:

- **The temporary data folder that the harness makes for the run (`MC_LAUNCHER_DATA`) can be changed**, never that of the user's own launcher. Create, import, edit and delete things in it to test the flows for real, including destructive actions and error cases.
- **Everything else is off limits:** do not change files outside that folder, sign in or out with a real account (the stand-in of the harness is fine), buy anything, or publish or change anything on a third-party service. If a flow requires it, stop before that step and list it under Coverage.
- **Do not change the code to reach a state.** If you cannot trigger a state safely, review it in the code and mark it "Suspected, needs a visual check".
- **Screenshots:** keep them in a temp folder. Name those that support a finding in it, by their path there. They are not added to the project, and show no personal data or tokens.
- **If the app does not launch,** report the exact error, continue from the code and the mockups, and state clearly in Coverage that the app was not tested.

## Use the mockups

- The mockups show the intended design, not what was built. The running app is the reference for what exists.
- A difference from the mockups is a finding only if it hurts the user or breaks consistency. It may be a deliberate later decision: if you cannot tell, or if the mockups contradict each other, list it as a question for the user, not as a finding.
- A problem in the mockups themselves is worth reporting too. Say that it comes from the design.

## The design itself

The user found three flaws on 30 Dec 2026 that the mockups had and every review had passed, because it compared the app with them. So judge the mockups as well, on every screen:

- **Screens of the same kind work the same way.** Lay them side by side: the lists, the screens of one thing, the forms. A thing with parts of its own has a screen with tabs, as an instance has.
- **The same value has the same control everywhere,** such as the slider for the memory.
- **Nothing is crammed** beside something else while the window has room, and no list keeps an empty strip.
- **Each main task goes from beginning to end without a jump.** Write the tasks down as a player says them ("a new instance with my preset"), do each one, and note every place where the player has to go elsewhere first and find the way back alone.

## Feedback and states

- **All states covered:** every screen that loads data handles loading, empty, error, offline and partial states.
- **Responsive interface:** actions give immediate feedback, and long operations show progress, can be cancelled and never freeze the window.
- **Useful errors:** messages say what happened and what to do next, in plain words. No raw errors, and no silent failures.
- **Truthful status:** the UI never shows something as saved or synced before it is, and it shows when data is stale.

## Flows and safety

- **Simple main flows:** frequent tasks take few steps, with sensible defaults.
- **Protection from mistakes:** destructive actions can be undone, or ask for confirmation when they cannot.
- **No lost work:** input survives errors, navigation and closing the window.
- **First run:** a new user understands what to do, and sign-in and permission requests explain why they are needed.

## Consistency

- **Faithful to the design:** layout, hierarchy, components and states follow the mockups, apart from deliberate changes.
- **Shared components and tokens:** colors, spacing, type and components come from one place, without one-off variants.
- **Consistent wording:** the same thing has the same name everywhere, and buttons say what they do.
- **Clear hierarchy:** each screen has an obvious main action and no clutter.

## Accessibility

- **Keyboard:** everything can be reached and used with the keyboard, with a visible focus and a logical order.
- **Semantics:** native elements are used where possible, controls have accessible names, and dialogs manage focus.
- **Legibility:** contrast meets WCAG AA, information does not rely on color alone, and reduced motion is respected.

## Desktop conventions

- **Platform fit:** shortcuts, menus, window controls and file dialogs follow the conventions of each supported OS.
- **Window behavior:** layouts work at small and large sizes and with display scaling, and window size and position are remembered.
- **Theme:** light and dark modes work if they are supported.
