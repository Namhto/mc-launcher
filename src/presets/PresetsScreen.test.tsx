import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { createRef } from "react";
import { beforeEach, expect, test } from "vitest";
import { coreInTests, entry, preset, wrong } from "./core-in-tests";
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

test("each preset says how much is in it and who uses it, and its row leads to it", async () => {
  core.there.all = [
    preset("a", { entries: [entry("1"), entry("2"), entry("2", { kind: "datapack" })] }),
    preset("b", { entries: [entry("3")] }),
    preset("c", { entries: [entry("4", { kind: "datapack" }), entry("5", { kind: "datapack" })] }),
    preset("d"),
    preset("e", { java: { ...NO_JAVA, memoryMb: 6144 } }),
  ];
  core.instances = [
    { name: "Survival", presets: ["b"] },
    { name: "Other", presets: ["gone"] },
    { name: "Building", presets: ["gone", "b"] },
    ...["One", "Two", "Three", "Four", "Five"].map((name) => ({ name, presets: ["c"] })),
  ];
  open();
  await screen.findByRole("list", { name: "Your presets" });

  // In a narrow window the instances stand in the line below the name, and in a wide one at the right.
  await waitFor(() => expect(rows()[1]!.querySelector(".entry-row-state")?.textContent).toBe("Used by Survival, Building"));
  expect(rows().map((row) => row.querySelector("p")!.textContent)).toEqual([
    "2 mods · 1 data pack",
    "1 mod · Used by Survival, Building",
    "2 data packs · Used by One, Two, Three and 2 more",
    "Nothing in it yet",
    "Java settings only",
  ]);
  const links = screen.getAllByRole("link");
  expect(links.map((link) => [link.textContent, link.getAttribute("href")])).toEqual(["a", "b", "c", "d", "e"].map((id) => [`Name of ${id}`, `#/preset/${id}`]));
  // The tooltip has room for all of them.
  expect(links.map(({ title }) => title)).toEqual(["Name of a", "Name of b\nUsed by Survival, Building", "Name of c\nUsed by One, Two, Three, Four, Five", "Name of d", "Name of e"]);
});

test("a file that cannot be used says why, and can be opened or deleted", async () => {
  core.there = { all: [preset("a")], unusable: [{ id: "broken", problem: wrong("The file is damaged.") }] };
  core.instances = [{ name: "Survival", presets: ["broken"] }];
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
