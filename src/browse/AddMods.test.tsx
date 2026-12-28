import { mockIPC } from "@tauri-apps/api/mocks";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { createRef } from "react";
import { beforeEach, expect, test } from "vitest";
import type { CoreError, FoundMod, FoundMods, Instance, ModSearch } from "../core/bindings";
import { choose, entriesOf } from "../parts/dropdown-in-tests";
import { AddMods } from "./AddMods";

const busy: CoreError = { code: "network", message: "Modrinth is busy. Try again later." };
const instance: Instance = {
  id: "modded",
  name: "Fabric Performance",
  game: { version: "26.4.1", type: "release" },
  loader: { kind: "fabric", version: "0.20.1" },
  worlds: 0,
  mods: 0,
  lastPlayed: null,
  window: null,
  java: {},
  installed: true,
  colour: "green",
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

function fail(answer: unknown): never {
  throw answer;
}

beforeEach(() => {
  asked = [];
  answer = ({ page }) => ({ mods: [mod(`Mod ${page + 1}`)], total: 4420, leftOut: 0 });
  mockIPC(async (command, args) => {
    if (command === "instances") return { all: [instance], unusable: [] };
    if (command !== "find_mods") return null;
    const { instance: id, wanted } = args as { instance: string; wanted: ModSearch };
    expect(id).toBe("modded");
    asked.push(wanted);
    const given = await answer(wanted);
    if ("code" in given) fail(given);
    return given;
  });
});

const open = () => render(<AddMods id="modded" heading={createRef()} />);
const button = (name: string) => screen.getByRole("button", { name });
const field = () => screen.getByRole("searchbox");
const sorting = () => screen.getByRole("combobox", { name: "Sort by" });
const last = () => asked[asked.length - 1];
const usual: ModSearch = { words: "", categories: [], order: "downloads", page: 0, unfinished: false };

test("the mods for the instance are there before the player does anything", async () => {
  answer = () => ({
    mods: [
      mod("Fabric API", { downloads: 306_900_000, categories: ["library", "game-mechanics"] }),
      mod("Early", { stage: "beta" }),
      mod("Earlier", { stage: "alpha" }),
    ],
    total: 4420,
    leftOut: 0,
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
  expect(back.getAttribute("href")).toBe("#/instance/modded");
  expect(screen.getByText("26.4.1")).toBeTruthy();
});

test("the filters are all in view, and the list begins anew with each", async () => {
  open();
  await screen.findByText("Mod 1");
  const filters = within(screen.getByRole("complementary", { name: "Filters" }));
  const boxes = filters.getAllByRole("checkbox").map((box) => box.closest("label")!.textContent);
  expect(boxes).toEqual(["Optimization", "Utility", "Library", "Decoration", "Adventure", "Betas and alphas too"]);
  expect(document.querySelector("details")).toBeNull();

  fireEvent.click(button("Next"));
  await screen.findByText("Mod 2");
  expect(last()).toEqual({ ...usual, page: 1 });
  // The new page is read from its top.
  expect(document.activeElement).toBe(screen.getByRole("region", { name: "Mods" }));

  fireEvent.click(filters.getByRole("checkbox", { name: "Library" }));
  await waitFor(() => expect(last()).toEqual({ ...usual, categories: ["library"] }));
  fireEvent.click(filters.getByRole("checkbox", { name: "Utility" }));
  await waitFor(() => expect(last()!.categories).toEqual(["library", "utility"]));
  fireEvent.click(filters.getByRole("checkbox", { name: "Library" }));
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
  answer = ({ words }) => (words ? { mods: [], total: 0, leftOut: 0 } : { mods: [], total: 30, leftOut: 2 });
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
  answer = () => ({ mods: [], total: 30, leftOut: 0 });
  fireEvent.click(button("Next"));
  await screen.findByText("No mod on this page has a build for this instance.");
});

test("a game version without any mods says so, and leads back to the instance", async () => {
  answer = () => ({ mods: [], total: 0, leftOut: 0 });
  open();
  await screen.findByText("Modrinth has no mods for this game version yet.");
  expect(field().getAttribute("aria-label")).toBe("Search mods on Modrinth");
  fireEvent.click(button("Back to the instance"));
  expect(window.location.hash).toBe("#/instance/modded");
});

test("typing, sorting and each filter lead from a later page to the first one", async () => {
  open();
  await screen.findByText("Mod 1");
  const changes = [
    () => fireEvent.change(field(), { target: { value: "sodium" } }),
    () => choose(sorting(), "Recently updated"),
    () => fireEvent.click(screen.getByRole("checkbox", { name: "Library" })),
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
  expect(screen.getByRole("alert").textContent).toBe(busy.message);
  expect(screen.queryByText("Mod 1")).toBeNull();

  answer = usually;
  fireEvent.click(button("Try again"));
  await screen.findByText("Mod 2");
  expect(last()).toEqual({ ...usual, page: 1 });
  expect(screen.getByRole("alert").textContent).toBe("");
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
    new Promise((done) => waiting.push(() => done({ mods: [mod(`Mod ${page + 1}`)], total: 50, leftOut: 0 })));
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
  fireEvent.click(screen.getByRole("checkbox", { name: "Library" }));
  expect(button("Next").getAttribute("aria-disabled")).toBe("true");
  await waitFor(() => expect(waiting).toHaveLength(4));
  waiting[3]!();
  await screen.findByText("Mod 1");
  expect(button("Next").getAttribute("aria-disabled")).toBe("false");
});
