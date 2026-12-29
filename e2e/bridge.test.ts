import { readFile } from "node:fs/promises";
import path from "node:path";
import { expect, inject, test } from "vitest";
import { problemsOf, startApp } from "./app";

/** What Tauri puts into the page, as far as this test uses it. */
interface Tauri {
  invoke(command: string, args?: unknown): Promise<unknown>;
  transformCallback(callback: (event: { payload: unknown }) => void): number;
}
type TauriWindow = Window & { __TAURI_INTERNALS__: Tauri; received: unknown[] };

test("the page gets answers, errors and events from the core, and nothing it may not have", async () => {
  const app = await startApp(inject("executable"));

  const answers = await app.page.evaluate(async () => {
    const page = window as unknown as TauriWindow;
    const tauri = page.__TAURI_INTERNALS__;
    const outcome = (command: string, args?: unknown) =>
      tauri.invoke(command, args).then(
        (data) => ({ data }),
        (error: unknown) => ({ error }),
      );
    page.received = [];
    const handler = tauri.transformCallback(({ payload }) => page.received.push(payload));
    const target = { kind: "Any" };
    await tauri.invoke("plugin:event|listen", { event: "core-event", target, handler });
    return {
      info: await outcome("app_info"),
      empty: await outcome("report_problem", { text: "" }),
      diagnostics: await outcome("diagnostics"),
      tasks: await outcome("tasks"),
      cancel: await outcome("cancel_task", { task: 1 }),
      retry: await outcome("retry_task", { task: 1 }),
      dismiss: await outcome("dismiss_task", { task: 1 }),
      clear: await outcome("clear_finished_tasks"),
      emit: await outcome("plugin:event|emit", { event: "core-event", payload: null }),
      close: await outcome("plugin:window|close", { label: "main" }),
    };
  });

  // Only an executable that players get has a day on which it was built.
  const released = inject("testBuild") ? null : (expect.stringMatching(/^\d{4}-\d{2}-\d{2}$/) as string);
  expect(answers.info).toEqual({
    data: { name: "MC Launcher", released, version: expect.stringMatching(/^\d+\.\d+\.\d+$/) as string },
  });
  expect(answers.empty).toEqual({
    error: { code: "invalidInput", message: "There is nothing to report." },
  });
  expect(answers.diagnostics).toEqual({
    data: expect.stringMatching(/^MC Launcher .+\nWindows .+\nJava: .+\n\n(.|\n)*There is nothing to report\./) as string,
  });
  // The launcher has no task yet, and the page may ask for each thing the task tray does.
  expect(answers.tasks).toEqual({ data: [] });
  for (const answer of [answers.cancel, answers.retry, answers.dismiss, answers.clear]) {
    expect(answer).toEqual({ data: null });
  }
  expect(answers.emit).toEqual({ error: expect.stringContaining("not allowed") as string });
  expect(answers.close).toEqual({ error: expect.stringContaining("not allowed") as string });

  expect(await problemsOf(app.page)).toEqual([]);

  // The second line of defence behind the content security policy: a script cannot change what all objects have.
  expect(await app.page.evaluate(() => Object.isFrozen(Object.prototype))).toBe(true);

  // An error in the page goes to the core by itself and into the log, of which nothing comes back.
  await app.page.evaluate(() => {
    setTimeout(() => {
      throw new Error("planted");
    });
  });
  const log = () => readFile(path.join(app.dataFolder, "logs", "launcher.log"), "utf8");
  await expect.poll(log).toMatch(/ report_problem: (.|\n)* UI: Error: planted/);
  expect(await app.page.evaluate(() => (window as unknown as TauriWindow).received)).toEqual([]);
});
