import { type ChildProcess, execFile, spawn } from "node:child_process";
import { mkdtemp, readFile, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { promisify } from "node:util";
import { type Browser, chromium, type Page } from "playwright-core";

const run = promisify(execFile);
const START_TIMEOUT = 30_000;
const CLOSE_TIMEOUT = 10_000;

/** A running app, its page, and everything the web view reported as an error. */
export interface App {
  page: Page;
  /** Script errors, console errors (a policy violation is one) and failed requests. */
  problems: string[];
  /** The title of the visible window, or an empty string when there is none. */
  windowTitle(): Promise<string>;
  /** Closes the window as a player does and gives the exit code of the app. */
  close(): Promise<number | null>;
  /** Ends the app if it still runs and removes its temporary folder. */
  dispose(): Promise<void>;
}

/**
 * Starts the app with a web view profile of its own and connects to its page. WebView2 opens a
 * debugging port when this environment variable asks for one, in any build, so the scenarios can
 * run against the very executable a player gets.
 */
export async function startApp(executable: string): Promise<App> {
  const folder = await mkdtemp(path.join(tmpdir(), "mc-launcher-e2e-"));
  const child = spawn(executable, [], {
    env: {
      ...process.env,
      WEBVIEW2_USER_DATA_FOLDER: folder,
      // Port 0 lets the system pick a free one. The web view writes it to a file in its profile.
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: "--remote-debugging-port=0",
    },
    stdio: "ignore",
  });
  let startError: Error | undefined;
  child.once("error", (error) => (startError = error));

  let browser: Browser | undefined;
  const dispose = async () => {
    await browser?.close();
    await endProcess(child);
    // The web view's own processes let go of the folder a moment after the app has ended.
    await rm(folder, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
  };

  try {
    const stillRunning = () => {
      if (startError) throw startError;
      if (child.exitCode !== null) throw new Error(`The app ended with code ${child.exitCode}`);
    };
    const port = await waitFor("the debugging port of the web view", stillRunning, () =>
      readPort(path.join(folder, "EBWebView", "DevToolsActivePort")),
    );
    browser = await chromium.connectOverCDP(`http://127.0.0.1:${port}`);
    const context = browser.contexts()[0];
    const page = await waitFor("the page of the app", stillRunning, () =>
      Promise.resolve(context?.pages().find((page) => page.url() !== "about:blank")),
    );

    // The page may have loaded before the listeners were there, so it is loaded once more, after the
    // first load is over: two at once cancel each other.
    await page.waitForLoadState("load");
    const problems = collectProblems(page);
    await page.reload({ waitUntil: "load" });

    return {
      page,
      problems,
      windowTitle: () => readWindowTitle(child),
      close: () => closeWindow(child),
      dispose,
    };
  } catch (error) {
    await dispose();
    throw error;
  }
}

function collectProblems(page: Page) {
  const problems: string[] = [];
  page.on("pageerror", (error) => problems.push(`script error: ${error.message}`));
  page.on("console", (message) => {
    if (message.type() === "error") problems.push(`console error: ${message.text()}`);
  });
  page.on("requestfailed", (request) => problems.push(`failed request: ${request.url()}`));
  return problems;
}

async function readPort(file: string) {
  const text = await readFile(file, "utf8").catch(() => "");
  return /^(\d+)\n/.exec(text)?.[1];
}

async function waitFor<T>(
  what: string,
  stillPossible: () => void,
  look: () => Promise<T | undefined>,
): Promise<T> {
  const end = Date.now() + START_TIMEOUT;
  while (Date.now() < end) {
    stillPossible();
    const found = await look();
    if (found !== undefined) return found;
    await sleep(100);
  }
  throw new Error(`Waited ${START_TIMEOUT / 1000} seconds for ${what}`);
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
  return child.exitCode;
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
