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
  isMinimized(): Promise<boolean>;
  /** Whether the visible window of another program on the same desktop is maximised. */
  isMaximized(process: number): Promise<boolean>;
  minimize(): void;
  /** Starts the program a second time, on the same desktop, and gives its exit code when it ends. */
  startAgain(): Promise<number>;
  /** Asks the window to close, as its close button does. */
  close(): void;
  /** Ends the program and all it started, and waits for that. */
  end(): Promise<void>;
}

interface Question {
  word: string;
  resolve: (answer: string) => void;
  reject: (error: Error) => void;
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
  const questions: Question[] = [];
  let failure = "";
  let gone = false;

  const noAnswer = (word: string) =>
    program.error ?? new Error(`The helper of the app has ended and cannot answer "${word}"`);
  const tell = (word: string) => void helper.stdin.write(`${word}\n`);
  const ask = (word: string, about = "") =>
    new Promise<string>((resolve, reject) => {
      if (gone) return reject(noAnswer(word));
      questions.push({ word, resolve, reject });
      tell(word + about);
    });

  const program: HiddenProgram = {
    pid: null,
    helperPid: helper.pid,
    exitCode: null,
    error: null,
    title: () => ask("title"),
    isMinimized: async () => (await ask("state")) === "minimized",
    isMaximized: async (process) => (await ask("maximized", ` ${process}`)) === "yes",
    minimize: () => tell("minimize"),
    startAgain: async () => Number(await ask("again")),
    close: () => tell("close"),
    end: async () => {
      helper.stdin.end();
      await ended;
    },
  };

  createInterface({ input: helper.stdout }).on("line", (line) => {
    const [, word, rest = ""] = /^(\w+) ?(.*)$/.exec(line) ?? [];
    if (word === "started") program.pid = Number(rest);
    if (word === "exit") program.exitCode = Number(rest);
    const question = questions.findIndex((question) => question.word === word);
    if (question >= 0) questions.splice(question, 1)[0]?.resolve(rest);
  });
  helper.stderr.on("data", (text: Buffer) => (failure += text.toString()));
  helper.stdin.on("error", () => undefined); // The helper has gone; its end is noticed below.
  helper.on("error", (error) => (program.error = error));
  helper.on("close", (code) => {
    gone = true;
    if (code !== 0) program.error ??= new Error(`${executable} did not run: ${failure.trim()}`);
    for (const { word, reject } of questions.splice(0)) reject(noAnswer(word));
  });
  return program;
}
