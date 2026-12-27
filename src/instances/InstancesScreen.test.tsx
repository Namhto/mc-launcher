import { mockIPC } from "@tauri-apps/api/mocks";
import { act, fireEvent, render, screen } from "@testing-library/react";
import { createRef } from "react";
import { expect, test } from "vitest";
import type { Instances } from "../core/bindings";
import { InstancesScreen } from "./InstancesScreen";

const survival = { id: "survival", name: "Survival", game: { version: "26.4.1", type: "release" as const } };
const pvp = { id: "pvp-1-8-9", name: "PvP 1.8.9", game: { version: "1.8.9", type: "release" as const } };
const none: Instances = { all: [], unusable: [] };

/** Draws the screen of a core that finds these instances, one answer after the other. */
async function open(...answers: (Instances | Promise<Instances> | Error)[]) {
  let asked = 0;
  mockIPC(async (command) => {
    if (command !== "instances") return null;
    const answer = await answers[Math.min(asked++, answers.length - 1)];
    if (!(answer instanceof Error)) return answer;
    return Promise.reject(Object.assign(answer, { code: "storage" }));
  });
  render(<InstancesScreen heading={createRef()} />);
  await act(() => Promise.resolve());
}

const names = () => screen.queryAllByRole("heading", { level: 2 }).map((name) => name.textContent);
const newInstance = () => screen.getByRole("link", { name: "New instance" });
const comeBack = () =>
  act(async () => {
    fireEvent.focus(window);
    await Promise.resolve();
  });

test("each instance has a card with its name, its version and what it is", async () => {
  await open({ all: [pvp, survival], unusable: [] });

  const cards = screen.getAllByRole("listitem").map((card) => card.textContent);
  expect(cards).toEqual(["PvP 1.8.91.8.9Vanilla", "Survival26.4.1Vanilla"]);
  // Play is the filled button of this screen, so this one is not.
  expect(newInstance().className).toBe("button");
});

test("without an instance the one button is the main action", async () => {
  await open(none);

  expect(screen.queryByRole("list")).toBeNull();
  screen.getByText(/^You have no instance yet\./);
  expect(newInstance().className).toContain("button-primary");
});

test("an instance that was deleted by hand is gone when the player comes back", async () => {
  await open({ all: [pvp, survival], unusable: [] }, { all: [survival], unusable: [] }, none);
  expect(names()).toEqual(["PvP 1.8.9", "Survival"]);

  await comeBack();
  expect(names()).toEqual(["Survival"]);

  await comeBack();
  expect(names()).toEqual([]);
  screen.getByText(/^You have no instance yet\./);
});

test("a late answer does not take the place of a newer one", async () => {
  let answer: (found: Instances) => void = () => undefined;
  const late = new Promise<Instances>((done) => (answer = done));
  await open(late, { all: [survival], unusable: [] });
  await comeBack();

  await act(async () => {
    answer(none);
    await late;
  });

  expect(names()).toEqual(["Survival"]);
});

test("a folder that cannot be used says so and is never hidden", async () => {
  const problem = { code: "damagedFile" as const, message: "The file instance.json is damaged." };
  await open({ all: [], unusable: [{ id: "old-worlds", problem }] });

  expect(names()).toEqual(["old-worlds"]);
  screen.getByText("The file instance.json is damaged.");
  expect(screen.queryByText(/^You have no instance yet\./)).toBeNull();
});

test("when the folders cannot be read the screen says why and keeps what it had", async () => {
  await open({ all: [survival], unusable: [] }, new Error("MC Launcher cannot read the folder."), none);

  await comeBack();
  expect(screen.getByRole("alert").textContent).toBe("MC Launcher cannot read the folder.");
  expect(names()).toEqual(["Survival"]);

  await comeBack();
  expect(screen.getByRole("alert").textContent).toBe("");
});
