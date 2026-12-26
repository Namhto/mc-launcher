import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test } from "vitest";
import type { CoreError, GameVersion, GameVersions, Kind } from "../core/bindings";
import { NewInstance } from "./NewInstance";

const version = (id: string, kind: Kind, released: string): GameVersion => ({
  id,
  kind,
  released: Date.parse(`${released}T12:00:00`) / 1000,
});
const versions = [
  version("26.4.1", "release", "2026-12-17"),
  version("26.4.1-rc-4", "snapshot", "2026-12-16"),
  version("1.21.8", "release", "2025-07-17"),
  version("1.8.9", "release", "2015-12-09"),
  version("b1.8.1", "old", "2011-09-19"),
];
const updated = Date.parse("2026-12-24T12:00:00") / 1000;
const list: GameVersions = { latest: "26.4.1", versions, updated, problem: null };
const offline: CoreError = { code: "network", message: "MC Launcher got no answer from Mojang." };

/** What the core answers each time it is asked, the last one again and again. */
let answers: (GameVersions | CoreError | Promise<GameVersions>)[];

beforeEach(() => {
  answers = [list];
  mockIPC((command) => {
    if (command !== "game_versions") return null;
    const answer = answers.length > 1 ? answers.shift()! : answers[0]!;
    // Tauri fails with the plain answer, not with an `Error`.
    // eslint-disable-next-line @typescript-eslint/only-throw-error
    if ("code" in answer) throw answer;
    return answer;
  });
});

afterEach(() => {
  cleanup();
  clearMocks();
});

const latest = () => screen.findByRole<HTMLInputElement>("radio", { name: /^Latest release/ });
const another = () => screen.getByRole<HTMLInputElement>("radio", { name: /^Another version/ });
const all = () => screen.queryByRole("radiogroup", { name: "Versions" });
const rows = () => (all() ? within(all()!).getAllByRole<HTMLInputElement>("radio") : []);
const ids = () => rows().map((row) => row.parentElement!.querySelector(".version-id")!.textContent);
const search = (typed: string) => fireEvent.change(screen.getByRole("searchbox", { name: "Search" }), { target: { value: typed } });
const show = (kind: string) => fireEvent.change(screen.getByRole("combobox", { name: "Show" }), { target: { value: kind } });

test("the latest release is chosen, and the list opens only for another version", async () => {
  render(<NewInstance />);

  expect((await latest()).checked).toBe(true);
  expect((await latest()).parentElement!.parentElement!.textContent).toBe("Latest release 26.4.1 · 17 Dec 2026");
  expect(another().checked).toBe(false);
  expect(all()).toBeNull();
  expect(screen.queryByRole("searchbox")).toBeNull();

  fireEvent.click(another());

  // Something is chosen at any moment.
  expect(ids()).toEqual(["26.4.1", "1.21.8", "1.8.9"]);
  expect(rows().map((row) => row.checked)).toEqual([true, false, false]);
  fireEvent.click(rows()[2]!);
  expect(rows()[2]!.checked).toBe(true);
  expect(another().parentElement!.parentElement!.textContent).toBe("Another version 1.8.9 · 9 Dec 2015");

  fireEvent.click(await latest());
  expect(all()).toBeNull();
  fireEvent.click(another());
  expect(rows()[0]!.checked).toBe(true);
});

test("the list is filtered by the sort of version and by what is typed", async () => {
  render(<NewInstance />);
  await latest();
  fireEvent.click(another());
  screen.getByText("3 versions found");

  show("snapshot");
  expect(ids()).toEqual(["26.4.1-rc-4"]);
  screen.getByText("1 version found");
  show("old");
  expect(ids()).toEqual(["b1.8.1"]);
  show("all");
  expect(ids()).toEqual(versions.map(({ id }) => id));
  expect(rows().map((row) => row.parentElement!.querySelector(".version-kind")?.textContent)).toEqual([
    undefined,
    "Snapshot",
    undefined,
    undefined,
    "Old version",
  ]);

  search("1.8");
  expect(ids()).toEqual(["1.8.9", "b1.8.1"]);
  show("release");
  expect(ids()).toEqual(["1.8.9"]);
});

test("a search that finds nothing says where there is more", async () => {
  render(<NewInstance />);
  await latest();
  fireEvent.click(another());

  search("rc");
  expect(all()).toBeNull();
  screen.getByText("0 versions found");
  fireEvent.click(screen.getByRole("button", { name: "Show 1 of another kind" }));

  expect(ids()).toEqual(["26.4.1-rc-4"]);
  expect(document.activeElement).toBe(screen.getByRole("searchbox"));

  search("nothing");
  screen.getByText("0 versions found");
  expect(screen.queryByRole("button")).toBeNull();
});

test("without a network the list from before says how old it is, until Mojang answers", async () => {
  answers = [{ ...list, problem: offline }, { ...list, problem: offline }, list];
  render(<NewInstance />);

  expect((await latest()).checked).toBe(true);
  const old = `${offline.message} This list was last updated on 24 Dec 2026.`;
  const line = screen.getByText(old);
  // The player can go on, so it is no problem.
  expect(screen.getByRole("alert").textContent).toBe("");
  fireEvent.click(another());
  fireEvent.click(rows()[1]!);

  fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  expect(line.textContent).toBe("Asking Mojang which versions there are.");
  expect(document.activeElement).toBe(line);
  await waitFor(() => expect(line.textContent).toBe(old));

  fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  await waitFor(() => expect(line.textContent).toBe("The list of versions is up to date."));
  expect(screen.queryByRole("button")).toBeNull();
  // What was chosen stays.
  expect(rows()[1]!.checked).toBe(true);
});

test("the latest release stays the choice when a newer list names another one", async () => {
  const newer = version("26.5", "release", "2027-01-10");
  answers = [{ ...list, problem: offline }, { ...list, latest: "26.5", versions: [newer, ...versions] }];
  render(<NewInstance />);
  await latest();
  fireEvent.click(another());
  fireEvent.click(rows()[1]!);
  fireEvent.click(await latest());

  fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  await screen.findByText("The list of versions is up to date.");

  expect((await latest()).checked).toBe(true);
  expect((await latest()).parentElement!.parentElement!.textContent).toBe("Latest release 26.5 · 10 Jan 2027");
  expect(another().parentElement!.parentElement!.textContent).toMatch(/^Another version Older releases/);
  fireEvent.click(another());
  expect(ids()[rows().findIndex((row) => row.checked)]).toBe("26.5");
});

test("without any list the screen says why, and asks again", async () => {
  let answer: (list: GameVersions) => void;
  answers = [offline, new Promise((done) => (answer = done))];
  render(<NewInstance />);
  screen.getByText("Asking Mojang which versions there are.");

  await waitFor(() => expect(screen.getByRole("alert").textContent).toBe(offline.message));
  expect(screen.queryByRole("radio")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  expect(screen.getByRole("alert").textContent).toBe("");
  expect(screen.queryByRole("button")).toBeNull();

  answer!(list);
  expect((await latest()).checked).toBe(true);
});
