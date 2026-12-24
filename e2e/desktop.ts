import { spawn } from "node:child_process";
import { once } from "node:events";
import path from "node:path";
import { createInterface } from "node:readline";

/** A program that runs on a Windows desktop of its own, see desktop.ps1. */
export interface HiddenProgram {
  /** Null until the program has started. */
  pid: number | null;
  /** The process that holds the desktop. Windows ends the program when it goes. */
  helperPid: number | undefined;
  /** Null while the program runs. */
  exitCode: number | null;
  /** Why the program could not be started, or how its helper failed. */
  error: Error | null;
  /** The title of the visible window, or an empty string when there is none. */
  title(): Promise<string>;
  /** Asks the window to close, as its close button does. */
  close(): void;
  /** Ends the program and all it started, and waits for that. */
  end(): Promise<void>;
}

/**
 * Starts a program where its windows cannot take the user's focus or be seen. The program itself
 * needs no switch for that. It is ended when this process ends, however that happens.
 */
export function startHidden(executable: string, env: NodeJS.ProcessEnv): HiddenProgram {
  const script = path.join(import.meta.dirname, "desktop.ps1");
  const options = ["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass"];
  const helper = spawn("powershell.exe", [...options, "-File", script, executable], {
    env,
    stdio: ["pipe", "pipe", "pipe"],
    windowsHide: true,
  });
  const ended = once(helper, "close").catch(() => undefined);
  const titles: ((title: string) => void)[] = [];
  let failure = "";

  const program: HiddenProgram = {
    pid: null,
    helperPid: helper.pid,
    exitCode: null,
    error: null,
    title: () =>
      new Promise((resolve) => {
        titles.push(resolve);
        helper.stdin.write("title\n");
      }),
    close: () => void helper.stdin.write("close\n"),
    end: async () => {
      helper.stdin.end();
      await ended;
    },
  };

  createInterface({ input: helper.stdout }).on("line", (line) => {
    const [, word, rest = ""] = /^(\w+) ?(.*)$/.exec(line) ?? [];
    if (word === "started") program.pid = Number(rest);
    if (word === "title") titles.shift()?.(rest);
    if (word === "exit") program.exitCode = Number(rest);
  });
  helper.stderr.on("data", (text: Buffer) => (failure += text.toString()));
  helper.stdin.on("error", () => undefined); // The helper has gone; its end is noticed below.
  helper.on("error", (error) => (program.error = error));
  helper.on("close", (code) => {
    if (code !== 0) program.error ??= new Error(`${executable} did not run: ${failure.trim()}`);
    for (const resolve of titles.splice(0)) resolve("");
  });
  return program;
}
