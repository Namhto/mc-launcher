import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { beforeEach, expect, test } from "vitest";
import type { CoreError, CoreEvent, Task } from "../core/bindings";
import { clock } from "./format";
import { openTray as showTray } from "./going";
import { TaskTray } from "./TaskTray";

const MB = 1024 * 1024;

const game: Task = {
  id: 1,
  title: "Snapshot testing: getting the game",
  instance: null,
  state: { type: "running" },
  stage: "Downloading game files, step 2 of 4",
  percent: 62,
  doneBytes: 148 * MB,
  totalBytes: 239 * MB,
  ended: null,
  ending: null,
};
const mods: Task = {
  id: 2,
  title: "Fabric Performance: updating 3 mods",
  instance: null,
  state: { type: "running" },
  stage: "Sodium done. Now Iris Shaders",
  percent: 48,
  doneBytes: null,
  totalBytes: null,
  ended: null,
  ending: null,
};
const jade: Task = {
  id: 3,
  title: "Survival with friends: update of Jade",
  instance: null,
  state: {
    type: "failed",
    error: {
      code: "network",
      message: "Modrinth has a problem. Try again later.",
    },
  },
  stage: "Downloading",
  percent: 10,
  doneBytes: null,
  totalBytes: null,
  ended: 1_798_208_400,
  ending: 3,
};
const backup: Task = {
  id: 4,
  title: "Long-term survival: backup of Oakridge",
  instance: null,
  state: { type: "finished" },
  stage: "1.4 GB, kept in the instance",
  percent: 100,
  doneBytes: null,
  totalBytes: null,
  ended: 1_798_207_920,
  ending: 2,
};
const preset: Task = {
  id: 5,
  title: "Classic 1.20.1: preset applied",
  instance: null,
  state: { type: "cancelled" },
  stage: "",
  percent: null,
  doneBytes: null,
  totalBytes: null,
  ended: 1_798_206_480,
  ending: 1,
};

/** What the core answers to Retry in place of trying again. */
let refusal: CoreError | undefined;
beforeEach(() => {
  refusal = undefined;
});

/** Stands in for the core: it has these tasks, and notes what the tray asks of it. */
function core(tasks: Task[] | Promise<Task[]>) {
  const asked: [string, unknown][] = [];
  mockIPC(
    (command, args) => {
      if (command === "tasks") return tasks;
      asked.push([command, args]);
      // Tauri fails with the plain answer, not with an `Error`.
      // eslint-disable-next-line @typescript-eslint/only-throw-error
      if (command === "retry_task" && refusal) throw refusal;
      return command === "retry_task" ? null : undefined;
    },
    { shouldMockEvents: true },
  );
  return asked;
}

const send = (event: CoreEvent) => act(() => emit("core-event", event));

/** Draws the tray button of a core with these tasks and waits until it is there. */
async function trayButton(tasks: Task[]) {
  const asked = core(tasks);
  render(<TaskTray />);
  const button = await screen.findByRole("button", { expanded: false });
  return { asked, button };
}

/** The same, with the tray opened. */
async function openTray(tasks: Task[]) {
  const { asked, button } = await trayButton(tasks);
  fireEvent.click(button);
  return { asked, button, tray: screen.getByRole("region", { name: "Tasks" }) };
}

/** What the button says, without the number that only the collapsed sidebar shows. */
const wordsOf = (button: HTMLElement) => button.querySelector(".task-tray-counts")!.textContent.trim();

const rowOf = (title: string) => screen.getByText(title).closest("li")!;

/** The titles of the rows, from the top of the tray to its bottom. */
const titles = () =>
  screen.getAllByRole("listitem").map((row) => row.querySelector(".task-title")?.textContent);

test("the collapsed sidebar has the number of running tasks, and a mark when one failed", async () => {
  const cases: [Task[], string, boolean][] = [
    [[game, mods], "2", false],
    [[game, jade], "1", true],
    [[jade], "", true],
    [[backup], "", false],
  ];
  for (const [tasks, number, isMarked] of cases) {
    const { button } = await trayButton(tasks);
    const sign = button.querySelector(".task-tray-sign")!;
    // The words say it already.
    expect(sign.getAttribute("aria-hidden")).toBe("true");
    // Without a running task it is a drawing.
    expect([sign.textContent, sign.querySelector("svg") === null]).toEqual([number, number !== ""]);
    expect(button.querySelector(".needs-mark") !== null).toBe(isMarked);
    cleanup();
  }
});

test("nothing is drawn while the launcher has no task", async () => {
  let asked = false;
  mockIPC(
    (command) => {
      asked ||= command === "tasks";
      return [];
    },
    { shouldMockEvents: true },
  );

  const { container } = render(<TaskTray />);
  await expect.poll(() => asked).toBe(true);

  expect(container.childElementCount).toBe(0);
});

test("the button says how many tasks run, how many failed, and how far the running ones are", async () => {
  const { button } = await trayButton([game, mods, jade, backup]);

  expect(wordsOf(button)).toBe("2 tasks running 1 failed");
  const bar = within(button).getByRole("progressbar", {
    name: "All running tasks",
  });
  expect(bar.getAttribute("aria-valuenow")).toBe("55");
  expect(button.getAttribute("aria-controls")).toBe("task-tray");
  expect(screen.queryByRole("region", { name: "Tasks" })).toBeNull();
});

test("the button counts one task in the singular and has no bar when nothing runs", async () => {
  const { button } = await trayButton([game]);
  expect(wordsOf(button)).toBe("1 task running");

  await send({
    type: "task",
    data: { ...game, state: { type: "finished" }, ended: 1 },
  });

  expect(wordsOf(button)).toBe("Tasks");
  expect(within(button).queryByRole("progressbar")).toBeNull();
});

test("the tray lists what runs, what needs the player and what has finished", async () => {
  const { tray, button } = await openTray([game, mods, jade, backup, preset]);

  expect(button.getAttribute("aria-expanded")).toBe("true");
  expect(tray.id).toBe("task-tray");
  const groups = within(tray).getAllByRole("heading", { level: 2 });
  expect(groups.map((group) => group.textContent)).toEqual(["Running", "Needs you", "Finished"]);
  expect(titles()).toEqual([game.title, mods.title, jade.title, backup.title, preset.title]);

  // A running task: how far it is, what it is doing, a bar and Cancel.
  const running = within(rowOf(game.title));
  running.getByText("62% · 148 of 239 MB");
  running.getByText("Downloading game files, step 2 of 4");
  const bar = running.getByRole("progressbar", { name: game.title });
  expect(bar.getAttribute("aria-valuenow")).toBe("62");
  running.getByRole("button", { name: `Cancel ${game.title}` });
  within(rowOf(mods.title)).getByText("48%");

  // A failed one: when it stopped, what failed, Retry and Dismiss.
  const failed = within(rowOf(jade.title));
  failed.getByText(`Stopped at ${clock(1_798_208_400)}`);
  failed.getByText("Modrinth has a problem. Try again later.");
  expect(failed.getAllByRole("button").map((each) => each.textContent)).toEqual([
    "Retry",
    "Dismiss",
  ]);
  expect(failed.queryByRole("progressbar")).toBeNull();
  // Retry is the filled button of the row.
  const filled = failed.getAllByRole("button").filter((each) => each.matches(".button-primary"));
  expect(filled.map((each) => each.textContent)).toEqual(["Retry"]);

  // A finished one: when, and what came of it. A cancelled one says so.
  const finished = within(rowOf(backup.title));
  finished.getByText(clock(1_798_207_920));
  finished.getByText("1.4 GB, kept in the instance");
  expect(finished.queryByRole("button")).toBeNull();
  within(rowOf(preset.title)).getByText("Cancelled by you. No half file was left behind.");

  within(tray).getByText("Finished tasks are cleared when MC Launcher closes.");
});

test("a retry that cannot begin says why", async () => {
  const { tray } = await openTray([jade]);
  refusal = { code: "network", message: "MC Launcher cannot use the network." };

  fireEvent.click(within(tray).getByRole("button", { name: `Retry ${jade.title}` }));

  expect((await within(rowOf(jade.title)).findByRole("alert")).textContent).toBe(refusal.message);
  // Once it runs again, the reason is over.
  await send({ type: "task", data: { ...jade, state: { type: "running" } } });
  expect(within(rowOf(jade.title)).queryByRole("alert")).toBeNull();
});

test("a group without tasks is left out, and so is the line about finished tasks", async () => {
  const { tray } = await openTray([game]);

  const groups = within(tray).getAllByRole("heading", { level: 2 });
  expect(groups.map((group) => group.textContent)).toEqual(["Running"]);
  expect(within(tray).queryByText(/Finished tasks are cleared/)).toBeNull();
  expect(within(tray).queryByRole("button", { name: "Clear finished" })).toBeNull();
});

test("a task that gets further, a new one and one that ends are drawn as the core reports them", async () => {
  const { button } = await openTray([game]);

  await send({
    type: "task",
    data: { ...game, percent: 80, doneBytes: 191 * MB },
  });
  within(rowOf(game.title)).getByText("80% · 191 of 239 MB");

  await send({ type: "task", data: { ...mods, percent: null, stage: "" } });
  expect(wordsOf(button)).toBe("2 tasks running");
  // The tasks stay in the order they were started in, whichever of them the core speaks of.
  await send({ type: "task", data: { ...game, percent: 81 } });
  expect(titles()).toEqual([game.title, mods.title]);

  await send({
    type: "task",
    data: { ...game, state: jade.state, ended: 1_798_208_400 },
  });
  expect(wordsOf(button)).toBe("1 task running 1 failed");
  within(rowOf(game.title)).getByRole("button", {
    name: `Retry ${game.title}`,
  });
});

test("a task without a number says that it is starting, and its bar shows no value", async () => {
  const fresh = { ...mods, percent: null, stage: "" };
  const { button } = await openTray([fresh]);

  const row = within(rowOf(mods.title));
  row.getByText("Starting");
  const bar = row.getByRole("progressbar", { name: mods.title });
  expect(bar.hasAttribute("aria-valuenow")).toBe(false);
  expect(bar.className).toBe("task-bar task-bar-unknown");
  // The bar for all tasks has no value either while no task has one.
  const overall = () => within(button).getByRole("progressbar", { name: "All running tasks" });
  expect(overall().hasAttribute("aria-valuenow")).toBe(false);

  // Beside a task that has a number, one without counts as not begun, and the share is cut off.
  await send({ type: "task", data: { ...game, percent: 63 } });
  expect(overall().getAttribute("aria-valuenow")).toBe("31");
  expect(overall().className).toBe("task-bar");
});

test("the finished tasks are listed from the one that ended last", async () => {
  const early = { ...backup, id: 6, title: "Ended first", ended: 100, ending: 7 };
  const between = { ...preset, id: 5, title: "Ended in between", ended: 200, ending: 8 };
  // Several can end in the same second: the core has counted which of them came last. Neither
  // the number of a task nor its place in the list says it.
  const late = { ...backup, id: 8, title: "Ended late", ended: 300, ending: 9 };
  const later = {
    ...backup,
    id: 4,
    title: "Ended later, in the same second",
    ended: 300,
    ending: 10,
  };
  const last = {
    ...backup,
    id: 7,
    title: "Ended last, in the same second",
    ended: 300,
    ending: 11,
  };
  await openTray([later, between, early, last, late]);

  expect(titles()).toEqual([last.title, later.title, late.title, between.title, early.title]);
});

test("Retry is not offered for a task that would be refused the same way again", async () => {
  const refused: Task = {
    ...jade,
    state: {
      type: "failed",
      error: {
        code: "invalidInput",
        message: "MC Launcher got a faulty description of a file, so it cannot download it.",
      },
    },
  };
  await openTray([refused]);

  const buttons = within(rowOf(jade.title)).getAllByRole("button");
  expect(buttons.map((each) => each.textContent)).toEqual(["Dismiss"]);
});

test("the keyboard stays in the tray when the button it was on goes away", async () => {
  const { tray } = await openTray([game, jade, backup]);
  const going = { ended: null, ending: null };

  // Retry: the task runs again. The keyboard is on its row and not on the new Cancel, which a
  // key that is still held down would press.
  screen.getByRole("button", { name: `Retry ${jade.title}` }).focus();
  await send({
    type: "task",
    data: { ...jade, state: { type: "running" }, ...going },
  });
  expect(document.activeElement).toBe(rowOf(jade.title));

  // Cancel: the button stays while the task is being cancelled, and is gone once it is.
  const cancel = screen.getByRole("button", { name: `Cancel ${jade.title}` });
  cancel.focus();
  await send({
    type: "task",
    data: { ...jade, state: { type: "cancelling" }, ...going },
  });
  expect(document.activeElement).toBe(cancel);
  await send({ type: "task", data: { ...jade, state: { type: "cancelled" } } });
  expect(document.activeElement).toBe(rowOf(jade.title));

  // Dismiss: the row goes, and the keyboard is on the row that came after it.
  await send({ type: "task", data: jade });
  screen.getByRole("button", { name: `Dismiss ${jade.title}` }).focus();
  await send({ type: "tasksGone", data: [jade.id] });
  expect(document.activeElement).toBe(rowOf(backup.title));

  // Clear finished is no part of a row: the tray itself takes the keyboard.
  screen.getByRole("button", { name: "Clear finished" }).focus();
  await send({ type: "tasksGone", data: [backup.id] });
  expect(document.activeElement).toBe(tray);

  // A button that is still there keeps the keyboard, whatever else changes.
  const stays = screen.getByRole("button", { name: `Cancel ${game.title}` });
  stays.focus();
  await send({ type: "task", data: mods });
  await send({ type: "tasksGone", data: [mods.id] });
  expect(document.activeElement).toBe(stays);
});

test("after the last row of the tray, the keyboard goes to the row before it", async () => {
  const { tray } = await openTray([game, mods, jade]);

  screen.getByRole("button", { name: `Dismiss ${jade.title}` }).focus();
  await send({ type: "tasksGone", data: [jade.id] });
  expect(document.activeElement).toBe(rowOf(mods.title));

  // From a row, the keyboard goes on in the same way when that row is taken away.
  await send({ type: "tasksGone", data: [mods.id] });
  expect(document.activeElement).toBe(rowOf(game.title));
  expect(tray.contains(document.activeElement)).toBe(true);
});

test("the rows beside the keyboard are the ones that are there when its button goes", async () => {
  await openTray([game, jade, backup]);

  // While the keyboard is on Dismiss, another task ends and takes the top of Finished.
  screen.getByRole("button", { name: `Dismiss ${jade.title}` }).focus();
  await send({ type: "task", data: { ...preset, ending: 4 } });
  await send({ type: "tasksGone", data: [jade.id] });

  expect(document.activeElement).toBe(rowOf(preset.title));
});

test("the keyboard is left alone when it was not in the tray", async () => {
  const { button } = await openTray([game, jade, backup]);

  button.focus();
  await send({ type: "tasksGone", data: [backup.id] });
  expect(document.activeElement).toBe(button);

  // Nor is it fetched back once it has left the tray.
  screen.getByRole("button", { name: `Dismiss ${jade.title}` }).focus();
  button.focus();
  await send({ type: "tasksGone", data: [jade.id] });
  expect(document.activeElement).toBe(button);
});

test("the tray listens to the core before it asks for the list", async () => {
  // A core that takes a moment to hear a listener, and notes how many it has when it is asked.
  let listeners = 0;
  const hadListeners: number[] = [];
  mockIPC(async (command, args) => {
    if (command === "plugin:event|listen") {
      await new Promise((done) => setTimeout(done, 20));
      listeners += 1;
      return (args as { handler: number }).handler;
    }
    if (command === "tasks") hadListeners.push(listeners);
    return command === "tasks" ? [game] : null;
  });
  render(<TaskTray />);

  await screen.findByRole("button", { expanded: false });

  // One hears of the tasks that change and of those that go.
  expect(hadListeners).toEqual([1]);
});

test("Cancel stops the task, and the row says so until the task has ended", async () => {
  const { asked } = await openTray([game]);
  const cancel = screen.getByRole("button", { name: `Cancel ${game.title}` });

  fireEvent.click(cancel);
  expect(asked).toEqual([["cancel_task", { task: 1 }]]);

  await send({
    type: "task",
    data: { ...game, state: { type: "cancelling" } },
  });
  const row = within(rowOf(game.title));
  row.getByText("Cancelling");
  expect(row.queryByText("62% · 148 of 239 MB")).toBeNull();
  expect(cancel.getAttribute("aria-disabled")).toBe("true");
  // The button stays where it is, so the focus of a keyboard is not lost.
  expect(cancel.isConnected).toBe(true);

  await send({ type: "task", data: { ...preset, id: 1, title: game.title } });
  within(rowOf(game.title)).getByText("Cancelled by you. No half file was left behind.");
  expect(screen.queryByRole("button", { name: `Cancel ${game.title}` })).toBeNull();
});

test("Retry runs a failed task again and Dismiss takes it out of the list", async () => {
  const { asked } = await openTray([jade, backup]);

  fireEvent.click(screen.getByRole("button", { name: `Retry ${jade.title}` }));
  fireEvent.click(screen.getByRole("button", { name: `Dismiss ${jade.title}` }));
  expect(asked).toEqual([
    ["retry_task", { task: 3 }],
    ["dismiss_task", { task: 3 }],
  ]);

  await send({ type: "tasksGone", data: [3] });
  expect(screen.queryByText(jade.title)).toBeNull();
  screen.getByText(backup.title);
});

test("Clear finished empties the list, and the tray goes with the last task", async () => {
  const { asked } = await openTray([backup, preset]);

  fireEvent.click(screen.getByRole("button", { name: "Clear finished" }));
  expect(asked).toEqual([["clear_finished_tasks", {}]]);

  await send({ type: "tasksGone", data: [4, 5] });
  expect(screen.queryByRole("region", { name: "Tasks" })).toBeNull();
  expect(screen.queryByRole("button")).toBeNull();

  // The next task brings the button back, and the tray stays closed until it is asked for.
  await send({ type: "task", data: game });
  expect(screen.getByRole("button").getAttribute("aria-expanded")).toBe("false");
  expect(screen.queryByRole("region", { name: "Tasks" })).toBeNull();
});

test("a press on a button that shows progress opens the tray and puts the keyboard in it", async () => {
  const { tray, button } = await openTray([game]);
  fireEvent.click(button);
  expect(tray.isConnected).toBe(false);

  act(showTray);

  expect(document.activeElement).toBe(screen.getByRole("region", { name: "Tasks" }));
});

test("the tray stays below a question that is left with Escape or a click", async () => {
  const { tray } = await openTray([game]);
  const question = document.body.appendChild(document.createElement("dialog"));
  question.showModal();

  fireEvent.pointerDown(question);
  fireEvent.keyDown(question, { key: "Escape" });
  question.remove();

  expect(tray.isConnected).toBe(true);
});

test("the tray closes on a click elsewhere, on Escape and on its button, and not on a click inside", async () => {
  const { tray, button } = await openTray([game]);

  fireEvent.pointerDown(tray);
  fireEvent.pointerDown(screen.getByText(game.title));
  expect(tray.isConnected).toBe(true);

  fireEvent.pointerDown(document.body);
  expect(screen.queryByRole("region", { name: "Tasks" })).toBeNull();

  fireEvent.click(button);
  fireEvent.keyDown(document.body, { key: "a" });
  screen.getByRole("region", { name: "Tasks" });
  fireEvent.keyDown(document.body, { key: "Escape" });
  expect(screen.queryByRole("region", { name: "Tasks" })).toBeNull();
  expect(document.activeElement).toBe(button);

  fireEvent.click(button);
  fireEvent.pointerDown(button);
  fireEvent.click(button);
  expect(screen.queryByRole("region", { name: "Tasks" })).toBeNull();
});

test("what an event said while the list was on its way counts more than the list", async () => {
  let arrive: (list: Task[]) => void = () => {};
  core(new Promise((resolve) => (arrive = resolve)));
  render(<TaskTray />);

  // The task ended and another one was taken out, both after the core had read its list.
  await send({
    type: "task",
    data: { ...game, state: { type: "finished" }, stage: "Done" },
  });
  await send({ type: "tasksGone", data: [3] });
  await act(async () => {
    arrive([game, mods, jade]);
    await Promise.resolve();
  });

  const button = screen.getByRole("button");
  expect(wordsOf(button)).toBe("1 task running");
  fireEvent.click(button);
  expect(titles()).toEqual([mods.title, game.title]);
  within(rowOf(game.title)).getByText("Done");
});

test("the tray stops listening when it is taken away", async () => {
  const { button } = await trayButton([game]);
  const { unmount } = render(<TaskTray />);
  unmount();

  await send({ type: "task", data: { ...game, percent: 99 } });

  // The first tray still follows; the second one is gone and did not fail.
  fireEvent.click(button);
  within(rowOf(game.title)).getByText("99% · 148 of 239 MB");
});
