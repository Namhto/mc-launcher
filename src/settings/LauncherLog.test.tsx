import { mockIPC } from "@tauri-apps/api/mocks";
import { fireEvent, render, screen } from "@testing-library/react";
import { expect, test } from "vitest";
import { LauncherLog } from "./LauncherLog";

test("the button opens the folder of the log, and says why when that did not work", async () => {
  const asked: string[] = [];
  let works = false;
  mockIPC((command) => {
    asked.push(command);
    if (works) return null;
    // eslint-disable-next-line @typescript-eslint/only-throw-error -- Tauri fails with the plain answer.
    throw { code: "storage", message: "The folder could not be opened. Try again." };
  });
  render(<LauncherLog />);
  const press = () => fireEvent.click(screen.getByRole("button", { name: "Open log folder" }));
  const problem = () => screen.queryByText("The folder could not be opened. Try again.");
  expect(problem()).toBeNull();

  press();
  await expect.poll(problem).not.toBeNull();

  works = true;
  press();
  await expect.poll(problem).toBeNull();
  expect(asked).toEqual(["show_launcher_log", "show_launcher_log"]);
});
