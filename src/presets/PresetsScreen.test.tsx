import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { createRef } from "react";
import { beforeEach, expect, test } from "vitest";
import { iconsInTests } from "../parts/icons-in-tests";
import { coreInTests, entry, preset, user, wrong } from "./core-in-tests";
import { NO_JAVA } from "./java-in-tests";
import { PresetsScreen } from "./PresetsScreen";

const NONE = /^No presets yet\./;

let core: ReturnType<typeof coreInTests>;

beforeEach(() => {
  window.location.hash = "#/presets";
  core = coreInTests();
});

/** Does it, and waits for what comes of it. */
const settled = (action: () => unknown) =>
  act(async () => {
    action();
    await Promise.resolve();
  });
const heading = createRef<HTMLHeadingElement>();
const open = () => render(<PresetsScreen heading={heading} />);
const press = (name: string, within_: Pick<typeof screen, "getByRole"> = screen) => settled(() => fireEvent.click(within_.getByRole("button", { name })));
const rows = () => within(screen.getByRole("list", { name: "Your presets" })).getAllByRole("listitem");

test("without a preset there is a sentence and one button, and the first one opens when it is made", async () => {
  open();
  await screen.findByText(NONE);
  expect(screen.getAllByRole("button").map((button) => button.textContent)).toEqual(["New preset"]);

  await press("New preset");
  const dialog = within(screen.getByRole("dialog", { name: "New preset" }));
  expect(document.activeElement).toBe(dialog.getByRole("textbox", { name: "Name" }));
  fireEvent.change(dialog.getByRole("textbox"), { target: { value: "My mods" } });
  await press("Create", dialog);

  expect(core.asked).toEqual([["create_preset", { name: "My mods" }]]);
  expect(window.location.hash).toBe("#/preset/my-mods");
});

test("a name that the core refuses stays in the question with the reason", async () => {
  open();
  await screen.findByText(NONE);
  await press("New preset");
  core.refusal = wrong("Give the preset a name.");
  await press("Create");

  within(screen.getByRole("dialog")).getByText("Give the preset a name.");
  expect(core.there.all).toEqual([]);
  expect(window.location.hash).toBe("#/presets");
});

test("each preset says what is in it and who uses it, and its row leads to it", async () => {
  core.there.all = [
    preset("a", { entries: [entry("1"), entry("2"), entry("2", { kind: "datapack" })], java: { ...NO_JAVA, memoryMb: 4096 } }),
    preset("b", { entries: [entry("3")] }),
    preset("c", { entries: [entry("4", { kind: "datapack" }), entry("5", { kind: "datapack" })] }),
    preset("d"),
    preset("e", { java: { ...NO_JAVA, memoryMb: 6144 } }),
    preset("f", { java: { ...NO_JAVA, gc: "zgc" } }),
  ];
  core.instances = [
    user("Survival", "b"),
    user("Other", "gone", "e"),
    user("Building", "gone", "b"),
    ...["One", "Two", "Three", "Four", "Five", "Six"].map((name) => user(name, "c")),
  ];
  open();
  await screen.findByRole("list", { name: "Your presets" });

  const cells = () => rows().map((row) => row.querySelector(".used-by-cell")!);
  await waitFor(() => expect(cells()[0]!.textContent).toBe("No instance uses it"));
  // In a wide row two instances have room for their names, and in a narrow one alone. A style shows one of the two.
  const of = (part: string) => cells().map((cell) => cell.querySelector(part)?.textContent);
  expect(of("small")).toEqual([undefined, "Used by", "Used by", undefined, "Used by", undefined]);
  expect(of(".used-by-names")).toEqual([undefined, "Survival, Building", "6 instances", undefined, "Other", undefined]);
  expect(of(".used-by-count")).toEqual([undefined, "2 instances", "6 instances", undefined, "Other", undefined]);
  // Five pictures at most.
  expect(cells().map((cell) => cell.querySelectorAll(".block").length)).toEqual([0, 2, 5, 0, 1, 0]);
  expect(rows().map((row) => row.querySelector(".entry-row-words p")!.textContent)).toEqual([
    "2 mods · 1 data pack · 4 GB for the game",
    "1 mod",
    "2 data packs",
    "Nothing in it yet",
    "Java settings only · 6 GB for the game",
    "Java settings only",
  ]);
  const links = rows().map((row) => within(row).getAllByRole("link"));
  expect(links.map(([name]) => [name!.textContent, name!.getAttribute("href")])).toEqual(["a", "b", "c", "d", "e", "f"].map((id) => [`Name of ${id}`, `#/preset/${id}`]));
  // The tooltip has room for all of them.
  expect(links.map(([name]) => name!.title)).toEqual([
    "Name of a",
    "Name of b\nUsed by Survival, Building",
    "Name of c\nUsed by One, Two, Three, Four, Five, Six",
    "Name of d",
    "Name of e\nUsed by Other",
    "Name of f",
  ]);
  // One with nothing in it has nothing to apply.
  expect(links.map(([, action]) => [action!.textContent, action!.getAttribute("aria-label"), action!.getAttribute("href")])).toEqual([
    ["Apply", "Apply Name of a to an instance", "#/apply-preset/a/list"],
    ["Apply", "Apply Name of b to an instance", "#/apply-preset/b/list"],
    ["Apply", "Apply Name of c to an instance", "#/apply-preset/c/list"],
    ["Add mods", "Add mods to Name of d", "#/add-to-preset/d/mods"],
    ["Apply", "Apply Name of e to an instance", "#/apply-preset/e/list"],
    ["Apply", "Apply Name of f to an instance", "#/apply-preset/f/list"],
  ]);
  // No row has two things that a screen reader could not tell apart, and none is the main one.
  expect(document.querySelector(".button-primary")).toBeNull();
});

test("only an instance with this very preset uses it", async () => {
  core.there.all = [preset("a"), preset("a-2")];
  core.instances = [user("Survival", "a-2")];
  open();
  await screen.findByText("Survival", { selector: ".used-by-names" });
  expect(rows().map((row) => row.querySelector(".used-by-cell .used-by-names")?.textContent)).toEqual([undefined, "Survival"]);
});

test("while it is not known who uses a preset, nothing is said about it but why", async () => {
  core.there.all = [preset("a")];
  core.instancesAreUnreadable = true;
  open();
  await screen.findByRole("link", { name: "Name of a" });
  await settled(() => undefined);
  expect(rows()[0]!.querySelector(".used-by-cell")!.textContent).toBe("");
  expect(screen.getByText("The folder cannot be read.")).toBeTruthy();
});

test("the picture of a preset is made of its first four mods or packs", async () => {
  core.there.all = [
    preset("a", { entries: [entry("1", { kind: "shaderpack" }), entry("2", { kind: "resourcepack" }), entry("3"), entry("4"), entry("5", { kind: "resourcepack" })] }),
    preset("b", { entries: [entry("6")] }),
    preset("c", { java: { ...NO_JAVA, memoryMb: 6144 } }),
    preset("d"),
  ];
  core.icons = iconsInTests(Object.fromEntries(["1", "2", "3", "5", "6"].map((project) => [project, { picture: `data:${project}` }])));
  open();
  await screen.findByRole("list", { name: "Your presets" });

  const pictures = () => rows().map((row) => row.querySelector(".preset-picture")!);
  // The mods come first, and one without an icon has the plain cube.
  await waitFor(() => expect(pictures().map((picture) => [...picture.querySelectorAll("img")].map((icon) => icon.getAttribute("src")))).toEqual([["data:3", "data:2", "data:5"], ["data:6"], [], []]));
  expect(pictures().map((picture) => picture.querySelectorAll(".mod-picture").length)).toEqual([4, 1, 0, 0]);
  expect(core.icons.asked).not.toContainEqual({ type: "project", data: "1" });
  expect(pictures().map((picture) => picture.className)).toEqual([
    "preset-picture preset-picture-parts",
    "preset-picture",
    "preset-picture preset-picture-java",
    "preset-picture preset-picture-empty",
  ]);
  // The words beside it say what it shows.
  expect(pictures().every((picture) => picture.getAttribute("aria-hidden") === "true")).toBe(true);
});

test("a file that cannot be used says why, and can be opened or deleted", async () => {
  core.there = { all: [preset("a")], unusable: [{ id: "broken", problem: wrong("The file is damaged.") }] };
  core.instances = [user("Survival", "broken")];
  open();
  await screen.findByText("The file is damaged.");
  expect(screen.queryByRole("link", { name: "broken" })).toBeNull();
  await press("Open folder of broken");
  await press("Delete broken");
  within(screen.getByRole("dialog")).getByText("One instance uses it: Survival");
  await press("Delete", within(screen.getByRole("dialog", { name: "Delete broken?" })));

  expect(core.asked).toEqual([
    ["show_presets_folder", {}],
    ["delete_preset", { preset: "broken" }],
  ]);
  await waitFor(() => expect(rows()).toHaveLength(1));
  // The row has taken the button along.
  expect(document.activeElement).toBe(heading.current);
});

test("why the folder did not open stands in the row", async () => {
  core.there = { all: [], unusable: [{ id: "broken", problem: wrong("The file is damaged.") }] };
  open();
  await screen.findByText("The file is damaged.");
  core.refusal = wrong("The folder is gone.");
  await press("Open folder of broken");
  within(rows()[0]!).getByText("The folder is gone.");
});

test("the folder is read again when the player comes back to the window", async () => {
  core.unreadable = wrong("The folder cannot be read.");
  open();
  await screen.findByText("The folder cannot be read.");
  // Nobody knows that there is none.
  expect(screen.queryByText(NONE)).toBeNull();

  core.unreadable = undefined;
  core.there.all = [preset("a")];
  await settled(() => window.dispatchEvent(new Event("focus")));
  await screen.findByRole("link", { name: "Name of a" });
  expect(screen.queryByText("The folder cannot be read.")).toBeNull();
});
