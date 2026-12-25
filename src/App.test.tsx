import { mockIPC } from "@tauri-apps/api/mocks";
import { render, screen } from "@testing-library/react";
import { expect, test } from "vitest";
import { App } from "./App";

test("the window holds the sidebar and one named, empty main area", async () => {
  const asked: string[] = [];
  mockIPC(
    (command) => {
      asked.push(command);
      return command === "tasks" ? [] : null;
    },
    { shouldMockEvents: true },
  );

  render(<App />);
  await expect.poll(() => asked).toEqual(["tasks"]);

  const main = screen.getByRole("main", { name: "MC Launcher" });
  expect(main.childElementCount).toBe(0);
  // The sidebar is empty while the launcher has no task to show.
  expect(screen.getByRole("navigation", { name: "Main" }).childElementCount).toBe(0);
});
