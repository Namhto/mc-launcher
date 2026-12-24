import { type ChildProcess, execFile, spawn } from "node:child_process";
import { mkdtemp, readFile, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { promisify } from "node:util";
import { type Browser, chromium, type Page } from "playwright-core";

const run = promisify(execFile);
/** For the whole start: the process, its web view and the first load of the page. */
const START_TIMEOUT = 45_000;
const CLOSE_TIMEOUT = 10_000;
/** How long the page is watched after the last step of a scenario, for errors that come late. */
const SETTLE_TIME = 1_000;

/** What `endApps` cleans up. Filled as soon as there is something to clean up. */
const cleanups: (() => Promise<void>)[] = [];

/** A running app and its page. It is ended after the scenario, whatever happens in between. */
export interface App {
  page: Page;
  /** Where the web view listens for a debugger. */
  debuggingAddress: string;
  /** The title of the visible window, or an empty string when there is none. */
  windowTitle(): Promise<string>;
  /**
   * Ends a scenario: waits a moment for late errors, expects none since the start of the app, then
   * closes the window as a player does and expects the app to end without an error code.
   */
  finish(): Promise<void>;
}

/**
 * Starts the app with a web view profile of its own and connects to its page. WebView2 opens a
 * debugging port when this environment variable asks for one, in any build, so the scenarios can
 * run against the very executable a player gets.
 */
export async function startApp(executable: string): Promise<App> {
  const deadline = Date.now() + START_TIMEOUT;
  const folder = await mkdtemp(path.join(tmpdir(), "mc-launcher-e2e-"));
  // The web view's own processes let go of the folder a moment after the app has ended.
  cleanups.push(() => rm(folder, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 }));

  const child = spawn(executable, [], {
    env: {
      ...process.env,
      WEBVIEW2_USER_DATA_FOLDER: folder,
      // Port 0 lets the system pick a free one. The web view writes it to a file in its profile.
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: "--remote-debugging-port=0",
    },
    stdio: "ignore",
  });
  cleanups.push(() => endProcess(child));
  let startError: Error | undefined;
  child.once("error", (error) => (startError = error));
  const stillRunning = () => {
    if (startError) throw startError;
    if (child.exitCode !== null) throw new Error(`The app ended with code ${child.exitCode}`);
  };

  const port = await waitFor("the debugging port of the web view", deadline, stillRunning, () =>
    readPort(path.join(folder, "EBWebView", "DevToolsActivePort")),
  );
  const debuggingAddress = `http://127.0.0.1:${port}`;
  const page = await connect(debuggingAddress, deadline, stillRunning);

  return {
    page,
    debuggingAddress,
    windowTitle: () => readWindowTitle(child),
    finish: async () => {
      await sleep(SETTLE_TIME);
      const problems = await problemsOf(page);
      if (problems.length > 0) throw new Error(`The page has problems:\n${problems.join("\n")}`);
      await closeWindow(child);
    },
  };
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
  return [
    ...errors.map((error) => `script error: ${error.message}`),
    ...messages
      .filter((message) => message.type() === "error")
      .map((message) => `console error: ${message.text()}`),
  ];
}

/** Ends what the scenario started, last first. One cleanup that fails does not stop the others. */
export async function endApps() {
  const failures: unknown[] = [];
  for (let next = cleanups.pop(); next; next = cleanups.pop()) {
    await next().catch((error: unknown) => failures.push(error));
  }
  if (failures.length > 0) throw new AggregateError(failures, "The app was not cleaned up");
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

async function readWindowTitle(child: ChildProcess) {
  const script = `(Get-Process -Id ${child.pid}).MainWindowTitle`;
  const { stdout } = await run("powershell.exe", ["-NoProfile", "-Command", script]);
  return stdout.trim();
}

/** Asks the window to close, as its close button does, and waits for the app to end. */
async function closeWindow(child: ChildProcess) {
  await run("taskkill", ["/PID", String(child.pid)]);
  if (!(await ended(child))) throw new Error("The app still runs after its window was closed");
  if (child.exitCode !== 0) throw new Error(`The app ended with code ${child.exitCode}`);
}

async function endProcess(child: ChildProcess) {
  if (child.pid === undefined || child.exitCode !== null) return;
  await run("taskkill", ["/PID", String(child.pid), "/T", "/F"]).catch(() => undefined);
  await ended(child);
}

async function ended(child: ChildProcess) {
  const end = Date.now() + CLOSE_TIMEOUT;
  while (child.exitCode === null && child.signalCode === null && Date.now() < end) await sleep(50);
  return child.exitCode !== null || child.signalCode !== null;
}
