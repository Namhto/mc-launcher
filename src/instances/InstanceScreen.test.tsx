import { mockIPC } from "@tauri-apps/api/mocks";
import { render, screen } from "@testing-library/react";
import { createRef } from "react";
import { beforeEach, expect, test } from "vitest";
import { InstanceScreen } from "./InstanceScreen";

beforeEach(() =>
  mockIPC(() => ({
    all: [{ id: "survival", name: "Long-term survival", game: { version: "26.4.1", type: "release" }, loader: null }],
    unusable: [],
  })),
);

test("the screen of an instance has its name", async () => {
  render(<InstanceScreen id="survival" heading={createRef()} />);

  await screen.findByRole("heading", { name: "Long-term survival" });
  expect(screen.getByRole("link", { name: "Instances" }).getAttribute("href")).toBe("#/instances");
  expect(screen.getByRole("alert").textContent).toBe("");
});

test("an instance that was deleted meanwhile is not there", async () => {
  render(<InstanceScreen id="pvp" heading={createRef()} />);

  await screen.findByText("This instance is not there any more.");
});
