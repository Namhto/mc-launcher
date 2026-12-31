import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { createRef } from "react";
import { beforeEach, expect, test } from "vitest";
import type { Begun, CoreError, FoundMod, FoundMods, Instance, ModPlan, ModSearch, Task } from "../core/bindings";
import { choose, entriesOf } from "../parts/dropdown-in-tests";
import { iconsInTests } from "../parts/icons-in-tests";
import { OPEN_TRAY } from "../tasks/going";
import { AddMods } from "./AddMods";

const busy: CoreError = { code: "network", message: "Modrinth is busy. Try again later." };
const instance: Instance = {
  id: "modded",
  name: "Fabric Performance",
  game: { version: "26.4.1", type: "release" },
  loader: { kind: "fabric", version: "0.20.1" },
  worlds: 0,
  mods: 0,
  resourcePacks: 0, shaderPacks: 0, packInGame: false,
  lastPlayed: null,
  window: null,
  java: {},
  installed: true,
  colour: "green",
  presets: [],
  modpack: false,
};
const mod = (name: string, more: Partial<FoundMod> = {}): FoundMod => ({
  id: name,
  name,
  summary: `What ${name} does.`,
  downloads: 1,
  categories: [],
  stage: "release",
  ...more,
});

/** What the core answers to a search, and what it was asked for. */
let answer: (wanted: ModSearch) => FoundMods | CoreError | Promise<FoundMods>;
let asked: ModSearch[];
/** What comes along with a mod, and which were begun, each with whether the player knows of its problems. */
let planned: (mod: string) => ModPlan | CoreError;
let begun: [string, boolean][];
let begins: Begun;
/** The tasks that there are when the screen opens. */
let tasks: Task[];
/** The mods that are in the instance, and how often the core was asked for them. */
let there: string[] | CoreError | (() => Promise<string[]>);
let looks: number;
let icons: ReturnType<typeof iconsInTests>;

const plan = (name: string, more: Partial<ModPlan> = {}): ModPlan => ({
  name,
  brings: [],
  replaces: [],
  turnsOn: [],
  problems: [],
  isThere: false,
  ...more,
});
const task = (more: Partial<Task> = {}, project = "Mod 1"): Task => ({
  id: 7,
  title: "Fabric Performance: adding Iris",
  instance: { id: "modded", work: "mods", project },
  state: { type: "running" },
  stage: "Downloading",
  percent: null,
  doneBytes: null,
  totalBytes: null,
  ended: null,
  ending: null,
  ...more,
});
const send = (more?: Partial<Task>, project?: string) => act(() => emit("core-event", { type: "task", data: task(more, project) }));
/** Takes the task out of the tray. */
const dismiss = () => act(() => emit("core-event", { type: "tasksGone", data: [7] }));

function fail(answer: unknown): never {
  throw answer;
}

/** The mods whose pages were opened, and what the core answers. */
let opened: string[];
let opens: () => null;

beforeEach(() => {
  asked = [];
  planned = plan;
  begun = [];
  tasks = [];
  there = [];
  looks = 0;
  opened = [];
  opens = () => null;
  begins = { type: "task", data: 7 };
  answer = ({ page }) => ({ mods: [mod(`Mod ${page + 1}`)], total: 4420, leftOut: 0, there: 0 });
  icons = iconsInTests();
  mockIPC(async (command, args) => {
    if (command === "tasks") return tasks;
    if (command === "icons") return icons.answer(args);
    if (command === "mods_there") {
      looks++;
      if (typeof there === "function") return there();
      return "code" in there ? fail(there) : there;
    }
    if (command === "plan_mod") {
      const given = planned((args as { project: string }).project);
      return "code" in given ? fail(given) : given;
    }
    if (command === "add_mod") {
      const { project, despite } = args as { project: string; despite: boolean };
      begun.push([project, despite]);
      return begins;
    }
    if (command === "open_mod_page") {
      opened.push((args as { project: string }).project);
      return opens();
    }
    if (command === "instance") return instance;
    if (command !== "find_mods") return null;
    const { instance: id, wanted } = args as { instance: string; wanted: ModSearch };
    expect(id).toBe("modded");
    asked.push(wanted);
    const given = await answer(wanted);
    if ("code" in given) fail(given);
    return given;
  }, { shouldMockEvents: true });
});

const open = () => render(<AddMods id="modded" heading={createRef()} />);
const button = (name: string) => screen.getByRole("button", { name });
const field = () => screen.getByRole("searchbox");
const sorting = () => screen.getByRole("combobox", { name: "Sort by" });
const last = () => asked[asked.length - 1];
const usual: ModSearch = { words: "", categories: [], order: "downloads", page: 0, unfinished: false, without: [] };

test("the mods for the instance are there before the player does anything", async () => {
  answer = () => ({
    mods: [
      mod("Fabric API", { downloads: 306_900_000, categories: ["library", "game-mechanics"] }),
      mod("Early", { stage: "beta" }),
      mod("Earlier", { stage: "alpha" }),
    ],
    total: 4420,
    leftOut: 0,
    there: 0,
  });
  open();
  expect(screen.getByText("Asking Modrinth for mods")).toBeTruthy();

  await screen.findByText("Fabric API");
  expect(asked).toEqual([usual]);
  expect(screen.queryByText("Asking Modrinth for mods")).toBeNull();
  expect(screen.getByText("What Fabric API does.")).toBeTruthy();
  expect(screen.getByText("307M downloads · Library · Game mechanics")).toBeTruthy();
  expect(screen.getAllByText("1 download")).toHaveLength(2);
  expect(screen.getAllByText(/^(Beta|Alpha)$/).map((mark) => mark.textContent)).toEqual(["Beta", "Alpha"]);
  expect(screen.getByText("1 to 10 of 4,420")).toBeTruthy();
  expect(field().getAttribute("aria-label")).toBe("Search 4,420 mods on Modrinth");
  const back = await screen.findByRole("link", { name: "Fabric Performance" });
  expect(back.getAttribute("href")).toBe("#/instance/modded/mods");
  expect(screen.getByText("26.4.1")).toBeTruthy();
});

test("the filters are all in view, and the list begins anew with each", async () => {
  open();
  await screen.findByText("Mod 1");
  const filters = within(screen.getByRole("complementary", { name: "Filters" }));
  const boxes = filters.getAllByRole("checkbox").map((box) => box.closest("label")!.textContent);
  expect(boxes).toEqual(["Optimization", "Utility", "Adventure", "World generation", "Technology", "Magic", "Decoration", "Not already installed", "Betas and alphas too"]);
  expect(document.querySelector("details")).toBeNull();

  fireEvent.click(button("Next"));
  await screen.findByText("Mod 2");
  expect(last()).toEqual({ ...usual, page: 1 });
  // The new page is read from its top.
  expect(document.activeElement).toBe(screen.getByRole("region", { name: "Mods" }));

  fireEvent.click(filters.getByRole("checkbox", { name: "Magic" }));
  await waitFor(() => expect(last()).toEqual({ ...usual, categories: ["magic"] }));
  fireEvent.click(filters.getByRole("checkbox", { name: "Utility" }));
  await waitFor(() => expect(last()!.categories).toEqual(["magic", "utility"]));
  fireEvent.click(filters.getByRole("checkbox", { name: "Magic" }));
  await waitFor(() => expect(last()!.categories).toEqual(["utility"]));
  fireEvent.click(filters.getByRole("checkbox", { name: "Betas and alphas too" }));
  await waitFor(() => expect(last()).toEqual({ ...usual, categories: ["utility"], unfinished: true }));
  await screen.findByText("1 to 10 of 4,420");
});

test("a search waits for the end of the typing and brings the best match first", async () => {
  open();
  await screen.findByText("Mod 1");
  expect(sorting().textContent).toBe("Most downloaded");
  expect(entriesOf(sorting())).toEqual(["Most downloaded", "Recently updated", "Best match"]);
  fireEvent.click(sorting());

  for (const typed of ["s", "so", "sod "]) fireEvent.change(field(), { target: { value: typed } });
  expect(sorting().textContent).toBe("Best match");
  await waitFor(() => expect(last()).toEqual({ ...usual, words: "sod", order: "relevance" }));
  expect(asked).toHaveLength(2);

  // What the player chose stays, with words and without.
  choose(sorting(), "Recently updated");
  await waitFor(() => expect(last()).toEqual({ ...usual, words: "sod", order: "updated" }));
  fireEvent.change(field(), { target: { value: "" } });
  await waitFor(() => expect(last()).toEqual({ ...usual, order: "updated" }));
});

test("a list without a match has the way back, and what was left out is said", async () => {
  answer = ({ words }) => (words ? { mods: [], total: 0, leftOut: 0, there: 0 } : { mods: [], total: 30, leftOut: 2, there: 0 });
  open();
  await screen.findByText("2 mods on this page have only a beta or an alpha.");
  expect(screen.queryByRole("button", { name: "Show all mods" })).toBeNull();

  fireEvent.change(field(), { target: { value: "xyz" } });
  await screen.findByText("No mod fits what you are looking for.");
  // The number is the one of all mods.
  expect(field().getAttribute("aria-label")).toBe("Search 30 mods on Modrinth");
  fireEvent.click(button("Show all mods"));
  await waitFor(() => expect(last()).toEqual(usual));
  expect((field() as HTMLInputElement).value).toBe("");
  expect(document.activeElement).toBe(field());
});

test("what was left out is shown with a button, on the same page", async () => {
  answer = ({ page, unfinished }) => ({
    mods: page === 0 || unfinished ? [mod(`Mod ${page + 1}`)] : [],
    total: 30,
    leftOut: unfinished ? 0 : 1,
    there: 0,
  });
  open();
  await screen.findByText("Mod 1");
  // Below a list it is a line, and without one it is all there is to say.
  expect(screen.getByText("1 mod on this page has only a beta or an alpha.")).toBeTruthy();
  fireEvent.click(button("Next"));
  await waitFor(() => expect(screen.queryByText("Mod 1")).toBeNull());
  expect(screen.getAllByText("1 mod on this page has only a beta or an alpha.")).toHaveLength(1);

  fireEvent.click(button("Show betas and alphas"));
  await screen.findByText("Mod 2");
  expect(last()).toEqual({ ...usual, page: 1, unfinished: true });
  expect(screen.getByRole<HTMLInputElement>("checkbox", { name: "Betas and alphas too" }).checked).toBe(true);
  expect(document.activeElement).toBe(screen.getByRole("region", { name: "Mods" }));

  // With the betas too, nothing is said about finished builds.
  answer = () => ({ mods: [], total: 30, leftOut: 0, there: 0 });
  fireEvent.click(button("Next"));
  await screen.findByText("No mod on this page has a build for this instance.");

  // With finished builds only, the way to the others is the one button.
  fireEvent.click(screen.getByRole("checkbox", { name: "Betas and alphas too" }));
  answer = () => ({ mods: [], total: 1, leftOut: 1, there: 0 });
  fireEvent.change(field(), { target: { value: "beta" } });
  await screen.findByRole("button", { name: "Show betas and alphas" });
  expect(within(screen.getByRole("region", { name: "Mods" })).getAllByRole("button")).toHaveLength(1);

  // What was searched for is there and does not fit, and there is no other page.
  answer = ({ words }) => ({ mods: [], total: words ? 1 : 30, leftOut: 0, there: 0 });
  fireEvent.change(field(), { target: { value: "lamps" } });
  fireEvent.click(await screen.findByRole("button", { name: "Show all mods" }));
  await waitFor(() => expect(last()).toMatchObject({ words: "" }));
});

test("what was left out is said above the list while the player searches by words", async () => {
  answer = () => ({ mods: [mod("Lamps")], total: 30, leftOut: 1, there: 0 });
  open();
  const line = await screen.findByText("1 mod on this page has only a beta or an alpha.");
  const isAbove = () => Boolean(screen.getByText(/has only a beta/).compareDocumentPosition(screen.getByText("Lamps")) & Node.DOCUMENT_POSITION_FOLLOWING);
  expect(line).toBeTruthy();
  expect(isAbove()).toBe(false);
  fireEvent.change(field(), { target: { value: "lamps" } });
  expect(isAbove()).toBe(true);
  expect(screen.getAllByText(/has only a beta/)).toHaveLength(1);
});

test("what is in the instance stays out of the list until the player wants it", async () => {
  let known: (mods: string[]) => void = () => {};
  there = () => new Promise((done) => (known = done));
  open();
  // Else what is there would come and go again.
  await screen.findByText("Asking Modrinth for mods");
  await waitFor(() => expect(looks).toBe(1));
  expect(asked).toEqual([]);
  await act(async () => {
    known(["iris", "sodium"]);
    await Promise.resolve();
  });
  await screen.findByText("Mod 1");
  expect(asked).toEqual([{ ...usual, without: ["iris", "sodium"] }]);
  const box = () => screen.getByRole<HTMLInputElement>("checkbox", { name: "Not already installed" });
  expect(box().checked).toBe(true);

  // One that came just now keeps its row, and the next page is one of the same list.
  there = ["iris", "sodium", "Mod 1"];
  fireEvent.click(button("Install Mod 1"));
  await waitFor(() => expect(begun).toHaveLength(1));
  await send({ state: { type: "finished" } });
  await screen.findByText("Installed");
  expect(asked).toHaveLength(1);
  fireEvent.click(button("Next"));
  await waitFor(() => expect(last()).toEqual({ ...usual, page: 1, without: ["iris", "sodium"] }));
  // A new list is without it.
  await screen.findByText("Mod 2");
  fireEvent.click(screen.getByRole("checkbox", { name: "Magic" }));
  await waitFor(() => expect(last()).toEqual({ ...usual, categories: ["magic"], without: there }));

  fireEvent.click(box());
  await waitFor(() => expect(last()).toEqual({ ...usual, categories: ["magic"] }));
  expect(box().checked).toBe(false);
});

test("whoever looks for a mod that is installed reads so, and gets to it", async () => {
  there = ["Sodium"];
  answer = ({ words, without }) => {
    if (!words) return { mods: [mod("Mod 1")], total: 30, leftOut: 0, there: 0 };
    const isLeftOut = without.length > 0;
    return { mods: isLeftOut ? [] : [mod("Sodium")], total: isLeftOut ? 0 : 1, leftOut: 0, there: isLeftOut ? 1 : 0 };
  };
  open();
  await screen.findByText("Mod 1");
  fireEvent.change(field(), { target: { value: "sodium" } });
  await screen.findByText("1 mod that fits is installed already.");
  expect(screen.queryByText("No mod fits what you are looking for.")).toBeNull();
  expect(within(screen.getByRole("region", { name: "Mods" })).getAllByRole("button")).toHaveLength(1);

  fireEvent.click(button("Show installed mods"));
  await screen.findByText("What Sodium does.");
  expect(last()).toEqual({ ...usual, words: "sodium", order: "relevance" });
  expect(screen.getByText("Installed")).toBeTruthy();
  expect(screen.getByRole<HTMLInputElement>("checkbox", { name: "Not already installed" }).checked).toBe(false);
  expect(document.activeElement).toBe(screen.getByRole("region", { name: "Mods" }));

  // The others that fit have no build here, which is another reason.
  answer = () => ({ mods: [], total: 30, leftOut: 0, there: 2 });
  fireEvent.click(screen.getByRole("checkbox", { name: "Magic" }));
  await screen.findByText("No mod on this page has a build for this instance.");
  screen.getByText("2 mods that fit are installed already.");
  for (const name of ["Show installed mods", "Show all mods"]) expect(button(name)).toBeTruthy();

  // With others that fit it is a line above them.
  answer = () => ({ mods: [mod("Sodium Extra")], total: 1, leftOut: 1, there: 2 });
  fireEvent.click(screen.getByRole("checkbox", { name: "Not already installed" }));
  const row = await screen.findByText("Sodium Extra");
  for (const line of ["2 mods that fit are installed already.", "1 mod on this page has only a beta or an alpha."])
    expect(screen.getByText(line).compareDocumentPosition(row) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
});

test("when nobody knows what is in the instance, every mod is there", async () => {
  there = busy;
  open();
  await screen.findByText("Mod 1");
  expect(asked).toEqual([usual]);
});

test("each mod has a link to its page, and why that does not open is said in its row", async () => {
  open();
  const link = await screen.findByRole("link", { name: "Open the page of Mod 1 on Modrinth" });
  fireEvent.click(link);
  const problem = "The browser did not open.";
  await waitFor(() => expect(opened).toEqual([mod("Mod 1").id]));
  expect(screen.queryByText(problem)).toBeNull();
  opens = () => fail({ code: "unavailable", message: problem });
  fireEvent.click(link);
  expect((await screen.findByText(problem)).closest(".row")).toBe(link.closest(".row"));
});

test("a game version without any mods says so, and leads back to the instance", async () => {
  answer = () => ({ mods: [], total: 0, leftOut: 0, there: 0 });
  open();
  await screen.findByText("Modrinth has no mods for this game version yet.");
  expect(field().getAttribute("aria-label")).toBe("Search mods on Modrinth");
  fireEvent.click(button("Back to the instance"));
  expect(window.location.hash).toBe("#/instance/modded/mods");
});

test("typing, sorting and each filter lead from a later page to the first one", async () => {
  open();
  await screen.findByText("Mod 1");
  const changes = [
    () => fireEvent.change(field(), { target: { value: "sodium" } }),
    () => choose(sorting(), "Recently updated"),
    () => fireEvent.click(screen.getByRole("checkbox", { name: "Magic" })),
    () => fireEvent.click(screen.getByRole("checkbox", { name: "Betas and alphas too" })),
  ];
  for (const change of changes) {
    fireEvent.click(button("Next"));
    await screen.findByText("Mod 2");
    const before = asked.length;
    change();
    await waitFor(() => expect(asked).toHaveLength(before + 1));
    expect(last()!.page).toBe(0);
    await screen.findByText("Mod 1");
  }
});

test("a problem takes the place of the list until Modrinth answers", async () => {
  open();
  await screen.findByText("Mod 1");
  const usually = answer;
  answer = () => busy;
  fireEvent.click(button("Next"));
  await screen.findByText(busy.message);
  // Each row has a place for a problem of its own.
  expect(screen.getAllByRole("alert").map((one) => one.textContent)).toEqual([busy.message]);
  expect(screen.queryByText("Mod 1")).toBeNull();

  answer = usually;
  fireEvent.click(button("Try again"));
  await screen.findByText("Mod 2");
  expect(last()).toEqual({ ...usual, page: 1 });
  expect(screen.getAllByRole("alert").map((one) => one.textContent)).toEqual(["", ""]);
  expect(document.activeElement).toBe(screen.getByRole("region", { name: "Mods" }));
});

test("nothing is tried again for an instance that can have no mods", async () => {
  const vanilla: CoreError = { code: "invalidInput", message: "This instance is Vanilla." };
  answer = () => vanilla;
  open();
  await screen.findByText(vanilla.message);
  expect(screen.queryByRole("button", { name: "Try again" })).toBeNull();
});

test("an answer that comes late does not take the place of a newer one", async () => {
  const waiting: (() => void)[] = [];
  answer = ({ page }) =>
    new Promise((done) => waiting.push(() => done({ mods: [mod(`Mod ${page + 1}`)], total: 50, leftOut: 0, there: 0 })));
  open();
  await waitFor(() => expect(waiting).toHaveLength(1));
  waiting[0]!();
  await screen.findByText("Mod 1");
  fireEvent.click(button("Page 2"));
  await waitFor(() => expect(waiting).toHaveLength(2));
  // The page before stays meanwhile, the line below says so, and the player hears that another one comes.
  expect(screen.getByText("Mod 1")).toBeTruthy();
  expect(screen.getByText("1 to 10 of 50")).toBeTruthy();
  expect(screen.getByText("Asking Modrinth for mods")).toBeTruthy();
  expect(screen.getByRole("region", { name: "Mods" }).getAttribute("aria-busy")).toBe("true");
  fireEvent.click(button("Page 3"));
  await waitFor(() => expect(waiting).toHaveLength(3));

  waiting[2]!();
  await screen.findByText("Mod 3");
  waiting[1]!();
  await act(() => new Promise((done) => setTimeout(done)));
  expect(screen.getByText("Mod 3")).toBeTruthy();
  expect(screen.queryByText("Mod 2")).toBeNull();
  expect(screen.getByText("21 to 30 of 50")).toBeTruthy();

  // Nobody knows yet how many pages another list has.
  fireEvent.click(screen.getByRole("checkbox", { name: "Magic" }));
  expect(button("Next").getAttribute("aria-disabled")).toBe("true");
  await waitFor(() => expect(waiting).toHaveLength(4));
  waiting[3]!();
  await screen.findByText("Mod 1");
  expect(button("Next").getAttribute("aria-disabled")).toBe("false");
});

test("what is there for another game version and gives way is named", async () => {
  planned = (name) => plan(name, { brings: ["Sodium"], replaces: ["Sodium"] });
  open();
  fireEvent.click(await screen.findByRole("button", { name: "Install Mod 1" }));
  await screen.findByText("Comes with Sodium · The Sodium that is here is for another game version and will be turned off");
});

test("one press installs a mod, and says before it begins what comes along", async () => {
  planned = (name) => plan(name, { brings: ["Sodium", "Fabric API"], turnsOn: ["Cloth Config"] });
  open();
  const install = await screen.findByRole("button", { name: "Install Mod 1" });
  install.focus();
  fireEvent.click(install);
  expect(install.textContent).toBe("Looking");
  expect(install.getAttribute("aria-label")).toBe("Looking: Mod 1");
  await screen.findByText("Comes with Sodium, Fabric API · Turned on again: Cloth Config");
  await waitFor(() => expect(begun).toEqual([["Mod 1", false]]));

  await waitFor(async () => {
    await send({ percent: 62 });
    expect(install.textContent).toBe("Adding 62%");
  });
  let opened = 0;
  window.addEventListener(OPEN_TRAY, () => opened++, { once: true });
  fireEvent.click(install);
  expect(opened).toBe(1);
  expect(begun).toHaveLength(1);

  there = ["Mod 1"];
  await send({ state: { type: "finished" }, percent: 100 });
  const mark = screen.getByText("Installed");
  expect(screen.queryByRole("button", { name: /Mod 1/ })).toBeNull();
  expect(document.activeElement).toBe(mark);
  // It is said on every page, for as long as the screen is open, and also once its task is not in the tray.
  await dismiss();
  fireEvent.click(button("Next"));
  await screen.findByRole("button", { name: "Install Mod 2" });
  fireEvent.click(button("Previous"));
  await screen.findByText("Installed");
});

const named = (name: string) => ({ project: name.toLowerCase(), name });

test("the player decides about a mod that may not work", async () => {
  planned = (name) =>
    plan(name, {
      problems: [
        { type: "incompatible", data: { one: named("Iris"), other: named("OptiFabric") } },
        { type: "unfinished", data: { needed: named("Text API"), stage: "beta" } },
        { type: "missing", data: { needed: named("Zoomify"), neededBy: named("Iris") } },
        { type: "gone", data: { project: null, neededBy: named("Iris") } },
      ],
    });
  open();
  fireEvent.click(await screen.findByRole("button", { name: "Install Mod 1" }));
  const question = within(await screen.findByRole("dialog", { name: "Install Mod 1 all the same?" }));
  const said = [
    "Iris and OptiFabric do not work together. The game may not start with both.",
    "It needs Text API, which has only a beta for this instance.",
    "Iris needs Zoomify, which has no build for this instance. The game will probably not start.",
    "Iris needs a mod that Modrinth does not have any more. The game will probably not start.",
  ];
  for (const sentence of said) expect(question.getByText(sentence)).toBeTruthy();
  fireEvent.click(question.getByText("Cancel"));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(begun).toEqual([]);

  fireEvent.click(button("Install Mod 1"));
  fireEvent.click(await screen.findByText("Install anyway"));
  await waitFor(() => expect(begun).toEqual([["Mod 1", true]]));
  expect(screen.queryByRole("dialog")).toBeNull();
});

test("a mod that is there says so, and one that did not come says why and can be tried again", async () => {
  answer = () => ({ mods: [mod("Here"), mod("Lost"), mod("Late")], total: 3, leftOut: 0, there: 0 });
  const lost: CoreError = { code: "unavailable", message: "Modrinth does not have this mod any more." };
  planned = (name) => (name === "Lost" ? lost : plan(name, { isThere: name === "Here" }));
  open();
  // The core writes down that the player wants it, also when it is there.
  fireEvent.click(await screen.findByRole("button", { name: "Install Here" }));
  await waitFor(() => expect(begun).toEqual([["Here", false]]));
  there = ["Here"];
  await waitFor(async () => {
    await send({ state: { type: "finished" } }, "Here");
    expect(screen.getByText("Installed")).toBeTruthy();
  });

  fireEvent.click(button("Install Lost"));
  await screen.findByText(lost.message);
  begins = { type: "inTheWay", data: "copy" };
  fireEvent.click(button("Install Late"));
  await screen.findByText("Something else is going on for this instance. Try again when it is done.");

  begins = { type: "task", data: 7 };
  fireEvent.click(button("Install Late"));
  await waitFor(() => expect(begun).toHaveLength(3));
  const failed: CoreError = { code: "network", message: "No answer. Nothing was added." };
  await waitFor(async () => {
    await send({ state: { type: "failed", error: failed } }, "Late");
    expect(screen.getByText(failed.message)).toBeTruthy();
  });
  begins = { type: "task", data: 8 };
  await dismiss();
  fireEvent.click(button("Install Late"));
  await waitFor(() => expect(begun).toHaveLength(4));
  expect(screen.queryByText(failed.message)).toBeNull();
  await waitFor(async () => {
    await send({ id: 8, state: { type: "cancelled" } }, "Late");
    expect(button("Install Late").textContent).toBe("Install");
  });
});

test("a mod that is there is written down without a question, also when something is wrong with it", async () => {
  planned = (name) => plan(name, { isThere: true, problems: [{ type: "gone", data: { project: null, neededBy: named(name) } }] });
  open();
  fireEvent.click(await screen.findByRole("button", { name: "Install Mod 1" }));
  await waitFor(() => expect(begun).toEqual([["Mod 1", false]]));
  expect(screen.queryByRole("dialog")).toBeNull();
});

test("a mod that was deleted by hand can be installed again", async () => {
  open();
  await screen.findByRole("button", { name: "Install Mod 1" });
  there = ["Mod 1"];
  await waitFor(async () => {
    await send({ state: { type: "finished" } });
    expect(screen.getByText("Installed")).toBeTruthy();
  });
  there = [];
  fireEvent.focus(window);
  await screen.findByRole("button", { name: "Install Mod 1" });
});

test("an update of a mod is not its install", async () => {
  open();
  await screen.findByRole("button", { name: "Install Mod 1" });
  await waitFor(() => expect(looks).toBe(1));
  const updating = { id: "modded", work: "update" as const, project: "Mod 1" };
  await send({ instance: updating });
  button("Install Mod 1");
  // It can bring other mods.
  await send({ instance: updating, state: { type: "finished" } });
  await waitFor(() => expect(looks).toBe(2));
});

test("a mod that is still being added says so when the player comes back to the screen", async () => {
  const other = { ...task({ id: 9 }), instance: { id: "another", work: "mods" as const, project: "Mod 1" } };
  answer = () => ({ mods: [mod("Mod 1"), mod("Mod 2")], total: 2, leftOut: 0, there: 0 });
  tasks = [task({ percent: 30 }, "Mod 2"), other, task({ id: 5, state: { type: "finished" } })];
  open();

  await screen.findByRole("button", { name: "Adding 30%: Mod 2. Open tasks" });
  button("Install Mod 1");
});

test("two mods that each need a word of the player are asked about one after another", async () => {
  answer = () => ({ mods: [mod("One"), mod("Two")], total: 2, leftOut: 0, there: 0 });
  planned = (name) => plan(name, { problems: [{ type: "gone", data: { project: null, neededBy: named(name) } }] });
  open();
  fireEvent.click(await screen.findByRole("button", { name: "Install One" }));
  fireEvent.click(button("Install Two"));

  const first = within(await screen.findByRole("dialog", { name: "Install One all the same?" }));
  fireEvent.click(first.getByText("Cancel"));
  const second = within(await screen.findByRole("dialog", { name: "Install Two all the same?" }));
  button("Install One");
  fireEvent.click(second.getByText("Install anyway"));
  await waitFor(() => expect(begun).toEqual([["Two", true]]));
});

test("a mod that is in the instance is marked, also one that came along with another", async () => {
  there = ["Iris"];
  answer = () => ({ mods: [mod("Iris"), mod("Lamps"), mod("Glass")], total: 3, leftOut: 0, there: 0 });
  open();
  const row = (name: string) => screen.getByText(name).closest<HTMLElement>(".row")!;
  await screen.findByText("Lamps");
  await within(row("Iris")).findByText("Installed");
  expect(screen.getAllByRole("button", { name: /^Install / })).toHaveLength(2);
  // Nobody pressed it, so a screen reader does not say it.
  expect(within(row("Iris")).queryByRole("status")).toBeNull();

  there = ["Iris", "Lamps", "Glass"];
  await send({ state: { type: "finished" } }, "Lamps");
  expect(within(row("Lamps")).getByRole("status").textContent).toBe("Installed");
  await within(row("Glass")).findByText("Installed");
  expect(looks).toBe(2);
});

test("what is there is looked at again when the player comes back, and a late answer changes nothing", async () => {
  const answers: ((mods: string[]) => void)[] = [];
  there = () => new Promise((resolve) => answers.push(resolve));
  const says = async (look: number, mods: string[]) => {
    answers[look]!(mods);
    await act(() => new Promise((resolve) => setTimeout(resolve)));
  };
  answer = () => ({ mods: [mod("Iris"), mod("Lamps")], total: 2, leftOut: 0, there: 0 });
  open();
  await waitFor(() => expect(looks).toBe(1));
  act(() => void window.dispatchEvent(new Event("focus")));
  await waitFor(() => expect(looks).toBe(2));

  await says(1, ["Lamps"]);
  await screen.findByText("Lamps");
  await waitFor(() => expect(screen.queryByRole("button", { name: "Install Lamps" })).toBeNull());
  await says(0, ["Iris"]);
  expect(button("Install Iris")).toBeTruthy();
  expect(screen.getAllByText("Installed")).toHaveLength(1);
});

test("a mod can be installed when nobody can say what is there", async () => {
  there = busy;
  open();
  await screen.findByRole("button", { name: "Install Mod 1" });
  await waitFor(() => expect(looks).toBe(1));
  expect(screen.queryByText("Installed")).toBeNull();
  expect(screen.queryByText(busy.message)).toBeNull();
});

test("each mod has the icon of its project", async () => {
  answer = () => ({ mods: [mod("Iris"), mod("Sodium")], total: 2, leftOut: 0, there: 0 });
  open();
  await waitFor(() => expect(icons.asked.map(({ data }) => data)).toEqual(["Iris", "Sodium"]));
});
