import { execFile } from "node:child_process";
import { mkdir, mkdtemp, readdir, readFile, rename, rm, stat, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { promisify } from "node:util";
import { type Browser, chromium, type Locator, type Page } from "playwright-core";
import { expect, inject } from "vitest";
import { type HiddenProgram, startHidden } from "./desktop";

/** For the whole start: the process, its web view and the first load of the page. */
const START_TIMEOUT = 45_000;
const CLOSE_TIMEOUT = 10_000;
/** How long the page is watched after the last step of a scenario, for errors that come late. */
const SETTLE_TIME = 1_000;
/** Playwright keeps the latest 200 errors and console messages of a page, and drops 20 at a time. */
const KEPT_MESSAGES = 180;

const FOLDER_PREFIX = "mc-launcher-e2e-";
const DAY = 24 * 60 * 60 * 1000;

/** The pages of the scenario that is going on. */
const pages: Page[] = [];

/** What `endApps` cleans up. Filled as soon as there is something to clean up. */
const cleanups: (() => Promise<void>)[] = [];

/** A running app and its page. It is ended after the scenario, whatever happens in between. */
export interface App {
  /** The process id of the app. */
  pid: number | null;
  /** The process that keeps the app on its own desktop, see desktop.ts. */
  helperPid: number | undefined;
  page: Page;
  /** Where the web view listens for a debugger. */
  debuggingAddress: string;
  /** The data folder of this app alone. */
  dataFolder: string;
  /** The file with the addresses that a test build would have opened in the browser, one per line. */
  browserFile: string;
  /**
   * Presses a button that opens a page or a folder outside of the launcher, and expects its address in that file. A
   * release would open it in front of the user, so nothing is pressed in one.
   */
  opensOutside(button: Locator, address: string): Promise<void>;
  /** The folder that gets what this app deletes, in place of the recycle bin of whoever runs the tests. */
  recycleBin: string;
  /** What the player chooses in the dialog of Windows that asks for files, which a test build does not open. */
  chooses(...files: string[]): Promise<void>;
  /** Drags files over the window, lets go of them there, or takes them away again. */
  drags(how: "over" | "dropped" | "gone", ...files: string[]): Promise<void>;
  /** What the entries of this app are called in the credential store of Windows. */
  credentials: string;
  /** The title of the visible window, or an empty string when there is none. */
  windowTitle(): Promise<string>;
  isMinimized(): Promise<boolean>;
  /** Whether the window of a game with this process is maximised. */
  isMaximized(process: number): Promise<boolean>;
  minimize(): void;
  /** Starts the app a second time, as a double click would, and gives its exit code when it ends. */
  startAgain(): Promise<number>;
  /** Presses the button that closes the window. The launcher may ask first. */
  askToClose(): void;
  /** Waits until the app has ended, and expects no error code. */
  ended(): Promise<void>;
  /**
   * Ends a scenario: waits a moment for late errors, expects none since the start of the app, then
   * closes the window as a player does and expects the app to end without an error code.
   */
  finish(): Promise<void>;
}

/**
 * Starts the app with a web view profile and, unless one is given, a data folder of its own. It runs
 * on a separate desktop, where it cannot take the user's focus. WebView2 opens a debugging port when
 * this environment variable asks for one, in any build, so the scenarios can run against the very
 * executable a player gets. A test build writes the addresses for the browser into a file, so no
 * scenario ever opens one in front of the user, and `more` can switch on other things in it.
 */
export async function startApp(
  executable: string,
  givenDataFolder?: string,
  more: Record<string, string> = {},
): Promise<App> {
  if (givenDataFolder) onlyOurs(path.basename(path.dirname(givenDataFolder)));
  const deadline = Date.now() + START_TIMEOUT;
  const folder = await mkdtemp(path.join(tmpdir(), FOLDER_PREFIX));
  // The web view's own processes let go of the folder a moment after the app has ended.
  cleanups.push(() => rm(folder, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 }));

  const dataFolder = givenDataFolder ?? path.join(folder, "data");
  const browserFile = path.join(folder, "browser.txt");
  // Of the folder, so that a restart on the same one finds what was kept.
  const credentials = path.basename(path.dirname(dataFolder));
  cleanups.push(() => removeCredentials(credentials));
  const recycleBin = path.join(folder, "recycle-bin");
  await mkdir(recycleBin);
  const givenFiles = path.join(folder, "files");
  await mkdir(givenFiles);
  const program = startHidden(executable, {
    ...process.env,
    ...more,
    MC_LAUNCHER_TEST_BROWSER: browserFile,
    MC_LAUNCHER_TEST_CREDENTIALS: credentials,
    MC_LAUNCHER_TEST_RECYCLE_BIN: recycleBin,
    MC_LAUNCHER_TEST_FILES: givenFiles,
    MC_LAUNCHER_DATA: dataFolder,
    WEBVIEW2_USER_DATA_FOLDER: folder,
    // Port 0 lets the system pick a free one. The web view writes it to a file in its profile.
    // The graphics card is left to the programs of whoever works on this computer meanwhile: many web views that
    // come and go on a hidden desktop can bring its driver down.
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: "--remote-debugging-port=0 --disable-gpu",
  });
  cleanups.push(() => program.end());
  const stillRunning = () => {
    if (program.error) throw program.error;
    if (program.exitCode !== null) throw new Error(`The app ended with code ${program.exitCode}`);
  };

  const port = await waitFor("the debugging port of the web view", deadline, stillRunning, () =>
    readPort(path.join(folder, "EBWebView", "DevToolsActivePort")),
  );
  const debuggingAddress = `http://127.0.0.1:${port}`;
  const page = await connect(debuggingAddress, deadline, stillRunning);

  return {
    pid: program.pid,
    helperPid: program.helperPid,
    page,
    debuggingAddress,
    dataFolder,
    browserFile,
    opensOutside: async (button, address) => {
      await button.waitFor();
      if (!inject("testBuild")) return;
      await button.click();
      await expect.poll(() => readFile(browserFile, "utf8").catch(() => "")).toContain(address);
    },
    recycleBin,
    chooses: (...files) => writeFile(path.join(givenFiles, "chosen.txt"), files.join("\n")),
    drags: async (how, ...files) => {
      // By a rename, so that the app never reads the half of it.
      const drag = path.join(givenFiles, "drag.txt");
      await writeFile(`${drag}.new`, [how, ...files].join("\n"));
      await rename(`${drag}.new`, drag);
      await expect.poll(() => stat(drag).then(() => "waits", () => "done")).toBe("done");
    },
    credentials,
    windowTitle: () => program.title(),
    isMinimized: () => program.isMinimized(),
    isMaximized: (process) => program.isMaximized(process),
    minimize: () => program.minimize(),
    startAgain: () => program.startAgain(),
    askToClose: () => program.close(),
    ended: () => hasEnded(program),
    finish: async () => {
      await sleep(SETTLE_TIME);
      const problems = await problemsOf(page);
      if (problems.length > 0) throw new Error(`The page has problems:\n${problems.join("\n")}`);
      program.close();
      await hasEnded(program);
    },
  };
}

/** Whether Windows Credential Manager has an entry of this app for the account, as Windows itself says. */
export async function hasCredential(app: App, account: string) {
  const target = `${account}.${app.credentials}`;
  // The words around the name are in the language of Windows. The name comes once in the title of the
  // answer, and once more for an entry.
  const { stdout } = await promisify(execFile)("cmdkey", [`/list:${target}`]);
  return stdout.split(target).length > 2;
}

/**
 * Whoever runs the tests has entries of their own in the credential store, for example for "git.example.live".
 * So the entries of a scenario have a name that nothing else ends with.
 */
function onlyOurs(name: string) {
  if (!name.startsWith(FOLDER_PREFIX)) throw new Error(`The data folder has to be in a folder "${FOLDER_PREFIX}...", not in "${name}"`);
}

/** Takes the entries away that a scenario has left. */
export async function removeCredentials(name: string) {
  onlyOurs(name);
  const { stdout } = await promisify(execFile)("cmdkey", ["/list"]);
  const accounts = new Set(stdout.split("target=").map((entry) => entry.split(/\s/)[0]!));
  for (const target of accounts) {
    if (target.endsWith(`.${name}`)) await promisify(execFile)("cmdkey", [`/delete:${target}`]);
  }
}

/** Attaches to the web view and gives the page of the app once it has loaded. */
export async function connect(
  debuggingAddress: string,
  deadline = Date.now() + START_TIMEOUT,
  stillPossible: () => void = () => undefined,
) {
  const browser: Browser = await chromium.connectOverCDP(debuggingAddress);
  cleanups.push(() => browser.close());
  const page = await waitFor("the page of the app", deadline, stillPossible, () =>
    Promise.resolve(
      browser
        .contexts()[0]
        ?.pages()
        .find((page) => page.url() !== "about:blank"),
    ),
  );
  pages.push(page);
  await page.waitForLoadState("load", { timeout: Math.max(1, deadline - Date.now()) });
  return page;
}

/**
 * Every script error and every error on the console of the page: a policy violation and a file that
 * did not load are both reported there. The web view keeps them and hands them to whoever attaches,
 * so what went wrong before the harness was there is in the list too.
 */
export async function problemsOf(page: Page) {
  const errors = await page.pageErrors({ filter: "all" });
  const messages = await page.consoleMessages({ filter: "all" });
  const full = Math.max(errors.length, messages.length) >= KEPT_MESSAGES;
  return [
    ...(full ? [`${KEPT_MESSAGES} messages or more, so early ones may be lost`] : []),
    ...errors.map((error) => `script error: ${error.message}`),
    ...messages
      .filter((message) => message.type() === "error")
      .map((message) => `console error: ${message.text()} (${message.location().url || "no address"})`),
  ];
}

/**
 * What a failed scenario needs to be understood: where each page was, and whether it was being drawn. A
 * page that gets no frames keeps Playwright waiting although all is there.
 */
export async function stateOfPages() {
  const looks = pages.map(async (page) => {
    const look = page.evaluate(async () => {
      const frame = new Promise((drawn) => requestAnimationFrame(() => drawn("drawn")));
      const late = new Promise((done) => setTimeout(() => done("not drawn within a second"), 1_000));
      return `${window.location.hash || "the first screen"}, ${document.visibilityState}, ${String(await Promise.race([frame, late]))}`;
    });
    const silent = sleep(5_000).then(() => "no answer");
    return Promise.race([look, silent]).catch(() => "gone");
  });
  return (await Promise.all(looks)).join("; ") || "no page";
}

/** Ends what the scenario started, last first. One cleanup that fails does not stop the others. */
export async function endApps() {
  const failures: unknown[] = [];
  pages.length = 0;
  for (let next = cleanups.pop(); next; next = cleanups.pop()) {
    await next().catch((error: unknown) => failures.push(error));
  }
  if (failures.length > 0) throw new AggregateError(failures, "The app was not cleaned up");
}

/**
 * Removes the folders of runs that were killed and so could not clean up, and what these runs left in
 * the credential store. Folders younger than a day may belong to a run that is still going on.
 */
export async function removeOldFolders(where = tmpdir(), now = Date.now()) {
  for (const name of await readdir(where)) {
    if (!name.startsWith(FOLDER_PREFIX)) continue;
    const folder = path.join(where, name);
    try {
      const { mtimeMs } = await stat(folder);
      if (now - mtimeMs > DAY) {
        await removeCredentials(name);
        await rm(folder, { recursive: true, force: true });
      }
    } catch {
      // In use, or another run was faster. The next run tries again.
    }
  }
}

async function readPort(file: string) {
  const text = await readFile(file, "utf8").catch(() => "");
  return /^(\d+)\n/.exec(text)?.[1];
}

async function waitFor<T>(
  what: string,
  deadline: number,
  stillPossible: () => void,
  look: () => Promise<T | undefined>,
): Promise<T> {
  while (Date.now() < deadline) {
    stillPossible();
    const found = await look();
    if (found !== undefined) return found;
    await sleep(100);
  }
  throw new Error(`The app has started, but ${what} did not appear in time`);
}

/** Waits for the app to end by itself, after its window was asked to close. */
async function hasEnded(program: HiddenProgram) {
  const end = Date.now() + CLOSE_TIMEOUT;
  while (program.exitCode === null && Date.now() < end) await sleep(50);
  if (program.exitCode === null) throw new Error("The app still runs after its window was closed");
  if (program.exitCode !== 0) throw new Error(`The app ended with code ${program.exitCode}`);
}
